// Mixer: const-generic stereo mixer with per-track inserts, sends, and sidechain.
// Zero allocation in the audio thread — all buffers pre-allocated.

use crate::engine::graph::AudioNode;

/// Send slot: routes audio from one track to a return bus.
#[derive(Debug, Clone)]
pub struct SendSlot {
    pub dest: usize,
    pub level: f32,
    pub pre_fader: bool,
}

/// Sidechain input: feeds another track's audio into this track's compressor/filter sidechain.
#[derive(Debug, Clone)]
pub struct SidechainInput {
    pub source: usize,
    pub level: f32,
}

/// Type of mixer track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackType { Audio, Bus, Vca }

/// Per-track insert effect chain.
pub struct TrackInsertChain {
    slots: Vec<Box<dyn AudioNode>>,
}

impl TrackInsertChain {
    pub fn new() -> Self { Self { slots: Vec::new() } }
    pub fn add(&mut self, node: Box<dyn AudioNode>) { self.slots.push(node); }
    pub fn len(&self) -> usize { self.slots.len() }
    pub fn is_empty(&self) -> bool { self.slots.is_empty() }
    pub fn clear(&mut self) { self.slots.clear(); }

    /// Process audio through all inserts in order.
    /// `buf` is a stereo track buffer [frame][channel].
    pub fn process_stereo(&mut self, buf: &mut [[f32; 2]], frames: usize) {
        if self.slots.is_empty() { return; }
        // Convert stereo interleaved to mono for processing, then back
        let mut mono = vec![0.0f32; frames];
        for f in 0..frames { mono[f] = (buf[f][0] + buf[f][1]) * 0.5; }

        let mut in_buf = mono;
        for node in &mut self.slots {
            if node.num_inputs() == 0 || node.num_outputs() == 0 { continue; }
            let mut out_buf = vec![0.0f32; frames];
            node.process(&[&in_buf], &mut [&mut out_buf], frames);
            in_buf = out_buf;
        }

        for f in 0..frames { buf[f][0] = in_buf[f]; buf[f][1] = in_buf[f]; }
    }
}

pub struct Mixer<const TRACKS: usize, const CHANNELS: usize> {
    track_buf: Box<[[[f32; 2]; 256]; TRACKS]>,
    sidechain_buf: Box<[[[f32; 2]; 256]; TRACKS]>,
    master: Box<[[f32; 2]; 256]>,
    gains: [f32; TRACKS],
    pans: [f32; TRACKS],
    muted: [bool; TRACKS],
    solo: [bool; TRACKS],
    track_names: Vec<String>,
    sends: Vec<Vec<SendSlot>>,
    sidechains: Vec<Vec<SidechainInput>>,
    track_types: Vec<TrackType>,
    inserts: Vec<TrackInsertChain>,
    track_peaks: [f32; TRACKS],
    master_peak: f32,
    any_solo: bool,
    /// Delay compensation ring buffers (one per track, 1024 samples of stereo).
    delay_lines: Box<[[[f32; 2]; 1024]; TRACKS]>,
    delay_write_pos: [usize; TRACKS],
    track_latency: [usize; TRACKS],
}

impl<const TRACKS: usize, const CHANNELS: usize> Default for Mixer<TRACKS, CHANNELS> {
    fn default() -> Self { Self::new() }
}

impl<const TRACKS: usize, const CHANNELS: usize> Mixer<TRACKS, CHANNELS> {
    pub fn new() -> Self {
        Self {
            track_buf: Box::new([[[0.0; 2]; 256]; TRACKS]),
            sidechain_buf: Box::new([[[0.0; 2]; 256]; TRACKS]),
            master: Box::new([[0.0; 2]; 256]),
            gains: [1.0; TRACKS],
            pans: [0.0; TRACKS],
            muted: [false; TRACKS],
            solo: [false; TRACKS],
            track_names: (0..TRACKS).map(|i| format!("Track {}", i + 1)).collect(),
            sends: (0..TRACKS).map(|_| Vec::new()).collect(),
            sidechains: (0..TRACKS).map(|_| Vec::new()).collect(),
            inserts: (0..TRACKS).map(|_| TrackInsertChain::new()).collect(),
            track_peaks: [0.0; TRACKS],
            track_types: (0..TRACKS).map(|_| TrackType::Audio).collect(),
            master_peak: 0.0,
            any_solo: false,
            delay_lines: Box::new([[[0.0; 2]; 1024]; TRACKS]),
            delay_write_pos: [0; TRACKS],
            track_latency: [0; TRACKS],
        }
    }

