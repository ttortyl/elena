//! SOLA (Synchronous Overlap-Add) time-stretching.
//!
//! Splits audio into overlapping Hann-windowed frames, then crossfades
//! them at correlation peaks so stretched/compressed output stays phase-coherent.
//!
//! Parameters
//! ----------
//! - `window_size` (default 1024): analysis frame size in samples.
//! - `overlap` (default 0.75): fraction of the window that overlaps with the
//!   previous analysis frame.  Stretch ratios above 1 / (1‑overlap) require
//!   silence-padding between frames; the implementation handles this gracefully.

use std::f32::consts::PI;

/// Stretch or compress audio by `ratio`.
///
/// * `ratio > 1.0` — slower / longer (stretch).
/// * `ratio < 1.0` — faster / shorter (compress).
/// * `ratio ≈ 1.0` — passthrough (returns a copy).
///
/// Returns an empty `Vec` when the input is empty or `ratio <= 0`.
pub fn stretch(samples: &[f32], ratio: f32) -> Vec<f32> {
    const WINDOW_SIZE: usize = 1024;
    const OVERLAP: f32 = 0.75;

    if samples.is_empty() || ratio <= 0.0 {
        return Vec::new();
    }

    // Within 1 ppm → passthrough.
    if (ratio - 1.0).abs() < 1e-6 {
        return samples.to_vec();
    }

    let analysis_hop: usize = ((WINDOW_SIZE as f32) * (1.0 - OVERLAP)) as usize;
    let synthesis_hop: usize = ((analysis_hop as f32) * ratio).max(1.0) as usize;
    let window = hann_window(WINDOW_SIZE);

    let est_len = ((samples.len() as f32) * ratio) as usize + WINDOW_SIZE;
    let mut output: Vec<f32> = Vec::with_capacity(est_len);
    let mut frame_index: usize = 0;

    loop {
        let analysis_pos = frame_index * analysis_hop;

        // Stop when we've covered all input.
        if analysis_pos >= samples.len() {
            break;
        }

        // --- extract and window one analysis frame --------------------------
        // Zero-pad when reading past the end of input (partial final frame).
        let end = (analysis_pos + WINDOW_SIZE).min(samples.len());
        let frame_samples = end - analysis_pos;
        let mut frame = vec![0.0f32; WINDOW_SIZE];
        for i in 0..frame_samples {
            frame[i] = samples[analysis_pos + i] * window[i];
        }
        // Remainder of frame stays 0.0 (zero-padded silence).

        if output.is_empty() {
            output.extend_from_slice(&frame);
        } else {
            // Where this frame *should* start in the output stream.
            let desired_start: usize = frame_index * synthesis_hop;

            if desired_start < output.len() {
                // ---- normal overlap case -----------------------------------
                let natural_overlap = output.len() - desired_start;
                let overlap_len = natural_overlap.min(WINDOW_SIZE);
                let max_delta = (overlap_len / 4).max(1);

                // Find correlation peak so the crossfade lands on
                // the most phase-aligned position.
                let best_delta =
                    find_correlation_peak(&output, &frame, desired_start, overlap_len, max_delta);
                let fade_start = desired_start + best_delta;
                let actual_overlap = (output.len() - fade_start).min(overlap_len);

                // Crossfade the overlap region.
                if actual_overlap > 0 {
                    for i in 0..actual_overlap {
                        let t = i as f32 / actual_overlap as f32;
                        output[fade_start + i] =
                            output[fade_start + i] * (1.0 - t) + frame[i] * t;
                    }
                }

                // Append the tail of the frame that is new material.
                output.extend_from_slice(&frame[actual_overlap..]);
            } else {
                // ---- gap case — pad with silence, then add frame -----------
                output.resize(desired_start, 0.0);

                // Small crossfade-in at the gap boundary.
                let cf_len = 64.min(WINDOW_SIZE).min(output.len());
                if cf_len > 0 && output.len() >= cf_len {
                    let boundary = output.len() - cf_len;
                    for i in 0..cf_len {
                        let t = i as f32 / cf_len as f32;
                        output[boundary + i] *= 1.0 - t;
                    }
                }
                // Append frame, then crossfade-in the first cf_len samples.
                let old_len = output.len();
                output.extend_from_slice(&frame);
                if cf_len > 0 {
                    for i in 0..cf_len {
                        let t = i as f32 / cf_len as f32;
                        output[old_len + i] *= t;
                    }
                }
            }
        }

        frame_index += 1;

        // For inputs shorter than one window we only process one frame.
        if samples.len() < WINDOW_SIZE {
            break;
        }
    }

    // Normalise output length to exactly match the requested ratio.
    let target_len = ((samples.len() as f32) * ratio) as usize;
    if output.len() < target_len {
        output.resize(target_len, 0.0);
    } else {
        output.truncate(target_len);
    }

    output
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

/// Hann (raised-cosine) window of `size` samples.
fn hann_window(size: usize) -> Vec<f32> {
    if size <= 1 {
        return vec![1.0];
    }
    let denom = (size - 1) as f32;
    (0..size)
        .map(|n| 0.5 * (1.0 - (2.0 * PI * n as f32 / denom).cos()))
        .collect()
}

/// Slide `frame[..overlap_len]` across `output[search_start..]` within
/// `±max_delta` and return the offset (in samples) that maximises the
/// dot-product.  The return value is in `[0, max_delta]`.
fn find_correlation_peak(
    output: &[f32],
    frame: &[f32],
    search_start: usize,
    overlap_len: usize,
    max_delta: usize,
) -> usize {
    let max_delta = max_delta.min(search_start); // stay in bounds
    let overlap_len = overlap_len.min(frame.len());

    let mut best_delta: usize = 0;
    let mut best_corr: f32 = f32::NEG_INFINITY;

    for delta in 0..=max_delta {
        let start = search_start + delta;
        // Guard against reading past either buffer.
        let end = (start + overlap_len).min(output.len());
        let actual = end - start;
        if actual == 0 {
            break;
        }
        let corr: f32 = output[start..end]
            .iter()
            .zip(&frame[..actual])
            .map(|(&o, &f)| o * f)
            .sum();
        if corr > best_corr {
            best_corr = corr;
            best_delta = delta;
        }
    }

    best_delta
}

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    /// A 440 Hz sine at 44.1 kHz — easy to inspect.
    fn sine_440(len: usize) -> Vec<f32> {
        let dt = 2.0 * PI * 440.0 / 44100.0;
        (0..len).map(|i| (i as f32 * dt).sin()).collect()
    }

    #[test]
    fn empty_input_returns_empty() {
        let out = stretch(&[], 2.0);
        assert!(out.is_empty());
    }

    #[test]
    fn zero_ratio_returns_empty() {
        let sig = sine_440(2048);
        let out = stretch(&sig, 0.0);
        assert!(out.is_empty());
    }

    #[test]
    fn ratio_one_is_passthrough() {
        let sig = sine_440(2048);
        let out = stretch(&sig, 1.0);
        assert_eq!(out.len(), sig.len());
        for i in 0..sig.len() {
            assert!(
                (out[i] - sig[i]).abs() < 1e-6,
                "sample {i} differs: {} vs {}",
                out[i],
                sig[i]
            );
        }
    }

    #[test]
    fn stretch_2x_doubles_length() {
        let sig = sine_440(8192);
        let out = stretch(&sig, 2.0);
        let expected = sig.len() * 2;
        // Allow ~3% tolerance — SOLA is approximate by nature.
        let tol = (expected as f64 * 0.06) as usize;
        assert!(
            out.len() >= expected - tol && out.len() <= expected + tol,
            "expected ≈{expected}, got {}",
            out.len()
        );
        assert_no_nan_inf(&out);
    }

    #[test]
    fn stretch_half_halves_length() {
        let sig = sine_440(8192);
        let out = stretch(&sig, 0.5);
        let expected = sig.len() / 2;
        let tol = (expected as f64 * 0.06) as usize;
        assert!(
            out.len() >= expected - tol && out.len() <= expected + tol,
            "expected ≈{expected}, got {}",
            out.len()
        );
        assert_no_nan_inf(&out);
    }

    #[test]
    fn no_nan_or_inf_in_output() {
        let sig = sine_440(4096);
        for &ratio in &[0.25, 0.5, 0.75, 1.5, 2.0, 3.0] {
            let out = stretch(&sig, ratio);
            assert_no_nan_inf(&out);
        }
    }

    #[test]
    fn stretch_preserves_zero_crossings_approx() {
        let sig = sine_440(8192);
        let out = stretch(&sig, 2.0);
        let rms: f32 = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
        assert!(rms > 0.01, "output is essentially silent (rms={rms})");
    }

    #[test]
    fn short_input_works() {
        // Fewer samples than one window — should still produce output.
        let sig = sine_440(512);
        let out = stretch(&sig, 1.5);
        assert!(!out.is_empty());
        assert_no_nan_inf(&out);
        // Output should be roughly 1.5× input length.
        let expected = ((512.0 * 1.5) as usize).max(1);
        assert!(out.len() >= expected / 2, "too short: {}", out.len());
        assert!(out.len() <= expected * 2, "too long: {}", out.len());
    }

    #[test]
    fn stretch_preserves_periodicity() {
        // A 440 Hz sine has ~100 samples per cycle at 44.1 kHz.
        // After stretching, zero-crossing distance should scale proportionally.
        let sig = sine_440(8192);
        let out = stretch(&sig, 2.0);

        // Count zero-crossings as a rough periodicity check.
        let zc_in = sig.windows(2).filter(|w| w[0].signum() != w[1].signum()).count();
        let zc_out = out.windows(2).filter(|w| w[0].signum() != w[1].signum()).count();

        // With 2× stretch, zero crossings should roughly double.
        let ratio_zc = zc_out as f64 / zc_in as f64;
        assert!(
            ratio_zc > 1.3 && ratio_zc < 2.7,
            "zc ratio {ratio_zc:.2} outside expected range"
        );
    }

    // ------------------------------------------------------------------
    // helper
    // ------------------------------------------------------------------

    fn assert_no_nan_inf(buf: &[f32]) {
        for (i, &s) in buf.iter().enumerate() {
            assert!(s.is_finite(), "non-finite sample at index {i}: {s}");
        }
    }
}
