// Song mode — chains patterns from StepSequencer into a song arrangement.
//
// Each section references a named pattern (stored in an internal
// PatternManager) and specifies how many times it repeats. The song
// advances automatically as the transport plays through each pattern.

use crate::engine::pattern::PatternManager;
use crate::engine::sequencer::StepSequencer;
use crate::engine::transport::Transport;

/// A section in the song arrangement.
struct Section {
    pattern_name: String,
    repeats: usize,
}

/// Chains patterns from a StepSequencer into a song arrangement.
///
/// Patterns are stored in an internal [`PatternManager`] and referenced
/// by name. Each section plays its pattern for `repeats` times before
/// advancing to the next section. After the last section, the song
/// loops back to the first.
pub struct SongMode {
    sequencer: StepSequencer,
    pattern_manager: PatternManager,
    sections: Vec<Section>,
    current_section: usize,
    /// How many times the current section has completed.
    repeats_done: usize,
    /// Last observed bar. `None` until the first playing tick (or
    /// after a stop). Used to detect pattern completion.
    last_bar: Option<u64>,
    /// True when the current section's pattern hasn't been applied yet.
    needs_apply: bool,
    /// Pre-allocated event buffer — reused every tick.
    event_buf: Vec<(usize, u8, u8, bool)>,
}

impl SongMode {
    /// Create a new song mode wrapping the given sequencer.
    pub fn new(sequencer: StepSequencer) -> Self {
        SongMode {
            sequencer,
            pattern_manager: PatternManager::new(),
            sections: Vec::new(),
            current_section: 0,
            repeats_done: 0,
            last_bar: None,
            needs_apply: true,
            event_buf: Vec::with_capacity(32),
        }
    }

    /// Add a named pattern that sections can reference.
    ///
    /// Patterns must be added before any section that references them
    /// is played.
    pub fn add_pattern(&mut self, name: &str, steps: [[bool; 16]; 8]) {
        self.pattern_manager.add_pattern(name, steps);
    }

    /// Append a section that plays `pattern_name` for `repeats` times.
    ///
    /// The pattern must already have been added via [`add_pattern`].
    pub fn add_section(&mut self, pattern_name: &str, repeats: usize) {
        self.sections.push(Section {
            pattern_name: pattern_name.to_string(),
            repeats,
        });
    }

    /// Index of the currently playing section (0-based).
    pub fn current_section(&self) -> usize {
        self.current_section
    }

    /// Advance the song by one audio tick.
    ///
    /// Returns MIDI-style events as `(channel_index, note, velocity, on)` —
    /// the same format as [`StepSequencer::tick`].
    pub fn tick(&mut self, transport: &Transport) -> &[(usize, u8, u8, bool)] {
        self.event_buf.clear();

        if self.sections.is_empty() {
            return &self.event_buf;
        }

        // Apply the initial pattern on first tick.
        if self.needs_apply {
            self.apply_current_pattern();
            self.needs_apply = false;
        }

        // Detect pattern completion via bar increment. One bar = 16 steps
        // = one pattern cycle (4/4 time, 4 steps per beat).
        if transport.playing() {
            let bar = transport.bar();
            if let Some(prev) = self.last_bar {
                if bar > prev {
                    self.repeats_done += (bar - prev) as usize;
                }
            }
            self.last_bar = Some(bar);
        } else {
            self.last_bar = None;
        }

        // Advance to the next section when repeats are exhausted.
        while self.current_section < self.sections.len()
            && self.repeats_done >= self.sections[self.current_section].repeats
        {
            self.repeats_done = 0;
            self.current_section += 1;
            if self.current_section >= self.sections.len() {
                self.current_section = 0;
            }
            self.apply_current_pattern();
        }

        let events = self.sequencer.tick(transport);
        self.event_buf.extend_from_slice(events);
        &self.event_buf
    }

    /// Copy the current section's pattern steps into the sequencer channels.
    fn apply_current_pattern(&mut self) {
        if let Some(section) = self.sections.get(self.current_section) {
            let _ = self.pattern_manager.switch_to(&section.pattern_name);
            let pattern = self.pattern_manager.current_pattern();
            for (ch, seq_ch) in self.sequencer.channels.iter_mut().enumerate() {
                if ch < 8 {
                    seq_ch.steps = pattern.steps[ch];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::transport::Transport;

    /// Frames per 16th-note step at the given sample rate and tempo.
    fn step_frames(t: &Transport) -> usize {
        (t.sample_rate() * 60.0 / t.tempo() / 4.0) as usize
    }

    /// Advance the transport by `n` 16th-note steps.
#[allow(dead_code)]
    fn advance_steps(t: &mut Transport, n: usize) {
        let sf = step_frames(t);
        for _ in 0..n {
            t.advance(sf);
        }
    }

    // ── tests ──────────────────────────────────────────────────

    #[test]
    fn test_empty_song_no_events() {
        let seq = StepSequencer::default_8();
        let mut song = SongMode::new(seq);
        let mut t = Transport::new(48000.0);
        t.play();
        let events = song.tick(&t);
        assert!(events.is_empty());
        assert_eq!(song.current_section(), 0);
    }

    #[test]
    fn test_add_section_produces_note_events() {
        let seq = StepSequencer::default_8();
        let mut song = SongMode::new(seq);
        let mut t = Transport::new(48000.0);

        // Pattern with kick on step 0, channel 0.
        let mut steps = [[false; 16]; 8];
        steps[0][0] = true;
        song.add_pattern("beat", steps);
        song.add_section("beat", 4);

        t.play();
        let events = song.tick(&t);

        let has_kick = events.iter().any(|&(ci, _n, v, on)| ci == 0 && on && v > 0);
        assert!(has_kick, "tick should produce note events from the current pattern");
    }

    #[test]
    fn test_section_advances_after_repeats() {
        let seq = StepSequencer::default_8();
        let mut song = SongMode::new(seq);
        let mut t = Transport::new(48000.0);

        // Pattern A: kick on step 0 (channel 0).
        let mut pat_a = [[false; 16]; 8];
        pat_a[0][0] = true;
        song.add_pattern("A", pat_a);

        // Pattern B: snare on step 4 (channel 1).
        let mut pat_b = [[false; 16]; 8];
        pat_b[1][4] = true;
        song.add_pattern("B", pat_b);

        song.add_section("A", 2);
        song.add_section("B", 1);

        t.play();
        assert_eq!(song.current_section(), 0);

        let sf = step_frames(&t);

        // Tick through two full patterns (32 steps) one step at a time.
        // After 2 bar boundaries (at steps 16 and 32), repeats_done = 2,
        // which equals section 0's repeats → advance to section 1.
        for _i in 0..33 {
            song.tick(&t);
            t.advance(sf);
        }
        assert_eq!(
            song.current_section(),
            1,
            "should advance to section 1 after 2 repeats"
        );

        // Tick through one more pattern (16 steps). After 1 bar boundary,
        // section 1's repeats (1) are exhausted → wrap back to section 0.
        for _i in 0..17 {
            song.tick(&t);
            t.advance(sf);
        }
        assert_eq!(
            song.current_section(),
            0,
            "should wrap back to section 0 after section 1 completes"
        );
    }
}
