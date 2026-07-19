/// MP3 export: writes f32 samples to an MP3 file.
///
/// Strategy: write a 16-bit stereo WAV to a temp file, then invoke ffmpeg
/// to convert it to MP3.  If ffmpeg is missing, the function returns an
/// error with a user-friendly fallback message.
use std::process::Command;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Encode `samples` (interleaved f32, -1.0 … 1.0) to an MP3 file at `path`.
///
/// Falls back to an error message when `ffmpeg` is not on `$PATH`.  The
/// intermediate WAV is written to a uniquely-named temp file and cleaned up
/// afterward regardless of success or failure.
pub fn export_mp3(
    path: &str,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<(), String> {
    // 1. Write temporary WAV
    let temp_wav = write_temp_wav(samples, sample_rate, channels)?;

    // 2. Convert to MP3 via ffmpeg
    let result = wav_to_mp3(&temp_wav, path);

    // 3. Best-effort cleanup
    let _ = std::fs::remove_file(&temp_wav);

    result
}

// ---------------------------------------------------------------------------
// WAV helpers (hound-based)
// ---------------------------------------------------------------------------

fn write_temp_wav(samples: &[f32], sample_rate: u32, channels: u16) -> Result<String, String> {
    use hound::{SampleFormat, WavSpec, WavWriter};

    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 16,
        sample_format:   SampleFormat::Int,
    };

    let temp_path = temp_wav_path();
    let mut writer =
        WavWriter::create(&temp_path, spec).map_err(|e| format!("WAV create: {e}"))?;

    for &s in samples {
        let s16 = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        writer.write_sample(s16).map_err(|e| format!("WAV write: {e}"))?;
    }
    writer.finalize().map_err(|e| format!("WAV finalize: {e}"))?;

    Ok(temp_path)
}

fn temp_wav_path() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    format!("/tmp/ascension_export_{pid}_{id}.wav")
}

// ---------------------------------------------------------------------------
// ffmpeg bridge
// ---------------------------------------------------------------------------

fn wav_to_mp3(wav_path: &str, mp3_path: &str) -> Result<(), String> {
    let output = Command::new("ffmpeg")
        .args([
            "-y",               // overwrite without asking
            "-i", wav_path,     // input
            "-codec:a", "libmp3lame",
            "-b:a", "192k",     // fixed 192 kbps – good quality/size trade-off
            "-map_metadata", "-1", // strip metadata
            mp3_path,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                "ffmpeg not found. Install ffmpeg (with libmp3lame) or convert the intermediate WAV manually."
                    .to_string()
            }
            _ => format!("failed to spawn ffmpeg: {e}"),
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg failed: {stderr}"));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48000;

    // --- helpers ---

    /// Generate `n` samples of a 1 kHz sine at the given sample rate.
    fn sine(n: usize, freq: f32) -> Vec<f32> {
        (0..n)
            .map(|i| ((i as f32 * freq * std::f32::consts::TAU / SR as f32).sin()))
            .collect()
    }

    fn stereo_interleave(left: &[f32], right: &[f32]) -> Vec<f32> {
        assert_eq!(left.len(), right.len());
        let mut out = Vec::with_capacity(left.len() * 2);
        for (l, r) in left.iter().zip(right.iter()) {
            out.push(*l);
            out.push(*r);
        }
        out
    }

    fn export_path(name: &str) -> String {
        format!("/tmp/ascension_test_{name}.mp3")
    }

    fn clean(path: &str) {
        let _ = std::fs::remove_file(path);
    }

    // --- tests ---

    #[test]
    fn empty_input_errors_gracefully() {
        let p = export_path("empty");
        clean(&p);
        // ffmpeg will choke on an empty WAV, but it shouldn't panic.
        let result = export_mp3(&p, &[], SR, 2);
        // Empty input => 0 frames => hound writes a valid but silent WAV.
        // ffmpeg may or may not accept it; either way we shouldn't panic.
        // If it succeeds, the file should be tiny.
        if let Ok(()) = result {
            // Should exist and be small (just the MP3 frame header).
            let meta = std::fs::metadata(&p).ok();
            assert!(meta.is_some(), "file should exist after Ok result");
        }
        clean(&p);
    }

    #[test]
    fn mono_sine_exports() {
        let p = export_path("mono");
        clean(&p);
        let samples = sine(48000, 440.0); // 1 second of A4
        export_mp3(&p, &samples, SR, 1).expect("mono export should succeed");

        let meta = std::fs::metadata(&p).unwrap();
        assert!(meta.len() > 1000, "MP3 should be non-trivial, got {} bytes", meta.len());
        clean(&p);
    }

    #[test]
    fn stereo_sine_exports() {
        let p = export_path("stereo");
        clean(&p);
        let left  = sine(48000, 440.0);
        let right = sine(48000, 554.37); // C#5 — distinct from left
        let samples = stereo_interleave(&left, &right);
        export_mp3(&p, &samples, SR, 2).expect("stereo export should succeed");

        let meta = std::fs::metadata(&p).unwrap();
        assert!(meta.len() > 1000, "stereo MP3 should be non-trivial");
        clean(&p);
    }

    #[test]
    fn short_burst_does_not_panic() {
        let p = export_path("short");
        clean(&p);
        let samples = sine(256, 1000.0); // one DSP buffer worth
        let result = export_mp3(&p, &samples, SR, 1);
        assert!(result.is_ok(), "short burst should not panic: {result:?}");
        clean(&p);
    }
}
