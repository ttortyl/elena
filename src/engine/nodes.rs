// Audio graph nodes: synth, gain, etc.

use crate::engine::graph::AudioNode;
use std::f32::consts::TAU;

/// Oscillator waveform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform { Sine, Saw, Square, Triangle }

/// Polyphonic subtractive-style oscillator node.
///
/// Each voice is a simple sine oscillator. MIDI note-on events are
/// assigned to the first free voice slot (round-robin). Velocity
/// controls amplitude.
pub struct SynthNode {
    voices: Vec<Voice>,
    sample_rate: f32,
    waveform: Waveform,
}
struct Voice {
    frequency: f32,
    phase: f32,
    velocity: f32,
    active: bool,
    waveform: Waveform,
    /// Samples elapsed since note-on.
    age: f64,
    /// True during release phase.
    releasing: bool,
    /// Age at which release began.
    release_age: f64,
}

/// ADSR envelope parameters (all in seconds).
struct Envelope {
    attack: f64,
    decay: f64,
    sustain: f32,
    release: f64,
}

impl Envelope {
    /// Compute amplitude for a voice at the given age (in samples) and sample rate.
    fn amplitude(&self, age: f64, releasing: bool, release_age: f64, sr: f64) -> f32 {
        let t = age / sr;
        if releasing {
            let rt = (age - release_age) / sr;
            if rt >= self.release {
                return 0.0;
            }
            return self.sustain * (1.0 - (rt / self.release) as f32);
        }
        if t < self.attack {
            (t / self.attack) as f32
        } else if t < self.attack + self.decay {
            let dt = (t - self.attack) / self.decay;
            1.0 - (1.0 - self.sustain) * dt as f32
        } else {
            self.sustain
        }
    }
}

impl SynthNode {
    pub fn new(voice_count: usize, sample_rate: f32) -> Self {
        let mut voices = Vec::with_capacity(voice_count);
        for _ in 0..voice_count {
            voices.push(Voice { frequency: 440.0, phase: 0.0, velocity: 0.0, active: false, waveform: Waveform::Saw, age: 0.0, releasing: false, release_age: 0.0 });
        }
        Self { voices, sample_rate, waveform: Waveform::Saw }
    }

    pub fn set_waveform(&mut self, w: Waveform) { self.waveform = w; }

    pub fn voice_count(&self) -> usize { self.voices.len() }
    pub fn voice_active(&self, v: usize) -> bool { v < self.voices.len() && self.voices[v].active }
    fn allocate_voice(&mut self) -> Option<usize> {
        self.voices.iter().position(|v| !v.active).or_else(|| self.voices.iter().position(|_| true))
    }
    fn envelope() -> Envelope {
        Envelope { attack: 0.005, decay: 0.1, sustain: 0.6, release: 0.15 }
    }
}

impl AudioNode for SynthNode {
    fn name(&self) -> &str { "synth" }
    fn num_outputs(&self) -> usize { 1 }
    fn handle_midi(&mut self, note: u8, velocity: u8, on: bool) {
        if on && velocity > 0 {
            if let Some(idx) = self.allocate_voice() {
                let freq = 440.0 * 2.0f32.powf((note as f32 - 69.0) / 12.0);
                let v = &mut self.voices[idx];
                v.frequency = freq;
                v.velocity = velocity as f32 / 127.0;
                v.phase = 0.0;
                v.active = true;
                v.waveform = self.waveform;
                v.age = 1.0;
                v.releasing = false;
            }
        } else {
            let freq = 440.0 * 2.0f32.powf((note as f32 - 69.0) / 12.0);
            for v in &mut self.voices {
                if v.active && !v.releasing && (v.frequency - freq).abs() < 1.0 {
                    v.releasing = true;
                    v.release_age = v.age;
                }
            }
        }
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let out = &mut outputs[0];
        let env = SynthNode::envelope();
        let sr = self.sample_rate as f64;

        for f in 0..frames {
            let mut sample = 0.0f32;
            for v in &mut self.voices {
                if v.active {
                    let amp = env.amplitude(v.age, v.releasing, v.release_age, sr);
                    if amp < 0.001 { v.active = false; }
                    else {
                        let osc = match v.waveform {
                            Waveform::Sine     => (v.phase * TAU).sin(),
                            Waveform::Saw      => 1.0 - 2.0 * v.phase,
                            Waveform::Square   => if v.phase < 0.5 { 1.0 } else { -1.0 },
                            Waveform::Triangle => 4.0 * (v.phase - 0.5).abs() - 1.0,
                        };
                        sample += osc * v.velocity * amp * 0.3;
                        v.phase += v.frequency / self.sample_rate;
                        if v.phase >= 1.0 { v.phase -= 1.0; }
                    }
                    v.age += 1.0;
                }
            }
            out[f] = sample;
        }
    }
}


