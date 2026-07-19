// Step sequencer — FL Studio-style 16th-note step grid.
//
// Each channel has a MIDI note and 16 on/off steps. The sequencer
// is ticked from the audio callback and generates note-on/off
// events based on the current transport position.

use crate::engine::transport::Transport;

pub struct StepSequencer {
    pub channels: Vec<Channel>,
    steps_per_beat: u32,
    total_steps: u32,
    last_step: i32,
    held_notes: Vec<(usize, u8)>,
    /// Pre-allocated event buffer — reused every tick to avoid allocation.
    event_buf: Vec<(usize, u8, u8, bool)>,
}

#[derive(Debug, Clone)]
pub struct Channel {
    pub name: String,
    pub note: u8,
    pub steps: [bool; 16],
    pub muted: bool,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            name: String::new(),
            note: 60, // C4
            steps: [false; 16],
            muted: false,
        }
    }
}

impl StepSequencer {
    pub fn new(channels: Vec<Channel>) -> Self {
        Self {
            channels,
            steps_per_beat: 4,
            total_steps: 16,
            last_step: -1,
            held_notes: Vec::with_capacity(16),
            event_buf: Vec::with_capacity(32),
        }
    }

    /// Create a default sequencer with 8 channels (C4 through C5).
    pub fn default_8() -> Self {
        let channels: Vec<Channel> = (0..8)
            .map(|i| {
                let (name, note, steps) = match i {
                    0 => ("Kick".into(), 0, [
                        true, false, false, false,
                        true, false, false, false,
                        true, false, false, false,
                        true, false, false, false,
                    ]),
                    1 => ("Snare".into(), 1, [
                        false, false, false, false,
                        true, false, false, false,
                        false, false, false, false,
                        true, false, false, false,
                    ]),
                    2 => ("HiHat".into(), 2, [
                        false, true, false, true,
                        false, true, false, true,
                        false, true, false, true,
                        false, true, false, true,
                    ]),
                    _ => (format!("Syn {}", i - 2), 60 + (i as u8 - 3) * 2, [false; 16]),
                };
                Channel { name, note, steps, muted: false }
            })
            .collect();
        Self::new(channels)
    }

    pub fn tick(&mut self, transport: &Transport) -> &[(usize, u8, u8, bool)] {
        self.event_buf.clear();

        if !transport.playing() {
            for &(ci, note) in &self.held_notes {
                self.event_buf.push((ci, note, 0, false));
            }
            self.held_notes.clear();
            self.last_step = -1;
            return &self.event_buf;
        }

        let current_step = self.current_step(transport);

        if current_step != self.last_step && current_step >= 0 {
            for &(ci, note) in &self.held_notes {
                self.event_buf.push((ci, note, 0, false));
            }
            self.held_notes.clear();

            for (ci, ch) in self.channels.iter().enumerate() {
                if !ch.muted && current_step < 16 && ch.steps[current_step as usize] {
                    self.event_buf.push((ci, ch.note, 100, true));
                    self.held_notes.push((ci, ch.note));
                }
            }

            self.last_step = current_step;
        }

        &self.event_buf
    }

    fn current_step(&self, transport: &Transport) -> i32 {
        let beat = transport.beat_in_bar();
        let frac = transport.beat_fraction();
        let step_in_bar = (beat * self.steps_per_beat) + (frac * self.steps_per_beat as f32) as u32;
        (step_in_bar % self.total_steps) as i32
    }

    pub fn toggle_step(&mut self, channel: usize, step: usize) {
        if channel < self.channels.len() && step < 16 {
            self.channels[channel].steps[step] = !self.channels[channel].steps[step];
        }
    }

    pub fn set_step(&mut self, channel: usize, step: usize, on: bool) {
        if channel < self.channels.len() && step < 16 {
            self.channels[channel].steps[step] = on;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::transport::Transport;

    #[test]
    fn test_default_sequencer_has_8_channels() {
        let seq = StepSequencer::default_8();
        assert_eq!(seq.channels.len(), 8);
    }

    #[test]
    fn test_toggle_step() {
        let mut seq = StepSequencer::default_8();
        // Channel 0 step 0 is active by default (kick pattern); toggle it off
        assert!(seq.channels[0].steps[0]);
        seq.toggle_step(0, 0);
        assert!(!seq.channels[0].steps[0]);
        seq.toggle_step(0, 0);
        assert!(seq.channels[0].steps[0]);
    }

    #[test]
    fn test_tick_when_stopped_returns_empty() {
        let mut seq = StepSequencer::default_8();
        let t = Transport::new(48000.0);
        let events = seq.tick(&t);
        assert!(events.is_empty());
    }

    #[test]
    fn test_tick_produces_notes_when_playing() {
        let mut seq = StepSequencer::default_8();
        let mut t = Transport::new(48000.0);
        t.play();
        let events = seq.tick(&t);
        // First tick: step 0 should fire channel 0 kick (note 0)
        let has_kick = events.iter().any(|&(ci, n, v, on)| ci == 0 && n == 0 && v == 100 && on);
        assert!(has_kick, "kick should fire on step 0");
    }

    #[test]
    fn test_tick_muted_channel() {
        let mut seq = StepSequencer::default_8();
        seq.channels[0].muted = true;
        let mut t = Transport::new(48000.0);
        t.play();
        let events = seq.tick(&t);
        let has_kick = events.iter().any(|&(ci, n, _, _)| ci == 0 && n == 0);
        assert!(!has_kick, "muted channel should not produce notes");
    }
}
