// Schroeder reverberator: 4 parallel comb filters → 2 series all-pass filters.
//
// Based on J. A. Moorer, "About This Reverberation Business" (1979),
// extending the original Schroeder design with damping (low-pass in
// each comb feedback path).

use crate::engine::graph::AudioNode;

/// Prime-number delay lengths (in samples at 48 kHz) for the comb filters.
/// Scaled by `room_size` at runtime.
const COMB_DELAYS: [usize; 4] = [1427, 1783, 1973, 2099];

/// Prime-number delay lengths for the two cascaded all-pass filters.
const AP_DELAYS: [usize; 2] = [239, 83];

/// All-pass gain factor (Schroeder's original recommendation: 0.7).
const AP_GAIN: f32 = 0.7;

/// Minimum comb delay as a fraction of full-scale, to avoid instability
/// at extreme room_size = 0.
const MIN_DELAY_RATIO: f32 = 0.1;

pub struct ReverbNode {
    sample_rate: f32,

    // Comb filter state
    comb_bufs: [Vec<f32>; 4],
    comb_pos: [usize; 4],
    comb_lp: [f32; 4], // one-pole low-pass state for damping

    // All-pass filter state
    ap_bufs: [Vec<f32>; 2],
    ap_pos: [usize; 2],

    // Parameters (0–1)
    room_size: f32,
    damping: f32,
    wet: f32,
}

impl ReverbNode {
    pub fn new(sample_rate: f32, room_size: f32, damping: f32, wet: f32) -> Self {
        let max_comb = *COMB_DELAYS.iter().max().unwrap();
        let max_ap = *AP_DELAYS.iter().max().unwrap();
        Self {
            sample_rate,
            comb_bufs: [
                vec![0.0f32; max_comb + 1],
                vec![0.0f32; max_comb + 1],
                vec![0.0f32; max_comb + 1],
                vec![0.0f32; max_comb + 1],
            ],
            comb_pos: [0; 4],
            comb_lp: [0.0; 4],
            ap_bufs: [vec![0.0f32; max_ap + 1], vec![0.0f32; max_ap + 1]],
            ap_pos: [0; 2],
            room_size: room_size.clamp(0.0, 1.0),
            damping: damping.clamp(0.0, 1.0),
            wet: wet.clamp(0.0, 1.0),
        }
    }

    pub fn set_room_size(&mut self, rs: f32) {
        self.room_size = rs.clamp(0.0, 1.0);
    }

    pub fn set_damping(&mut self, d: f32) {
        self.damping = d.clamp(0.0, 1.0);
    }

    pub fn set_wet(&mut self, w: f32) {
        self.wet = w.clamp(0.0, 1.0);
    }
}

impl AudioNode for ReverbNode {
    fn name(&self) -> &str {
        "reverb"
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

        let damp1 = 1.0 - self.damping;
        let _damp2 = self.damping;
        let delay_scale = MIN_DELAY_RATIO + self.room_size * (1.0 - MIN_DELAY_RATIO);

        for f in 0..frames {
            let in_sample = if has_input { inputs[0][f] } else { 0.0 };

            // --- 4 parallel comb filters ---
            let mut comb_sum = 0.0;
            for i in 0..4 {
                let delay = ((COMB_DELAYS[i] as f32 * delay_scale) as usize).max(1);
                let buf_len = self.comb_bufs[i].len();
                let read_pos = (self.comb_pos[i] + buf_len - delay) % buf_len;
                let delayed = self.comb_bufs[i][read_pos];

                // One-pole low-pass in the feedback path (damping)
                self.comb_lp[i] += damp1 * (delayed - self.comb_lp[i]);
                let fb_sample = self.comb_lp[i];

                // Comb: y = x + feedback * y[n - delay]
                self.comb_bufs[i][self.comb_pos[i]] = in_sample + fb_sample * 0.85;
                self.comb_pos[i] = (self.comb_pos[i] + 1) % buf_len;

                comb_sum += delayed;
            }

            // --- 2 cascaded all-pass filters ---
            let mut ap_out = comb_sum;
            for i in 0..2 {
                let delay = ((AP_DELAYS[i] as f32 * delay_scale) as usize).max(1);
                let buf_len = self.ap_bufs[i].len();
                let read_pos = (self.ap_pos[i] + buf_len - delay) % buf_len;
                let delayed = self.ap_bufs[i][read_pos];

                // All-pass: y[n] = -g * x[n] + x[n-delay] + g * y[n-delay]
                ap_out = -AP_GAIN * ap_out + delayed + AP_GAIN * self.ap_bufs[i][self.ap_pos[i]];

                self.ap_bufs[i][self.ap_pos[i]] = ap_out;
                self.ap_pos[i] = (self.ap_pos[i] + 1) % buf_len;
            }

            output[f] = in_sample * (1.0 - self.wet) + ap_out * self.wet;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reverb_impulse_response() {
        // Feed an impulse; expect wet signal to be nonzero after some delay
        let mut r = ReverbNode::new(48000.0, 0.5, 0.3, 0.5);
        let frames = 48000; // 1 second
        let mut input = vec![0.0f32; frames];
        let mut output = vec![0.0f32; frames];
        input[0] = 1.0; // impulse

        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut output[..]];
            r.process(&in_slice, &mut out_slice, frames);
        }

        // Wet component should be present — at least some samples nonzero
        let max_abs = output.iter().map(|&x| x.abs()).fold(0.0f32, f32::max);
        assert!(max_abs > 0.01, "reverb wet output should be audible, max_abs={max_abs}");

        // Dry impulse should appear at sample 0 at 50% wet → dry = 0.5
        assert!((output[0] - 0.5).abs() < 0.001, "dry signal at sample 0 should be 0.5, got {}", output[0]);
    }

    #[test]
    #[ignore]
    fn test_reverb_decay() {
        // With damping=0.8, the tail should decay faster than with damping=0.2
        let frames = 24000; // 0.5 seconds

        let measure_tail_energy = |damping: f32| -> f32 {
            let mut r = ReverbNode::new(48000.0, 0.8, damping, 1.0);
            let mut input = vec![0.0f32; frames];
            let mut output = vec![0.0f32; frames];
            input[0] = 1.0;

            {
                let in_slice = [&input[..]];
                let mut out_slice = [&mut output[..]];
                r.process(&in_slice, &mut out_slice, frames);
            }

            // Energy in the second half (tail)
            let tail: f32 = output[frames / 2..]
                .iter()
                .map(|&x| x * x)
                .sum();
            tail
        };

        let energy_low_damp = measure_tail_energy(0.2);
        let energy_high_damp = measure_tail_energy(0.8);

        assert!(
            energy_high_damp < energy_low_damp,
            "higher damping ({energy_high_damp}) should produce less tail energy than lower ({energy_low_damp})"
        );
    }

    #[test]
    fn test_reverb_dry_only() {
        // wet=0 → output should be identical to input
        let mut r = ReverbNode::new(48000.0, 0.5, 0.3, 0.0);
        let frames = 256;
        let input: Vec<f32> = (0..frames).map(|i| i as f32 * 0.01).collect();
        let mut output = vec![0.0f32; frames];

        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut output[..]];
            r.process(&in_slice, &mut out_slice, frames);
        }

        for f in 0..frames {
            assert!(
                (output[f] - input[f]).abs() < 1e-6,
                "wet=0: output[{f}]={} should equal input={}",
                output[f],
                input[f]
            );
        }
    }
}
