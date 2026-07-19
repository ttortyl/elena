// Transport: sample-accurate position tracking and MIDI dispatch.
//
// No longer generates audio — that's moved to graph nodes (SynthNode).
// Transport owns the timeline: position, tempo, play/stop/record, loop points.

pub struct Transport {
    position: u64,
    playing: bool,
    recording: bool,
    tempo: f32,
    sample_rate: f32,
    samples_per_beat: u64,
    beat: u64,
    metronome: bool,
    loop_start: Option<u64>,
    loop_end: Option<u64>,
    /// Pending MIDI events to be dispatched to graph nodes.
    midi_queue: Vec<(u8, u8, bool)>,
    /// MIDI CC values (0-127). Index = CC number.
    cc: [u8; 128],
    /// Pitch bend value (-8192 to 8191).
    pitch_bend: i16,
    track_count: usize,
 }

impl Transport {
    pub fn new(sample_rate: f32) -> Self {
        let tempo = 120.0;
        let samples_per_beat = (60.0 / tempo * sample_rate) as u64;
        Self {
            position: 0,
            playing: false,
            recording: false,
            tempo,
            sample_rate,
            samples_per_beat,
            beat: 0,
            metronome: false,
            loop_start: None,
            loop_end: None,
            midi_queue: Vec::with_capacity(64),
            cc: [0; 128],
            pitch_bend: 0,
            track_count: 12,
        }
    }

    /// Handle a MIDI CC message.
    pub fn handle_cc(&mut self, cc_num: u8, value: u8) {
        self.cc[cc_num as usize] = value;
    }

    /// Get current CC value.
    pub fn cc(&self, num: u8) -> u8 { self.cc[num as usize] }

    /// Handle pitch bend (-8192 to 8191).
    pub fn handle_pitch_bend(&mut self, value: i16) {
        self.pitch_bend = value;
    }

    /// Get pitch bend as normalized -1.0 to 1.0.
    pub fn pitch_bend_norm(&self) -> f32 {
        self.pitch_bend as f32 / 8192.0
    }
    pub fn handle_note(&mut self, note: u8, velocity: u8, on: bool) {
        self.midi_queue.push((note, velocity, on));
    }

    /// Drain pending MIDI events. Called by the audio callback before
    /// passing events to the graph.
    pub fn drain_midi(&mut self) -> Vec<(u8, u8, bool)> {
        std::mem::replace(&mut self.midi_queue, Vec::with_capacity(64))
    }

    /// Advance the transport position by `frames` samples.
    /// Call this from the audio callback after processing.
    pub fn advance(&mut self, frames: usize) {
        if !self.playing {
            return;
        }
        for _ in 0..frames {
            self.position += 1;
            if self.position >= self.samples_per_beat {
                self.position -= self.samples_per_beat;
                self.beat += 1;
            }
            // Loop wrap
            if let Some(end) = self.loop_end
                && self.position >= end {
                    self.position = self.loop_start.unwrap_or(0);
                }
        }
    }

    // ── Controls ──────────────────────────────────────────────

    pub fn play(&mut self) { self.playing = true; }
    pub fn stop(&mut self) {
        self.playing = false;
        self.recording = false;
        self.position = 0;
        self.beat = 0;
    }
    pub fn pause(&mut self) { self.playing = false; }
    pub fn record(&mut self) { self.recording = !self.recording; }

    pub fn set_tempo(&mut self, bpm: f32) {
        self.tempo = bpm.clamp(20.0, 400.0);
        self.samples_per_beat = (60.0 / self.tempo * self.sample_rate) as u64;
    }

    pub fn set_metronome(&mut self, on: bool) { self.metronome = on; }
    pub fn set_loop(&mut self, start: Option<u64>, end: Option<u64>) {
        self.loop_start = start;
        self.loop_end = end;
    }

    pub fn set_track_count(&mut self, n: usize) { self.track_count = n; }

    // ── Getters ─────────────────────────────────────────────

    pub fn playing(&self) -> bool { self.playing }
    pub fn recording(&self) -> bool { self.recording }
    pub fn tempo(&self) -> f32 { self.tempo }
    pub fn sample_rate(&self) -> f32 { self.sample_rate }
    pub fn position(&self) -> u64 { self.position }
    pub fn beat(&self) -> u64 { self.beat }
    pub fn metronome_enabled(&self) -> bool { self.metronome }
    pub fn loop_start(&self) -> Option<u64> { self.loop_start }
    pub fn loop_end(&self) -> Option<u64> { self.loop_end }
    pub fn samples_per_beat(&self) -> u64 { self.samples_per_beat }

    /// Current bar number (4/4 time).
    pub fn bar(&self) -> u64 { self.beat / 4 }
    /// Beat within the current bar (0-3 for 4/4).
    pub fn beat_in_bar(&self) -> u32 { (self.beat % 4) as u32 }
    /// Fractional position within the current beat (0.0-1.0).
    pub fn beat_fraction(&self) -> f32 {
        if self.samples_per_beat == 0 { return 0.0; }
        (self.position % self.samples_per_beat) as f32 / self.samples_per_beat as f32
    }

    pub fn track_count(&self) -> usize { self.track_count }
    pub fn track_active(&self, _t: usize) -> bool { true }
}