/// Stereo-ready mono delay with feedback and wet/dry mix.
///
/// Uses a ring buffer sized for 0.5 seconds at the given sample rate.
pub struct DelayNode {
    buf: Vec<f32>,
    write_pos: usize,
    delay_samples: usize,
    feedback: f32,
    wet: f32,
}

impl DelayNode {
    pub fn new(sample_rate: f32, delay_samples: usize, feedback: f32, wet: f32) -> Self {
        let buf_len = (sample_rate * 0.5) as usize;
        Self {
            buf: vec![0.0f32; buf_len],
            write_pos: 0,
            delay_samples,
            feedback: feedback.clamp(0.0, 0.9),
            wet: wet.clamp(0.0, 1.0),
        }
    }

    pub fn set_delay(&mut self, samples: usize) {
        self.delay_samples = samples;
    }

    pub fn set_feedback(&mut self, fb: f32) {
        self.feedback = fb.clamp(0.0, 0.9);
    }

    pub fn set_wet(&mut self, w: f32) {
        self.wet = w.clamp(0.0, 1.0);
    }
}

impl AudioNode for DelayNode {
    fn name(&self) -> &str { "delay" }
    fn num_inputs(&self) -> usize { 1 }
    fn num_outputs(&self) -> usize { 1 }
    fn latency(&self) -> usize { self.delay_samples }
    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let output = &mut outputs[0];
        let has_input = !inputs.is_empty() && inputs[0].len() >= frames;
        let buf_len = self.buf.len();

        for f in 0..frames {
            let in_sample = if has_input { inputs[0][f] } else { 0.0 };
            let read_pos = (self.write_pos + buf_len - self.delay_samples) % buf_len;
            let delayed = self.buf[read_pos];
            output[f] = in_sample * (1.0 - self.wet) + delayed * self.wet;
            self.buf[self.write_pos] = in_sample + delayed * self.feedback;
            self.write_pos = (self.write_pos + 1) % buf_len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_synth_note_on_off() {
        let mut s = SynthNode::new(8, 48000.0);
        let mut out = [0.0f32; 512];
        s.handle_midi(69, 100, true);
        {
            let mut out_slice = [&mut out[..]];
            s.process(&[], &mut out_slice, 512);
        }
        let max = out.iter().map(|&x| x.abs()).fold(0.0f32, f32::max);
        assert!(max > 0.001, "synth should produce audio on note-on, max_abs={max}");

        // Note off triggers release
        s.handle_midi(69, 0, false);
        assert!(s.voices.iter().any(|v| v.releasing), "voice should be releasing after note-off");
    }

    #[test]
    fn test_synth_polyphony() {
        let mut s = SynthNode::new(4, 48000.0);
        // Play 4 notes — all voices used
        for n in 0..4 {
            s.handle_midi(60 + n, 100, true);
        }
        let active: Vec<_> = (0..4).map(|i| s.voice_active(i)).collect();
        assert!(active.iter().all(|&a| a), "all 4 voices should be active");
    }

    #[test]
    fn test_synth_voice_stealing() {
        let mut s = SynthNode::new(2, 48000.0);
        s.handle_midi(60, 100, true);
        s.handle_midi(64, 100, true);
        s.handle_midi(67, 100, true); // steals voice 0
        let active = (0..2).filter(|&i| s.voice_active(i)).count();
        assert_eq!(active, 2, "both voices should be active after steal");
    }
}

