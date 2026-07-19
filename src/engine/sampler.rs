// Sample playback node. Generates classic drum sounds procedurally.

use crate::engine::graph::AudioNode;
use std::f32::consts::TAU;

pub struct SamplerNode {
    slots: Vec<DrumSlot>,
}

struct DrumSlot {
    data: Vec<f32>,
    position: f64,
    velocity: f32,
    active: bool,
}

impl SamplerNode {
    pub fn new_drumkit(sample_rate: f32) -> Self {
        let sr = sample_rate;
        let slots = vec![
            make_kick(sr),
            make_snare(sr),
            make_hihat_closed(sr),
            make_hihat_open(sr),
            make_clap(sr),
            make_rim(sr),
            make_tom(sr, 90.0),
            make_tom(sr, 140.0),
        ];
        Self { slots }
    }

    /// Load a .wav file into a new sampler slot. Returns the slot index.
    pub fn load_wav(&mut self, path: &str) -> Result<usize, String> {
        let mut reader = hound::WavReader::open(path).map_err(|e| format!("wav open: {e}"))?;
        let spec = reader.spec();
        let sr = spec.sample_rate as f32;
        let channels = spec.channels as usize;

        // Read all samples, convert to mono f32
        let mut data: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Int => {
                reader.samples::<i16>()
                    .map(|s| s.unwrap_or(0) as f32 / 32768.0)
                    .collect()
            }
            hound::SampleFormat::Float => {
                reader.samples::<f32>()
                    .map(|s| s.unwrap_or(0.0))
                    .collect()
            }
        };

        // Convert to mono if stereo
        if channels == 2 {
            let mono: Vec<f32> = data.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect();
            data = mono;
        }

        // Resample to 48kHz if needed (simple linear interpolation)
        let target_sr = 48000.0;
        if (sr - target_sr).abs() > 1.0 {
            let ratio = sr / target_sr;
            let new_len = (data.len() as f64 / ratio as f64) as usize;
            let mut resampled = Vec::with_capacity(new_len);
            for i in 0..new_len {
                let src = i as f64 * ratio as f64;
                let src_i = src as usize;
                let frac = (src - src_i as f64) as f32;
                let a = data.get(src_i).copied().unwrap_or(0.0);
                let b = data.get(src_i + 1).copied().unwrap_or(a);
                resampled.push(a + (b - a) * frac);
            }
            data = resampled;
        }

        let idx = self.slots.len();
        self.slots.push(DrumSlot { data, position: 0.0, velocity: 1.0, active: false });
        Ok(idx)
    }

    pub fn slot_count(&self) -> usize { self.slots.len() }
}

impl AudioNode for SamplerNode {
    fn name(&self) -> &str { "sampler" }
    fn num_outputs(&self) -> usize { 1 }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any { self }
    fn handle_midi(&mut self, note: u8, velocity: u8, on: bool) {
        if on && velocity > 0 {
            let idx = (note as usize) % self.slots.len();
            let slot = &mut self.slots[idx];
            slot.position = 0.0;
            slot.velocity = velocity as f32 / 127.0;
            slot.active = true;
        }
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let out = &mut outputs[0];
        for f in 0..frames {
            let mut sample = 0.0f32;
            for slot in &mut self.slots {
                if slot.active {
                    let pos = slot.position as usize;
                    if pos < slot.data.len() {
                        sample += slot.data[pos] * slot.velocity;
                        slot.position += 1.0;
                    } else {
                        slot.active = false;
                    }
                }
            }
            out[f] = sample * 0.8;
        }
    }
}

// ── Drum generators ─────────────────────────────────────────────

fn make_kick(sr: f32) -> DrumSlot {
    let dur = 0.35;
    let len = (sr * dur) as usize;
    let mut data = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f32 / sr;
        let env = (1.0 - t / dur).powf(3.0);
        let freq = 150.0 + (40.0 - 150.0) * (t / dur).powf(0.5);
        let phase = (freq * t).fract();
        data.push((phase * TAU).sin() * env * 0.9);
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

fn make_snare(sr: f32) -> DrumSlot {
    let dur = 0.2;
    let len = (sr * dur) as usize;
    let mut data = Vec::with_capacity(len);
    let mut seed: u32 = 12345;
    for i in 0..len {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let noise = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        let t = i as f32 / sr;
        let env = (1.0 - t / dur).powf(2.5);
        let tone = (180.0 * TAU * t).sin() * env * 0.4;
        data.push((tone + noise * 0.5 * env).clamp(-1.0, 1.0));
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

fn make_hihat_closed(sr: f32) -> DrumSlot {
    let dur = 0.06;
    let len = (sr * dur) as usize;
    let mut data = Vec::with_capacity(len);
    let mut seed: u32 = 67890;
    for i in 0..len {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let noise = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        let env = (1.0 - i as f32 / len as f32).powf(4.0);
        data.push(noise * env * 0.3);
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

fn make_hihat_open(sr: f32) -> DrumSlot {
    let dur = 0.25;
    let len = (sr * dur) as usize;
    let mut data = Vec::with_capacity(len);
    let mut seed: u32 = 11111;
    for i in 0..len {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let noise = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        let env = (1.0 - i as f32 / len as f32).powf(2.0);
        data.push(noise * env * 0.3);
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

fn make_clap(sr: f32) -> DrumSlot {
    let len = (sr * 0.15) as usize;
    let mut data = Vec::with_capacity(len);
    let mut seed: u32 = 44444;
    for i in 0..len {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        let noise = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        let env = (1.0 - i as f32 / len as f32).powf(3.0);
        data.push(noise * env * 0.5);
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

fn make_rim(sr: f32) -> DrumSlot {
    let len = (sr * 0.03) as usize;
    let mut data = Vec::with_capacity(len);
    for i in 0..len {
        let env = 1.0 - i as f32 / len as f32;
        let tone = (1200.0 * TAU * i as f32 / sr).sin() * env * 0.4;
        data.push(tone);
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

fn make_tom(sr: f32, freq: f32) -> DrumSlot {
    let dur = 0.2;
    let len = (sr * dur) as usize;
    let mut data = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f32 / sr;
        let env = (1.0 - t / dur).powf(1.5);
        let f = freq + freq * 0.3 * (1.0 - t / dur);
        let phase = (f * t).fract();
        data.push((phase * TAU).sin() * env * 0.7);
    }
    DrumSlot { data, position: 0.0, velocity: 1.0, active: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drumkit_has_8_slots() {
        let s = SamplerNode::new_drumkit(48000.0);
        assert_eq!(s.slot_count(), 8);
    }

    #[test]
    fn test_kick_produces_audio() {
        let mut s = SamplerNode::new_drumkit(48000.0);
        s.handle_midi(0, 100, true);
        let mut out = [0.0f32; 512];
        s.process(&[], &mut [&mut out[..]], 512);
        assert!(out.iter().any(|&x| x.abs() > 0.01));
    }
}
