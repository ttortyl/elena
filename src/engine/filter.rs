// State-variable filter node: low-pass, high-pass, band-pass.
//
// Uses the classic Hal Chamberlin state-variable topology — two
// integrators in a feedback loop.  Numerically stable and real-time
// safe (no per-sample allocations).
//
// References:
//   Chamberlin, "Musical Applications of Microprocessors" (1985).

use crate::engine::graph::AudioNode;
use std::f32::consts::PI;

/// Filter mode: which output to route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMode {
    LowPass,
    HighPass,
    BandPass,
}

/// State-variable filter with configurable mode, cutoff, and resonance.
pub struct FilterNode {
    mode: FilterMode,
    sample_rate: f32,
    /// Pre-computed frequency coefficient: `2 * sin(π * cutoff / sr)`.
    f: f32,
    /// Damping coefficient: `1.0 / q`.
    q_inv: f32,
    /// Integrator state.
    low: f32,
    band: f32,
}

impl FilterNode {
    /// Create a new SVF filter.
    ///
    /// `cutoff` is clamped to (1 Hz, Nyquist). `resonance` is clamped
    /// to (0.5, 20.0) — values above ~2.0 self-oscillate gently.
    pub fn new(mode: FilterMode, sample_rate: f32, cutoff: f32, resonance: f32) -> Self {
        let resonance = resonance.clamp(0.5, 20.0);
        let cutoff = cutoff.clamp(1.0, sample_rate * 0.49);
        let f = 2.0 * (PI * cutoff / sample_rate).sin();
        let q_inv = 1.0 / resonance;

        Self { mode, sample_rate, f, q_inv, low: 0.0, band: 0.0 }
    }

    /// Change the filter mode on the fly.
    pub fn set_mode(&mut self, mode: FilterMode) {
        self.mode = mode;
    }

    /// Set cutoff frequency (Hz), re-computing the coefficient.
    pub fn set_cutoff(&mut self, hz: f32) {
        let hz = hz.clamp(1.0, self.sample_rate * 0.49);
        self.f = 2.0 * (PI * hz / self.sample_rate).sin();
    }

    /// Set resonance (Q), re-computing the damping coefficient.
    pub fn set_resonance(&mut self, q: f32) {
        let q = q.clamp(0.5, 20.0);
        self.q_inv = 1.0 / q;
    }

    /// Reset internal state to zero (silence).
    pub fn reset(&mut self) {
        self.low = 0.0;
        self.band = 0.0;
    }

    /// Process a single sample through the core SVF structure.
    ///
    /// Returns the value for whichever output `self.mode` selects.
    #[inline]
    fn tick(&mut self, input: f32) -> f32 {
        let high = input - self.low - self.q_inv * self.band;
        self.band += self.f * high;
        self.low += self.f * self.band;
        match self.mode {
            FilterMode::LowPass => self.low,
            FilterMode::HighPass => high,
            FilterMode::BandPass => self.band,
        }
    }
}

impl AudioNode for FilterNode {
    fn name(&self) -> &str { "filter" }
    fn num_inputs(&self) -> usize { 1 }
    fn num_outputs(&self) -> usize { 1 }

    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let output = &mut outputs[0];
        let has_input = !inputs.is_empty() && inputs[0].len() >= frames;

        for f in 0..frames {
            let in_sample = if has_input { inputs[0][f] } else { 0.0 };
            output[f] = self.tick(in_sample);
        }
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// Generate a sine wave at `freq` Hz for `frames` samples.
    fn sine(freq: f32, sample_rate: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|i| (TAU * freq * i as f32 / sample_rate).sin())
            .collect()
    }

    /// Peak absolute amplitude in a slice.
    fn peak(signal: &[f32]) -> f32 {
        signal.iter().map(|&x| x.abs()).fold(0.0f32, f32::max)
    }

    #[test]
    fn test_lowpass_attenuates_high() {
        // 1 kHz sine, low-pass at 500 Hz → output should be quieter.
        let sr = 48000.0;
        let mut lp = FilterNode::new(FilterMode::LowPass, sr, 500.0, 0.707);
        let input = sine(1000.0, sr, 48000); // 1 second, let it settle

        let mut out = vec![0.0f32; input.len()];
        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut out[..]];
            lp.process(&in_slice, &mut out_slice, input.len());
        }

        // Steady-state: last 25% after transients settle.
        let quarter = input.len() / 4;
        let in_peak = peak(&input[3 * quarter..]);
        let out_peak = peak(&out[3 * quarter..]);

        assert!(
            out_peak < in_peak * 0.5,
            "1 kHz through 500 Hz LP should be attenuated by >50%%, in_peak={in_peak}, out_peak={out_peak}"
        );
    }

    #[test]
    fn test_highpass_attenuates_low() {
        // 100 Hz sine, high-pass at 500 Hz → output should be quieter.
        let sr = 48000.0;
        let mut hp = FilterNode::new(FilterMode::HighPass, sr, 500.0, 0.707);
        let input = sine(100.0, sr, 48000);

        let mut out = vec![0.0f32; input.len()];
        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut out[..]];
            hp.process(&in_slice, &mut out_slice, input.len());
        }

        let quarter = input.len() / 4;
        let in_peak = peak(&input[3 * quarter..]);
        let out_peak = peak(&out[3 * quarter..]);

        assert!(
            out_peak < in_peak * 0.5,
            "100 Hz through 500 Hz HP should be attenuated by >50%%, in_peak={in_peak}, out_peak={out_peak}"
        );
    }

    #[test]
    fn test_bandpass_resonance_peak() {
        // Band-pass at 440 Hz — low Q vs high Q. High Q should produce
        // a stronger resonance peak at the center frequency.
        let sr = 48000.0;
        let input = sine(440.0, sr, 48000);
        let frames = input.len();

        let run = |q: f32| -> Vec<f32> {
            let mut bp = FilterNode::new(FilterMode::BandPass, sr, 440.0, q);
            let mut out = vec![0.0f32; frames];
            let in_sl = [&input[..]];
            let mut out_sl = [&mut out[..]];
            bp.process(&in_sl, &mut out_sl, frames);
            out
        };

        let out_low_q = run(0.707);
        let out_high_q = run(5.0);

        // Let the filter settle, then compare steady-state peaks.
        let quarter = frames / 4;
        let pk_low = peak(&out_low_q[3 * quarter..]);
        let pk_high = peak(&out_high_q[3 * quarter..]);

        assert!(
            pk_high > pk_low * 1.5,
            "high-Q BP at center freq should resonate more: low_q_peak={pk_low}, high_q_peak={pk_high}"
        );
    }

    #[test]
    fn test_mode_switch_no_panic() {
        // Switching modes on the fly should not produce NaN or panic.
        let sr = 48000.0;
        let mut f = FilterNode::new(FilterMode::LowPass, sr, 1000.0, 1.0);
        let input = sine(440.0, sr, 1024);
        let mut out = vec![0.0f32; 1024];

        {
            let in_sl = [&input[..]];
            let mut out_sl = [&mut out[..]];
            f.process(&in_sl, &mut out_sl, 512);
        }
        f.set_mode(FilterMode::HighPass);
        {
            let in_sl = [&input[..]];
            let mut out_sl = [&mut out[..]];
            f.process(&in_sl, &mut out_sl, 1024);
        }
        f.set_mode(FilterMode::BandPass);
        {
            let in_sl = [&input[..]];
            let mut out_sl = [&mut out[..]];
            f.process(&in_sl, &mut out_sl, 1024);
        }

        assert!(
            out.iter().all(|&x| x.is_finite()),
            "all output samples must be finite after mode switches"
        );
    }
}