    #[test]
    fn test_delay_echo() {
        // 48kHz, 4800-sample delay (100ms), feedback 0.5, 100% wet
        let mut d = DelayNode::new(48000.0, 4800, 0.5, 1.0);
        let frames = 14400;
        let mut out = vec![0.0f32; frames];
        let mut input = vec![0.0f32; frames];
        input[0] = 1.0; // impulse at frame 0

        {
            let in_slice = [&input[..]];
            let mut out_slice = [&mut out[..]];
            d.process(&in_slice, &mut out_slice, frames);
        }

        // After 100ms (4800 samples), the delayed impulse appears
        let echo_onset = out[4800].abs();
        assert!(echo_onset > 0.9, "expected echo at sample 4800, got {echo_onset}");

        // Before the delay time, output should be near zero
        let pre_echo_max = out[..4800].iter().map(|&x| x.abs()).fold(0.0f32, f32::max);
        assert!(pre_echo_max < 0.01, "no echo before delay time, max={pre_echo_max}");

        // With feedback 0.5, second echo at sample 9600 should be ~0.5
        let second_echo = out[9600].abs();
        assert!(second_echo > 0.4 && second_echo < 0.6, "second echo at ~0.5, got {second_echo}");
    }

// ── Metronome click generator ───────────────────────────────────

/// Generates a short 1 kHz sine click on beat transitions.
///
/// Pre-computes a 480-sample (10ms at 48kHz) sine burst.
/// When triggered, the node plays through the buffer once,
/// then deactivates until the next trigger.
pub struct MetronomeNode {
    click_buf: Vec<f32>,
    active: bool,
    pos: usize,
}

impl MetronomeNode {
    pub fn new(sample_rate: f32) -> Self {
        let len = (sample_rate * 0.01) as usize; // 10 ms click
        let mut click_buf = Vec::with_capacity(len);
        for i in 0..len {
            let t = i as f32 / sample_rate;
            // 1 kHz sine with exponential decay envelope
            let env = (-t * 200.0).exp();
            let sample = (t * 1000.0 * std::f32::consts::TAU).sin() * env * 0.3;
            click_buf.push(sample);
        }
        Self { click_buf, active: false, pos: 0 }
    }

    /// Trigger the click sound on the next process call.
    pub fn trigger(&mut self) {
        self.active = true;
        self.pos = 0;
    }
}

impl AudioNode for MetronomeNode {
    fn name(&self) -> &str { "Metronome" }
    fn num_inputs(&self) -> usize { 0 }
    fn num_outputs(&self) -> usize { 1 }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        if !self.active {
            outputs[0][..frames].fill(0.0);
            return;
        }
        let buf = &self.click_buf;
        let remaining = buf.len().saturating_sub(self.pos);
        let n = frames.min(remaining);
        outputs[0][..n].copy_from_slice(&buf[self.pos..self.pos + n]);
        outputs[0][n..frames].fill(0.0);
        self.pos += n;
        if self.pos >= buf.len() {
            self.active = false;
        }
    }
}

// ── Saturation (tanh soft-clip) ──────────────────────────────────

/// Simple tanh-based saturation with drive control.
/// Adds warmth and harmonic content.
pub struct SaturationNode {
    drive: f32, // 1.0 = clean, higher = more distortion
}

impl SaturationNode {
    pub fn new(drive: f32) -> Self {
        Self { drive: drive.clamp(0.5, 20.0) }
    }
    pub fn set_drive(&mut self, d: f32) { self.drive = d.clamp(0.5, 20.0); }
}

impl AudioNode for SaturationNode {
    fn name(&self) -> &str { "saturation" }
    fn num_inputs(&self) -> usize { 1 }
    fn num_outputs(&self) -> usize { 1 }

    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let input = inputs[0];
        let out = &mut outputs[0];
        for i in 0..frames {
            out[i] = (input[i] * self.drive).tanh() / self.drive.tanh();
        }
    }
}

// ── Chorus (modulated short delay) ───────────────────────────────

/// Stereo chorus: two modulated delay lines with LFO.
/// Creates a wide, thickening effect.
#[allow(dead_code)]
pub struct ChorusNode {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    pos: usize,
    lfo_phase: f32,
    rate: f32,
    #[allow(dead_code)]
    depth: f32,
    mix: f32,
    #[allow(dead_code)]
    sample_rate: f32,
}

impl ChorusNode {
    pub fn new(sample_rate: f32, rate: f32, depth: f32, mix: f32) -> Self {
        let max_delay = (sample_rate * 0.03) as usize; // 30ms max
        Self {
            buf_l: vec![0.0; max_delay],
            buf_r: vec![0.0; max_delay],
            pos: 0,
            lfo_phase: 0.0,
            rate,
            depth: depth.clamp(0.0, 1.0),
            mix: mix.clamp(0.0, 1.0),
            sample_rate,
        }
    }
}

impl AudioNode for ChorusNode {
    fn name(&self) -> &str { "chorus" }
    fn num_inputs(&self) -> usize { 1 }
    fn num_outputs(&self) -> usize { 2 }

    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let input = inputs[0];
        let (out_l_slice, out_r_slice) = outputs.split_at_mut(1);
        let out_l = &mut out_l_slice[0];
        let out_r = &mut out_r_slice[0];
        let max_delay = self.buf_l.len();
        let base_delay = (self.sample_rate * 0.01) as usize;
        let mod_range = (self.sample_rate * 0.005) as usize;