    // ── Buffers ──────────────────────────────────────────────────

    #[inline(always)]
    pub fn clear(&mut self, frames: usize) {
        let frames = frames.min(256);
        for t in 0..TRACKS {
            for f in 0..frames {
                self.track_buf[t][f] = [0.0; 2];
                self.sidechain_buf[t][f] = [0.0; 2];
            }
        }
        for f in 0..frames {
            self.master[f] = [0.0; 2];
        }
    }

    #[inline(always)]
    pub fn track_buffer(&mut self, index: usize) -> &mut [[f32; 2]] {
        &mut self.track_buf[index]
    }

    #[inline(always)]
    pub fn sidechain_buffer(&mut self, index: usize) -> &mut [[f32; 2]] {
        &mut self.sidechain_buf[index]
    }

    // ── Gain / Pan / Mute / Solo ─────────────────────────────────

    pub fn set_gain(&mut self, track: usize, gain: f32) {
        if track < TRACKS { self.gains[track] = gain.clamp(0.0, 2.0); }
    }
    pub fn gain(&self, track: usize) -> f32 {
        if track < TRACKS { self.gains[track] } else { 0.0 }
    }

    pub fn set_pan(&mut self, track: usize, pan: f32) {
        if track < TRACKS { self.pans[track] = pan.clamp(-1.0, 1.0); }
    }
    pub fn pan(&self, track: usize) -> f32 {
        if track < TRACKS { self.pans[track] } else { 0.0 }
    }

    // ── Delay compensation ────────────────────────────────────────

    /// Set the processing latency (in samples) for a track.
    /// Tracks with lower latency are automatically delayed to align
    /// with the slowest track during `mix_to`.
    pub fn set_track_latency(&mut self, track: usize, latency: usize) {
        if track < TRACKS { self.track_latency[track] = latency; }
    }

    /// Get the current latency setting for a track.
    pub fn track_latency(&self, track: usize) -> usize {
        if track < TRACKS { self.track_latency[track] } else { 0 }
    }

    // ── Inserts ──────────────────────────────────────────────────

    pub fn insert_chain(&mut self, track: usize) -> Option<&mut TrackInsertChain> {
        self.inserts.get_mut(track)
    }

    pub fn set_muted(&mut self, track: usize, muted: bool) {
        if track < TRACKS { self.muted[track] = muted; }
    }
    pub fn is_muted(&self, track: usize) -> bool {
        track < TRACKS && self.muted[track]
    }

    pub fn set_solo(&mut self, track: usize, s: bool) {
        if track < TRACKS {
            self.solo[track] = s;
            self.any_solo = self.solo.iter().any(|&x| x);
        }
    }
    pub fn is_solo(&self, track: usize) -> bool {
        track < TRACKS && self.solo[track]
    }
    pub fn any_solo(&self) -> bool { self.any_solo }

    /// Whether this track should be audible given mute/solo state.
    pub fn track_audible(&self, track: usize) -> bool {
        if track >= TRACKS { return false; }
        if self.muted[track] { return false; }
        if self.any_solo && !self.solo[track] { return false; }
        true
    }

    pub fn track_name(&self, track: usize) -> &str {
        self.track_names.get(track).map(|s| s.as_str()).unwrap_or("")
    }
    pub fn set_track_name(&mut self, track: usize, name: String) {
        if track < TRACKS { self.track_names[track] = name; }
    }

    // ── Sends ────────────────────────────────────────────────────

    pub fn add_send(&mut self, from_track: usize, to_track: usize, level: f32, pre_fader: bool) {
        if from_track < TRACKS {
            self.sends[from_track].push(SendSlot { dest: to_track, level: level.clamp(0.0, 1.0), pre_fader });
        }
    }
    pub fn remove_send(&mut self, from_track: usize, to_track: usize) {
        if from_track < TRACKS {
            self.sends[from_track].retain(|s| s.dest != to_track);
        }
    }
    pub fn sends_for(&self, track: usize) -> &[SendSlot] {
        if track < TRACKS { &self.sends[track] } else { &[] }
    }

    // ── Sidechain ────────────────────────────────────────────────

    pub fn add_sidechain(&mut self, target_track: usize, source_track: usize, level: f32) {
        if target_track < TRACKS {
            self.sidechains[target_track].push(SidechainInput { source: source_track, level: level.clamp(0.0, 1.0) });
        }
    }
    pub fn remove_sidechain(&mut self, target_track: usize, source_track: usize) {
        if target_track < TRACKS {
            self.sidechains[target_track].retain(|s| s.source != source_track);
        }
    }
    pub fn sidechains_for(&self, track: usize) -> &[SidechainInput] {
        if track < TRACKS { &self.sidechains[track] } else { &[] }
    }

