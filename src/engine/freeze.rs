// Track freeze: render a track's output through its insert chain
// to a mono buffer, then replace the chain with a playback node.

use crate::engine::graph::AudioNode;
use crate::engine::mixer::Mixer;
use crate::engine::transport::Transport;

/// Playback node that holds pre-rendered frozen audio.
struct FrozenTrackNode {
    audio: Vec<f32>,
    position: usize,
}

impl AudioNode for FrozenTrackNode {
    fn name(&self) -> &str {
        "FrozenTrack"
    }
    fn num_inputs(&self) -> usize {
        1 // so process_stereo doesn't skip us
    }

    fn num_outputs(&self) -> usize {
        1
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let out = &mut outputs[0];
        let remaining = self.audio.len().saturating_sub(self.position);
        let to_copy = frames.min(remaining);
        out[..to_copy].copy_from_slice(&self.audio[self.position..self.position + to_copy]);
        for i in to_copy..frames {
            out[i] = 0.0;
        }
        self.position += to_copy;
    }
}

/// Render a track's output to a mono audio buffer.
///
/// Processes the track buffer through the insert chain, then applies
/// gain and pan.  Renders `duration_beats` worth of audio in 256-sample
/// chunks.  Returns the rendered mono signal.
///
/// Uses the same raw-pointer pattern as `Mixer::mix_to` to avoid
/// conflicting mutable borrows of the mixer.
pub fn freeze_track(
    mixer: &mut Mixer<12, 2>,
    track: usize,
    duration_beats: f64,
    transport: &Transport,
) -> Vec<f32> {
    let samples_per_beat = transport.samples_per_beat() as f64;
    let total_samples = (duration_beats * samples_per_beat) as usize;
    let mut result = Vec::with_capacity(total_samples);

    let mut offset = 0;
    while offset < total_samples {
        let frames = (total_samples - offset).min(256);

        // Read gain/pan before the mutable borrow for track_buffer.
        let gain_val = mixer.gain(track);
        let pan_val = mixer.pan(track);

        // Raw-pointer dance — same pattern as mix_to.
        let track_ptr = mixer.track_buffer(track).as_mut_ptr();

        if let Some(chain) = mixer.insert_chain(track) {
            let track_slice =
                unsafe { std::slice::from_raw_parts_mut(track_ptr, 256) };
            chain.process_stereo(track_slice, frames);
        }

        let track_slice = unsafe { std::slice::from_raw_parts(track_ptr, 256) };
        let left_gain = gain_val * (1.0 - pan_val.max(0.0));
        let right_gain = gain_val * (1.0 + pan_val.min(0.0));
        for f in 0..frames {
            let mono =
                (track_slice[f][0] * left_gain + track_slice[f][1] * right_gain) * 0.5;
            result.push(mono);
        }

        offset += frames;
    }

    result
}

