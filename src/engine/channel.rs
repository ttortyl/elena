// Channel strip: FL Studio-style per-channel sequencer + routing.
// Each strip has its own 16-step pattern, MIDI note, mute/solo,
// and output routing to a mixer track.

/// A single channel in the rack — one instrument slot with its own sequencer.
#[derive(Debug, Clone)]
pub struct ChannelStrip {
    pub name: String,
    pub note: u8,             // MIDI note to trigger
    pub steps: [bool; 16],    // step sequencer pattern
    pub muted: bool,
    pub solo: bool,
    /// Which mixer track this channel routes to (0-based).
    pub mixer_track: usize,
    /// MIDI channel (0-15) for output.
    pub midi_channel: u8,
    /// Color index for UI (0-7).
    pub color: u8,
}

impl Default for ChannelStrip {
    fn default() -> Self {
        Self {
            name: "Channel".into(),
            note: 60,
            steps: [false; 16],
            muted: false,
            solo: false,
            mixer_track: 0,
            midi_channel: 0,
            color: 0,
        }
    }
}

impl ChannelStrip {
    pub fn new(name: &str, note: u8, color: u8) -> Self {
        Self { name: name.into(), note, color, ..Default::default() }
    }

    pub fn toggle_step(&mut self, step: usize) {
        if step < 16 { self.steps[step] = !self.steps[step]; }
    }

    pub fn clear_steps(&mut self) { self.steps = [false; 16]; }
}

/// A rack of channel strips — the FL Studio Channel Rack.
#[derive(Debug, Clone)]
pub struct ChannelRack {
    pub strips: Vec<ChannelStrip>,
    /// Pattern name this rack belongs to.
    pub pattern_name: String,
}

impl Default for ChannelRack {
    fn default() -> Self {
        Self { strips: Vec::new(), pattern_name: "Pattern 1".into() }
    }
}

impl ChannelRack {
    pub fn new() -> Self { Self::default() }

    pub fn add_strip(&mut self, strip: ChannelStrip) -> usize {
        let idx = self.strips.len();
        self.strips.push(strip);
        idx
    }

    pub fn remove_strip(&mut self, idx: usize) -> Option<ChannelStrip> {
        if idx < self.strips.len() { Some(self.strips.remove(idx)) } else { None }
    }

    /// Tick all strips: return active notes for the current step.
    /// `step` is 0-15, `playing` is whether transport is running.
    pub fn tick(&self, step: usize, playing: bool) -> Vec<ChannelEvent> {
        if !playing || step >= 16 { return Vec::new(); }
        self.strips.iter().enumerate()
            .filter(|(_, s)| !s.muted && s.steps[step])
            .map(|(ci, s)| ChannelEvent {
                channel: ci,
                note: s.note,
                velocity: 100,
                mixer_track: s.mixer_track,
                midi_channel: s.midi_channel,
            })
            .collect()
    }

    pub fn strip_count(&self) -> usize { self.strips.len() }

    /// Clone a channel strip at index.
    pub fn duplicate(&mut self, idx: usize) -> Option<usize> {
        if idx < self.strips.len() {
            let mut strip = self.strips[idx].clone();
            strip.name = format!("{} (copy)", strip.name);
            Some(self.add_strip(strip))
        } else {
            None
        }
    }
}

/// Event emitted by a channel strip on a step.
#[derive(Debug, Clone, Copy)]
pub struct ChannelEvent {
    pub channel: usize,
    pub note: u8,
    pub velocity: u8,
    pub mixer_track: usize,
    pub midi_channel: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_channel_strip_default_steps_off() {
        let strip = ChannelStrip::default();
        assert!(strip.steps.iter().all(|&s| !s));
    }

    #[test]
    fn test_toggle_step() {
        let mut strip = ChannelStrip::default();
        strip.toggle_step(3);
        assert!(strip.steps[3]);
        strip.toggle_step(3);
        assert!(!strip.steps[3]);
    }

    #[test]
    fn test_rack_tick_produces_events() {
        let mut rack = ChannelRack::new();
        let mut kick = ChannelStrip::new("Kick", 36, 0);
        kick.steps[0] = true;
        rack.add_strip(kick);
        let events = rack.tick(0, true);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].note, 36);
    }

    #[test]
    fn test_rack_tick_respects_mute() {
        let mut rack = ChannelRack::new();
        let mut kick = ChannelStrip::new("Kick", 36, 0);
        kick.steps[0] = true;
        kick.muted = true;
        rack.add_strip(kick);
        let events = rack.tick(0, true);
        assert!(events.is_empty());
    }

    #[test]
    fn test_duplicate_strip() {
        let mut rack = ChannelRack::new();
        let kick = ChannelStrip::new("Kick", 36, 0);
        rack.add_strip(kick);
        let idx = rack.duplicate(0).unwrap();
        assert_eq!(rack.strips[idx].name, "Kick (copy)");
        assert_eq!(rack.strip_count(), 2);
    }
}