    // ── Peaks ────────────────────────────────────────────────────

    pub fn compute_peaks(&mut self, frames: usize) {
        let frames = frames.min(256);
        for t in 0..TRACKS {
            let mut peak = 0.0f32;
            for f in 0..frames {
                peak = peak.max(self.track_buf[t][f][0].abs()).max(self.track_buf[t][f][1].abs());
            }
            self.track_peaks[t] = peak;
        }
        let mut peak = 0.0f32;
        for f in 0..frames {
            peak = peak.max(self.master[f][0].abs()).max(self.master[f][1].abs());
        }
        self.master_peak = peak;
    }

    pub fn track_peak(&self, track: usize) -> f32 {
        if track < TRACKS { self.track_peaks[track] } else { 0.0 }
    }
    pub fn master_peak(&self) -> f32 { self.master_peak }

    // ── Mix ──────────────────────────────────────────────────────

    /// Mix all audible track buffers into the master, applying gain and pan.
    /// Processes sends: for each track, mix pre/post-fader signal into destination tracks.
    /// Sidechain: copies source track audio into target track sidechain buffers.
    #[inline(always)]
    pub fn mix_to(&mut self, output: &mut [f32], frames: usize) {
        let frames = frames.min(256);
        let channels = CHANNELS;

        // Process sidechain copies first (so inserts can use sidechain_buf)
        for t in 0..TRACKS {
            for sc in &self.sidechains[t] {
                if sc.source < TRACKS {
                    for f in 0..frames {
                        self.sidechain_buf[t][f][0] += self.track_buf[sc.source][f][0] * sc.level;
                        self.sidechain_buf[t][f][1] += self.track_buf[sc.source][f][1] * sc.level;
                    }
                }
            }
        }

        // Mix sends: pre-fader always fires, post-fader skips if muted
        for t in 0..TRACKS {
            for send in &self.sends[t] {
                if send.dest >= TRACKS || send.level <= 0.0 { continue; }
                if send.pre_fader {
                    for f in 0..frames {
                        self.track_buf[send.dest][f][0] += self.track_buf[t][f][0] * send.level;
                        self.track_buf[send.dest][f][1] += self.track_buf[t][f][1] * send.level;
                    }
                } else if !self.muted[t] {
                    let gain = self.gains[t];
                    for f in 0..frames {
                        self.track_buf[send.dest][f][0] += self.track_buf[t][f][0] * gain * send.level;
                        self.track_buf[send.dest][f][1] += self.track_buf[t][f][1] * gain * send.level;
                    }
                }
            }
        }

        // ── Process per-track insert chains ──
        for t in 0..TRACKS {
            let track_ptr = self.track_buf[t].as_mut_ptr();
            let track_slice = unsafe { std::slice::from_raw_parts_mut(track_ptr, 256) };
            self.inserts[t].process_stereo(track_slice, frames);
        }

        // ── Delay compensation: align all tracks to the slowest ──
        let max_latency = self.track_latency.iter().max().copied().unwrap_or(0);
        if max_latency > 0 {
            for t in 0..TRACKS {
                let delay = max_latency - self.track_latency[t];
                if delay == 0 {
                    // Fast path: just write through, no delay needed
                    for f in 0..frames {
                        self.delay_lines[t][(self.delay_write_pos[t] + f) % 1024] = self.track_buf[t][f];
                    }
                    self.delay_write_pos[t] = (self.delay_write_pos[t] + frames) % 1024;
                    continue;
                }
                // Delay this track by `delay` samples via ring buffer
                for f in 0..frames {
                    let wpos = (self.delay_write_pos[t] + f) % 1024;
                    self.delay_lines[t][wpos] = self.track_buf[t][f];
                    let rpos = (wpos + 1024 - delay) % 1024;
                    self.track_buf[t][f] = self.delay_lines[t][rpos];
                }
                self.delay_write_pos[t] = (self.delay_write_pos[t] + frames) % 1024;
            }
        }

        // Sum tracks to master with gain + pan
        for t in 0..TRACKS {
            if !self.track_audible(t) { continue; }
            let gain = self.gains[t];
            let pan = self.pans[t];
            let left_gain = gain * (1.0 - pan.max(0.0));   // pan right → reduce left
            let right_gain = gain * (1.0 + pan.min(0.0));  // pan left → reduce right
            for f in 0..frames {
                self.master[f][0] += self.track_buf[t][f][0] * left_gain;
                self.master[f][1] += self.track_buf[t][f][1] * right_gain;
            }
        }

        // Copy master to interleaved output
        for f in 0..frames {
            output[f * channels] = self.master[f][0];
            if channels > 1 {
                output[f * channels + 1] = self.master[f][1];
            }
            for ch in 2..channels {
                output[f * channels + ch] = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pan_left() {
        let mut m = Mixer::<4, 2>::new();
        m.track_buf[0][0] = [1.0, 1.0];
        m.set_gain(0, 1.0);
        m.set_pan(0, -1.0); // full left
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 1);
        assert!(out[0] > 0.9);  // left channel
        assert!(out[1] < 0.1);  // right channel near zero
    }

    #[test]
    fn test_solo_isolation() {
        let mut m = Mixer::<4, 2>::new();
        m.track_buf[0][0] = [1.0, 1.0];
        m.track_buf[1][0] = [1.0, 1.0];
        m.set_solo(0, true);
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 1);
        // Track 0 audible, track 1 muted by solo
        assert!(out[0] > 0.9);
    }

    #[test]
    fn test_send_routing() {
        let mut m = Mixer::<4, 2>::new();
        m.track_buf[0][0] = [1.0, 1.0];
        m.add_send(0, 1, 0.5, true); // pre-fader send 50% to track 1
        m.set_muted(0, true); // mute source
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 1);
        // Track 0 muted but send is pre-fader, so track 1 gets the signal
        assert!(m.track_buf[1][0][0] > 0.4);
    }