        for i in 0..frames {
            let lfo = (self.lfo_phase * TAU).sin();
            let lfo2 = (self.lfo_phase * TAU + 1.2).sin();
            let dl = (base_delay as f32 + lfo * mod_range as f32) as usize;
            let dr = (base_delay as f32 + lfo2 * mod_range as f32) as usize;
            let dl = dl.min(max_delay - 1);
            let dr = dr.min(max_delay - 1);

            let rl = (self.pos + max_delay - dl) % max_delay;
            let rr = (self.pos + max_delay - dr) % max_delay;
            let wet_l = self.buf_l[rl];
            let wet_r = self.buf_r[rr];

            self.buf_l[self.pos] = input[i];
            self.buf_r[self.pos] = input[i];
            self.pos = (self.pos + 1) % max_delay;

            out_l[i] = input[i] * (1.0 - self.mix) + wet_l * self.mix;
            out_r[i] = input[i] * (1.0 - self.mix) + wet_r * self.mix;

            self.lfo_phase += self.rate / self.sample_rate;
            if self.lfo_phase >= 1.0 { self.lfo_phase -= 1.0; }
        }
    }
}

// ── 3-band Parametric EQ ─────────────────────────────────────────

/// Three-band EQ with low-shelf, peaking mid, and high-shelf.
/// Uses biquad filters (RBJ cookbook formulas).
pub struct EqNode {
    sample_rate: f32,
    // Low shelf
    low_gain_db: f32,
    low_freq: f32,
    low_b0: f32, low_b1: f32, low_b2: f32, low_a1: f32, low_a2: f32,
    low_x1: f32, low_x2: f32, low_y1: f32, low_y2: f32,
    // Peaking mid
    mid_gain_db: f32,
    mid_freq: f32,
    mid_q: f32,
    mid_b0: f32, mid_b1: f32, mid_b2: f32, mid_a1: f32, mid_a2: f32,
    mid_x1: f32, mid_x2: f32, mid_y1: f32, mid_y2: f32,
    // High shelf
    high_gain_db: f32,
    high_freq: f32,
    high_b0: f32, high_b1: f32, high_b2: f32, high_a1: f32, high_a2: f32,
    high_x1: f32, high_x2: f32, high_y1: f32, high_y2: f32,
}

impl EqNode {
    pub fn new(sample_rate: f32) -> Self {
        let mut eq = Self {
            sample_rate,
            low_gain_db: 0.0, low_freq: 200.0,
            low_b0: 1.0, low_b1: 0.0, low_b2: 0.0, low_a1: 0.0, low_a2: 0.0,
            low_x1: 0.0, low_x2: 0.0, low_y1: 0.0, low_y2: 0.0,
            mid_gain_db: 0.0, mid_freq: 1000.0, mid_q: 0.7,
            mid_b0: 1.0, mid_b1: 0.0, mid_b2: 0.0, mid_a1: 0.0, mid_a2: 0.0,
            mid_x1: 0.0, mid_x2: 0.0, mid_y1: 0.0, mid_y2: 0.0,
            high_gain_db: 0.0, high_freq: 5000.0,
            high_b0: 1.0, high_b1: 0.0, high_b2: 0.0, high_a1: 0.0, high_a2: 0.0,
            high_x1: 0.0, high_x2: 0.0, high_y1: 0.0, high_y2: 0.0,
        };
        eq.recalc_low();
        eq.recalc_mid();
        eq.recalc_high();
        eq
    }

    pub fn set_low(&mut self, freq: f32, gain_db: f32) {
        self.low_freq = freq.clamp(20.0, 2000.0);
        self.low_gain_db = gain_db.clamp(-12.0, 12.0);
        self.recalc_low();
    }
    pub fn set_mid(&mut self, freq: f32, gain_db: f32, q: f32) {
        self.mid_freq = freq.clamp(200.0, 8000.0);
        self.mid_gain_db = gain_db.clamp(-12.0, 12.0);
        self.mid_q = q.clamp(0.3, 10.0);
        self.recalc_mid();
    }
    pub fn set_high(&mut self, freq: f32, gain_db: f32) {
        self.high_freq = freq.clamp(2000.0, 18000.0);
        self.high_gain_db = gain_db.clamp(-12.0, 12.0);
        self.recalc_high();
    }

    fn recalc_low(&mut self) { self.low_shelf_coeffs(); }
    fn recalc_mid(&mut self) { self.mid_peak_coeffs(); }
    fn recalc_high(&mut self) { self.high_shelf_coeffs(); }

