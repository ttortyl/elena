// Piano roll — 16-step × 128-note MIDI grid.
//
// Stores note events (note, start_step, duration_steps, velocity)
// and supports querying which notes are active at any step.

/// A single MIDI note placed on the piano roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    note: u8,
    start_step: u8,
    duration_steps: u8,
    velocity: u8,
}

/// A 16-step × 128-note piano roll holding MIDI note events.
///
/// Steps are horizontal time slices; note values (0–127) are the
/// vertical axis.  A note is active at step `s` when
/// `start_step <= s < start_step + duration_steps`.
#[derive(Debug, Clone, Default)]
pub struct PianoRoll {
    notes: Vec<Note>,
}

impl PianoRoll {
    /// Create an empty piano roll.
    pub fn new() -> Self {
        Self { notes: Vec::new() }
    }

    /// Add a note event.  Returns the index of the inserted note.
    ///
    /// `start_step` and `duration_steps` are silently clamped to 0–15.
    /// `note` is silently clamped to 0–127.
    pub fn add_note(
        &mut self,
        note: u8,
        start_step: u8,
        duration_steps: u8,
        velocity: u8,
    ) -> usize {
        let idx = self.notes.len();
        self.notes.push(Note {
            note: note.min(127),
            start_step: start_step.min(15),
            duration_steps: duration_steps.min(15),
            velocity,
        });
        idx
    }

    /// Remove the first note matching `note` and `start_step`.
    /// Returns `true` if a note was removed.
    pub fn remove_note(&mut self, note: u8, start_step: u8) -> bool {
        if let Some(pos) = self
            .notes
            .iter()
            .position(|n| n.note == note && n.start_step == start_step)
        {
            self.notes.swap_remove(pos);
            true
        } else {
            false
        }
    }

    /// Return every note active at `step` as `(note, velocity, duration_steps)`.
    ///
    /// A note is active when `start_step <= step < start_step + duration_steps`.
    pub fn get_notes_at_step(&self, step: u8) -> Vec<(u8, u8, u8)> {
        self.notes
            .iter()
            .filter(|n| n.start_step <= step && step < n.start_step + n.duration_steps)
            .map(|n| (n.note, n.velocity, n.duration_steps))
            .collect()
    }

    /// Remove every note from the piano roll.
    pub fn clear(&mut self) {
        self.notes.clear();
    }

    /// Return the total number of stored notes.
    pub fn len(&self) -> usize {
        self.notes.len()
    }

    /// Return `true` when there are no notes.
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_and_query_notes() {
        let mut roll = PianoRoll::new();

        // C4 (note 60) at step 0, duration 4, velocity 100
        roll.add_note(60, 0, 4, 100);
        // E4 (note 64) at step 4, duration 2, velocity 80
        roll.add_note(64, 4, 2, 80);

        // Step 0: only C4
        let at0 = roll.get_notes_at_step(0);
        assert_eq!(at0.len(), 1);
        assert_eq!(at0[0], (60, 100, 4));

        // Step 2: only C4 still active
        let at2 = roll.get_notes_at_step(2);
        assert_eq!(at2.len(), 1);
        assert_eq!(at2[0], (60, 100, 4));

        // Step 3: C4 still active, E4 not yet
        let at3 = roll.get_notes_at_step(3);
        assert_eq!(at3.len(), 1);
        assert_eq!(at3[0], (60, 100, 4));

        // Step 4: C4 ended (0+4=4, exclusive), E4 starts
        let at4 = roll.get_notes_at_step(4);
        assert_eq!(at4.len(), 1);
        assert_eq!(at4[0], (64, 80, 2));

        // Step 5: E4 active, C4 ended
        let at5 = roll.get_notes_at_step(5);
        assert_eq!(at5.len(), 1);
        assert_eq!(at5[0], (64, 80, 2));

        // Step 7: nothing active
        let at7 = roll.get_notes_at_step(7);
        assert!(at7.is_empty());
    }

    #[test]
    fn remove_note() {
        let mut roll = PianoRoll::new();

        roll.add_note(60, 0, 4, 100);
        roll.add_note(72, 0, 2, 64);
        assert_eq!(roll.len(), 2);

        // Remove the C4
        let removed = roll.remove_note(60, 0);
        assert!(removed);
        assert_eq!(roll.len(), 1);

        // Only the C5 remains
        let at0 = roll.get_notes_at_step(0);
        assert_eq!(at0.len(), 1);
        assert_eq!(at0[0], (72, 64, 2));

        // Removing a non-existent note returns false
        assert!(!roll.remove_note(99, 0));
        assert_eq!(roll.len(), 1);
    }

    #[test]
    fn clear_and_boundary_clamp() {
        let mut roll = PianoRoll::new();

        // Out-of-range values should be clamped.
        // note 200→127, start_step 20→15, duration_steps 30→15.
        // The note is active at steps 15..30, so step 0 is empty.
        roll.add_note(200, 20, 30, 127);
        assert_eq!(roll.len(), 1);

        let at0 = roll.get_notes_at_step(0);
        assert!(at0.is_empty());

        // Step 15: note is active here (15 <= 15 < 30)
        let at15 = roll.get_notes_at_step(15);
        assert_eq!(at15.len(), 1);
        assert_eq!(at15[0], (127, 127, 15));

        roll.clear();
        assert!(roll.is_empty());
        assert_eq!(roll.get_notes_at_step(0).len(), 0);
    }
}