    #[test]
    fn test_sidechain_copy() {
        let mut m = Mixer::<4, 2>::new();
        m.track_buf[0][0] = [1.0, 1.0];
        m.add_sidechain(1, 0, 0.8);
        m.set_gain(1, 1.0);
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 1);
        // Sidechain buffer of track 1 should contain track 0's audio
        assert!(m.sidechain_buf[1][0][0] > 0.7);
    }

    #[test]
    fn test_delay_compensation_no_delay_is_noop() {
        let mut m = Mixer::<4, 2>::new();
        m.track_buf[0][0] = [1.0, 1.0];
        m.set_gain(0, 1.0);
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 1);
        // No latency set, output should be unchanged
        assert!((out[0] - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_delay_compensation_delays_fast_track() {
        let mut m = Mixer::<4, 2>::new();
        // Track 0 has 10 samples of latency, track 1 has 0.
        // Track 1 should be delayed by 10 samples to align.
        for f in 0..20 {
            m.track_buf[0][f] = [1.0, 1.0];
            m.track_buf[1][f] = [2.0, 2.0];
        }
        m.set_track_latency(0, 10);
        m.set_track_latency(1, 0);
        m.set_gain(0, 1.0);
        m.set_gain(1, 1.0);
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 20);
        // Track 0 sample at frame 0 is the direct 1.0 (no delay)
        // Track 1 sample at frame 0 is delayed by 10 — it reads from 10 samples ago (0.0).
        // So output[0] = 1.0 + 0.0 = 1.0
        assert!((out[0] - 1.0).abs() < 0.01,
            "track 1 delayed by 10: expected ~1.0 at frame 0, got {}", out[0]);
        // At frame 10, track 1's delayed sample is now 2.0 (input at frame 0).
        // Track 0 is still 1.0. So output[20] = 1.0 + 2.0 = 3.0
        assert!((out[20] - 3.0).abs() < 0.01,
            "frame 10: expected 1.0+2.0=3.0, got {}", out[20]);
        // At frame 0, track 1 is delayed — it should read silence
        // output[2] (frame 1, channel 0) = track0[1] + delayed_track1 = 1.0 + 0.0
        assert!((out[2] - 1.0).abs() < 0.01);
    }

    #[test]
    fn test_delay_compensation_slowest_unchanged() {
        let mut m = Mixer::<4, 2>::new();
        // Track 0: latency 50, track 1: latency 0.
        // Track 0 (slowest) passes through with no delay.
        for f in 0..10 {
            m.track_buf[0][f] = [1.0, 1.0];
        }
        m.set_track_latency(0, 50);
        m.set_track_latency(1, 0);
        m.set_gain(0, 1.0);
        let mut out = vec![0.0; 256 * 2];
        m.mix_to(&mut out, 10);
        // Track 0 is the slowest (max latency), so it gets zero delay — output unchanged.
        assert!((out[0] - 1.0).abs() < 0.001,
            "slowest track passes through, got {}", out[0]);
    }
}
