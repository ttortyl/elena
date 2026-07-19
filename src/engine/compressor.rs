// RMS-based feed-forward compressor node.
//
// Feed-forward design: gain reduction is computed from the input signal
// before applying it to the output. RMS detection with configurable
// attack/release smoothing.

use crate::engine::graph::AudioNode;

/// Mono compressor with RMS level detection and feed-forward gain reduction.
pub struct CompressorNode {
    threshold_db: f32,
    ratio: f32,
    attack_coeff: f32,
    release_coeff: f32,
    makeup_gain_lin: f32,

    // RMS window: ring buffer of squared samples for running RMS.
    rms_buf: Vec<f32>,
    rms_sum: f32,
    rms_pos: usize,
    rms_count: usize,

    // Smoothed gain reduction envelope (linear, 0..1).
    env: f32,
}

impl CompressorNode {
    /// Create a new compressor.
    ///
    /// * `sample_rate` — Hz, used to convert ms time constants to smoothing coefficients.
    /// * `threshold_db` — dB level above which compression engages (e.g. -20.0).
    /// * `ratio` — compression ratio (e.g. 4.0 → 4:1).
    /// * `attack_ms` — attack time in milliseconds.
    /// * `release_ms` — release time in milliseconds.
    /// * `makeup_gain_db` — output makeup gain in dB.
    /// * `rms_window_ms` — RMS averaging window in milliseconds (typical: 5–20 ms).
    pub fn new(
        sample_rate: f32,
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_gain_db: f32,
        rms_window_ms: f32,
    ) -> Self {
        let window_samples = (sample_rate * rms_window_ms / 1000.0).ceil() as usize;
        let window_samples = window_samples.max(1);

        let attack_coeff = if attack_ms > 0.0 {
            (-1.0 / (sample_rate * attack_ms / 1000.0)).exp()
        } else {
            0.0
        };
        let release_coeff = if release_ms > 0.0 {
            (-1.0 / (sample_rate * release_ms / 1000.0)).exp()
        } else {
            0.0
        };

        Self {
            threshold_db,
            ratio,
            attack_coeff,
            release_coeff,
            makeup_gain_lin: 10.0f32.powf(makeup_gain_db / 20.0),
            rms_buf: vec![0.0f32; window_samples],
            rms_sum: 0.0,
            rms_pos: 0,
            rms_count: 0,
            env: 1.0,
        }
    }

    pub fn set_threshold(&mut self, db: f32) {
        self.threshold_db = db;
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.max(1.0);
    }

    pub fn set_attack(&mut self, sample_rate: f32, ms: f32) {
        self.attack_coeff = if ms > 0.0 {
            (-1.0 / (sample_rate * ms / 1000.0)).exp()
        } else {
            0.0
        };
    }

    pub fn set_release(&mut self, sample_rate: f32, ms: f32) {
        self.release_coeff = if ms > 0.0 {
            (-1.0 / (sample_rate * ms / 1000.0)).exp()
        } else {
            0.0
        };
    }

    pub fn set_makeup_gain(&mut self, db: f32) {
        self.makeup_gain_lin = 10.0f32.powf(db / 20.0);
    }
}

impl AudioNode for CompressorNode {
    fn name(&self) -> &str {
        "compressor"
    }

    fn num_inputs(&self) -> usize {
        1
    }

    fn num_outputs(&self) -> usize {
        1
    }

    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let output = &mut outputs[0];
        let has_input = !inputs.is_empty() && inputs[0].len() >= frames;

        let buf_len = self.rms_buf.len();

        for f in 0..frames {
            let in_sample = if has_input { inputs[0][f] } else { 0.0 };

            // Update running RMS sum.
            let sq = in_sample * in_sample;
            self.rms_sum += sq;
            if self.rms_count >= buf_len {
                self.rms_sum -= self.rms_buf[self.rms_pos];
            }
            self.rms_buf[self.rms_pos] = sq;
            self.rms_pos = (self.rms_pos + 1) % buf_len;
            if self.rms_count < buf_len {
                self.rms_count += 1;
            }

            // Compute RMS level in dB.
            let rms_mean = self.rms_sum / self.rms_count as f32;
            let rms_db = 10.0 * (rms_mean.max(1e-20)).log10();

            // Compute target gain reduction (linear).
            let target_gain: f32 = if rms_db > self.threshold_db {
                let over = rms_db - self.threshold_db;
                let reduced = over * (1.0 / self.ratio - 1.0); // dB reduction
                10.0f32.powf(reduced / 20.0)
            } else {
                1.0
            };

            // Smooth with attack/release.
            let coeff = if target_gain < self.env {
                self.attack_coeff
            } else {
                self.release_coeff
            };
            if coeff > 0.0 {
                self.env = coeff * self.env + (1.0 - coeff) * target_gain;
            } else {
                self.env = target_gain;
            }

            output[f] = in_sample * self.env * self.makeup_gain_lin;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compressor_below_threshold_passes_clean() {
        // Signal well below threshold should pass through with makeup gain only.
        let mut c = CompressorNode::new(48000.0, -20.0, 4.0, 10.0, 100.0, 0.0, 10.0);
        let frames = 4800;
        let mut out = vec![0.0f32; frames];
        let input: Vec<f32> = (0..frames)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48000.0).sin() * 0.01)
            .collect();

        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut out[..]];
            c.process(&in_slice, &mut out_slice, frames);
        }

        // Output should closely match input (no makeup gain, no compression).
        // Allow some settling time for the envelope.
        let diff: f32 = out[2400..4800]
            .iter()
            .zip(&input[2400..4800])
            .map(|(&o, &i)| (o - i).abs())
            .sum::<f32>()
            / 2400.0;
        assert!(
            diff < 0.001,
            "below-threshold signal should pass nearly unchanged, avg_diff={diff}"
        );
    }

    #[test]
    fn test_compressor_reduces_loud_signal() {
        // Signal above threshold should be compressed.
        let mut c = CompressorNode::new(48000.0, -20.0, 4.0, 1.0, 50.0, 0.0, 5.0);
        let frames = 4800;
        let mut out = vec![0.0f32; frames];
        // ~0 dBFS sine = loud signal
        let input: Vec<f32> = (0..frames)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48000.0).sin())
            .collect();

        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut out[..]];
            c.process(&in_slice, &mut out_slice, frames);
        }

        // After settling, output peak should be noticeably lower than input peak.
        let in_peak = input[2400..4800]
            .iter()
            .map(|&x| x.abs())
            .fold(0.0f32, f32::max);
        let out_peak = out[2400..4800]
            .iter()
            .map(|&x| x.abs())
            .fold(0.0f32, f32::max);

        assert!(
            out_peak < in_peak * 0.8,
            "compressor should reduce loud signal: in_peak={in_peak:.3}, out_peak={out_peak:.3}"
        );
        assert!(out_peak > 0.01, "output should not be silenced: out_peak={out_peak:.3}");
    }
}