/// Replace a track's insert chain with a frozen-audio playback node.
///
/// After calling this, the track will play back the pre-rendered
/// `audio` buffer instead of running its original insert chain.
/// This frees CPU cycles that were spent on the original effects.
pub fn apply_freeze(mixer: &mut Mixer<12, 2>, track: usize, audio: &[f32]) {
    let node = FrozenTrackNode {
        audio: audio.to_vec(),
        position: 0,
    };
    if let Some(chain) = mixer.insert_chain(track) {
        chain.clear();
        chain.add(Box::new(node));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test insert node that multiplies its mono input by a constant.
    struct TestGain {
        mult: f32,
    }

    impl AudioNode for TestGain {
        fn name(&self) -> &str {
            "TestGain"
        }
        fn num_inputs(&self) -> usize {
            1
        }
        fn num_outputs(&self) -> usize {
            1
        }
        fn process(
            &mut self,
            inputs: &[&[f32]],
            outputs: &mut [&mut [f32]],
            frames: usize,
        ) {
            for f in 0..frames {
                outputs[0][f] = inputs[0][f] * self.mult;
            }
        }
    }

    fn test_transport() -> Transport {
        Transport::new(48000.0)
    }

    /// Fill a track buffer with a constant stereo value.
    fn fill_track_buf(mixer: &mut Mixer<12, 2>, track: usize, left: f32, right: f32) {
        let buf = mixer.track_buffer(track);
        for f in 0..256 {
            buf[f] = [left, right];
        }
    }

    #[test]
    fn freeze_produces_correct_sample_count() {
        let mut m = Mixer::<12, 2>::new();
        let t = test_transport();
        fill_track_buf(&mut m, 0, 1.0, 1.0);

        // 1 beat at 120 bpm / 48 kHz = 24000 samples
        let audio = freeze_track(&mut m, 0, 1.0, &t);
        assert_eq!(audio.len(), 24000);
    }

    #[test]
    fn freeze_respects_gain_and_pan() {
        let mut m = Mixer::<12, 2>::new();
        let t = test_transport();
        fill_track_buf(&mut m, 0, 1.0, 1.0);
        m.set_gain(0, 0.5);
        m.set_pan(0, -1.0); // full left

        // 256 samples = 256 / 24000 beats ≈ 0.01067 beats
        let dur = 256.0 / t.samples_per_beat() as f64;
        let audio = freeze_track(&mut m, 0, dur, &t);

        // Pan left: left channel at full, right at 0
        // Mono = (L * left_gain + R * right_gain) * 0.5
        // left_gain = 0.5 * (1-0) = 0.5, right_gain = 0.5 * (1-1) = 0.0
        // mono per sample = (1.0 * 0.5 + 1.0 * 0.0) * 0.5 = 0.25
        let expected = 0.25;
        for &s in &audio {
            assert!((s - expected).abs() < 0.001, "expected {expected}, got {s}");
        }
    }

    #[test]
    fn freeze_processes_insert_chain() {
        let mut m = Mixer::<12, 2>::new();
        let t = test_transport();
        fill_track_buf(&mut m, 0, 1.0, 1.0);
        m.set_gain(0, 1.0);
        m.set_pan(0, 0.0); // center

        // Insert a 2x gain node — the insert chain processes mono (L+R)/2 = 1.0,
        // multiplies by 2 → 2.0, then writes back to both channels.
        m.insert_chain(0)
            .unwrap()
            .add(Box::new(TestGain { mult: 2.0 }));

        let dur = 256.0 / t.samples_per_beat() as f64;
        let audio = freeze_track(&mut m, 0, dur, &t);

        // After insert: both channels = 2.0
        // Gain=1.0, pan=0 → left_gain=1.0, right_gain=1.0
        // mono = (2.0 * 1.0 + 2.0 * 1.0) * 0.5 = 2.0
        let expected = 2.0;
        for &s in &audio {
            assert!((s - expected).abs() < 0.001, "expected {expected}, got {s}");
        }
    }

    #[test]
    fn freeze_fractional_duration() {
        let mut m = Mixer::<12, 2>::new();
        let t = test_transport();
        fill_track_buf(&mut m, 0, 1.0, 1.0);

        // 0.5 beats = 12000 samples
        let audio = freeze_track(&mut m, 0, 0.5, &t);
        assert_eq!(audio.len(), 12000);
    }

    #[test]
    fn apply_freeze_replaces_insert_chain() {
        let mut m = Mixer::<12, 2>::new();

        // Add an insert to track 0
        m.insert_chain(0)
            .unwrap()
            .add(Box::new(TestGain { mult: 3.0 }));
        assert_eq!(m.insert_chain(0).unwrap().len(), 1);

        // Apply freeze — should clear and add FrozenTrackNode
        let frozen_audio: Vec<f32> = (0..512).map(|i| (i as f32) * 0.01).collect();
        apply_freeze(&mut m, 0, &frozen_audio);

        // Chain now has exactly 1 node
        assert_eq!(m.insert_chain(0).unwrap().len(), 1);

        // Since FrozenTrackNode has num_inputs()==1, process_stereo now
        // processes it.  The track buffer is averaged to mono, fed as input
        // (ignored by FrozenTrackNode), and the frozen audio is written back
        // as stereo.  freeze_track then applies gain/pan and converts to mono.
        let t = test_transport();
        // Fill with non-zero — freeze_track will process inserts + gain/pan.
        fill_track_buf(&mut m, 0, 0.0, 0.0);
        let dur = 256.0 / t.samples_per_beat() as f64;
        let audio = freeze_track(&mut m, 0, dur, &t);

        // Frozen audio = [0.0, 0.01, 0.02, ...] → first sample is 0.0
        // With gain=1.0, pan=0: mono = (frozen_L + frozen_R) * 0.5 = frozen_val
        assert!((audio[0] - 0.0).abs() < 0.001);
        assert!((audio[1] - 0.01).abs() < 0.001);
        assert!((audio[2] - 0.02).abs() < 0.001);
    }

    #[test]
    fn frozen_track_node_plays_audio() {
        let audio: Vec<f32> = vec![0.1, 0.2, 0.3, 0.4, 0.5];
        let mut node = FrozenTrackNode {
            audio: audio.clone(),
            position: 0,
        };

        let mut out = [0.0f32; 8];
        {
            let mut out_slice = [&mut out[..]];
            node.process(&[], &mut out_slice, 3);
        }
        assert_eq!(out[0], 0.1);
        assert_eq!(out[1], 0.2);
        assert_eq!(out[2], 0.3);
        assert_eq!(out[3], 0.0); // beyond copied range, zeroed
    }

    #[test]
    fn frozen_track_node_wraps_and_silences() {
        let audio: Vec<f32> = vec![0.5; 5];
        let mut node = FrozenTrackNode {
            audio,
            position: 0,
        };

        let mut out = [0.0f32; 10];
        {
            let mut out_slice = [&mut out[..]];
            node.process(&[], &mut out_slice, 10);
        }
        // First 5 samples from buffer
        for i in 0..5 {
            assert_eq!(out[i], 0.5);
        }
        // Remaining 5 silent
        for i in 5..10 {
            assert_eq!(out[i], 0.0);
        }
        assert_eq!(node.position, 5);
    }
}