    fn low_shelf_coeffs(&mut self) {
        let a = 10.0f32.powf(self.low_gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * self.low_freq / self.sample_rate;
        let sn = w0.sin(); let cs = w0.cos();
        let alpha = sn / 2.0 * ((a + 1.0/a) * (1.0/0.707 - 1.0) + 2.0).sqrt();
        let b0 = a * ((a+1.0) - (a-1.0)*cs + 2.0*a.sqrt()*alpha);
        let b1 = 2.0*a * ((a-1.0) - (a+1.0)*cs);
        let b2 = a * ((a+1.0) - (a-1.0)*cs - 2.0*a.sqrt()*alpha);
        let a0_inv = 1.0 / ((a+1.0) + (a-1.0)*cs + 2.0*a.sqrt()*alpha);
        self.low_b0 = b0 * a0_inv; self.low_b1 = b1 * a0_inv; self.low_b2 = b2 * a0_inv;
        self.low_a1 = -2.0 * ((a-1.0) + (a+1.0)*cs) * a0_inv;
        self.low_a2 = ((a+1.0) + (a-1.0)*cs - 2.0*a.sqrt()*alpha) * a0_inv;
    }

    fn mid_peak_coeffs(&mut self) {
        let a = 10.0f32.powf(self.mid_gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * self.mid_freq / self.sample_rate;
        let sn = w0.sin(); let cs = w0.cos();
        let alpha = sn * (2.0f32.ln() / 2.0 * self.mid_q).sinh();
        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cs;
        let b2 = 1.0 - alpha * a;
        let a0_inv = 1.0 / (1.0 + alpha / a);
        self.mid_b0 = b0 * a0_inv; self.mid_b1 = b1 * a0_inv; self.mid_b2 = b2 * a0_inv;
        self.mid_a1 = 2.0 * cs * a0_inv;
        self.mid_a2 = -(1.0 - alpha / a) * a0_inv;
    }

    fn high_shelf_coeffs(&mut self) {
        let a = 10.0f32.powf(self.high_gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * self.high_freq / self.sample_rate;
        let sn = w0.sin(); let cs = w0.cos();
        let alpha = sn / 2.0 * ((a + 1.0/a) * (1.0/0.707 - 1.0) + 2.0).sqrt();
        let b0 = a * ((a+1.0) + (a-1.0)*cs + 2.0*a.sqrt()*alpha);
        let b1 = -2.0*a * ((a-1.0) + (a+1.0)*cs);
        let b2 = a * ((a+1.0) + (a-1.0)*cs - 2.0*a.sqrt()*alpha);
        let a0_inv = 1.0 / ((a+1.0) - (a-1.0)*cs + 2.0*a.sqrt()*alpha);
        self.high_b0 = b0 * a0_inv; self.high_b1 = b1 * a0_inv; self.high_b2 = b2 * a0_inv;
        self.high_a1 = 2.0 * ((a-1.0) - (a+1.0)*cs) * a0_inv;
        self.high_a2 = -((a+1.0) - (a-1.0)*cs - 2.0*a.sqrt()*alpha) * a0_inv;
    }
}

impl AudioNode for EqNode {
    fn name(&self) -> &str { "3-band EQ" }
    fn num_inputs(&self) -> usize { 1 }
    fn num_outputs(&self) -> usize { 1 }

    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let input = if inputs.is_empty() || inputs[0].len() < frames { return; } else { inputs[0] };
        let out = &mut outputs[0];

        for i in 0..frames {
            let x = input[i];

            // Low shelf
            let yl = self.low_b0 * x + self.low_b1 * self.low_x1 + self.low_b2 * self.low_x2
                    - self.low_a1 * self.low_y1 - self.low_a2 * self.low_y2;
            self.low_x2 = self.low_x1; self.low_x1 = x;
            self.low_y2 = self.low_y1; self.low_y1 = yl;

            // Peaking mid
            let ym = self.mid_b0 * yl + self.mid_b1 * self.mid_x1 + self.mid_b2 * self.mid_x2
                    - self.mid_a1 * self.mid_y1 - self.mid_a2 * self.mid_y2;
            self.mid_x2 = self.mid_x1; self.mid_x1 = yl;
            self.mid_y2 = self.mid_y1; self.mid_y1 = ym;

            // High shelf
            let yh = self.high_b0 * ym + self.high_b1 * self.high_x1 + self.high_b2 * self.high_x2
                    - self.high_a1 * self.high_y1 - self.high_a2 * self.high_y2;
            self.high_x2 = self.high_x1; self.high_x1 = ym;
            self.high_y2 = self.high_y1; self.high_y1 = yh;

            out[i] = yh;
        }
    }
}
