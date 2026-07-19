// Undo/redo: command pattern with history stack.
// Stores reversible mutations to engine state.

/// A reversible command targeting mixer or sequencer state.
#[derive(Debug, Clone)]
pub enum Command {
    SetGain { track: usize, old: f32, new: f32 },
    SetPan { track: usize, old: f32, new: f32 },
    SetMuted { track: usize, old: bool, new: bool },
    ToggleStep { channel: usize, step: usize },
    SetAutomationPoint { param: crate::engine::automation::ParameterId, time: f64, old_val: Option<f32>, new_val: f32 },
    RemoveAutomationPoint { param: crate::engine::automation::ParameterId, time: f64, old_val: f32 },
}

/// Undo/redo history with bounded depth.
pub struct History {
    undo_stack: Vec<Command>,
    redo_stack: Vec<Command>,
    max_depth: usize,
}

impl History {
    pub fn new(max_depth: usize) -> Self {
        Self { undo_stack: Vec::with_capacity(max_depth), redo_stack: Vec::new(), max_depth }
    }

    /// Push a command onto the undo stack, clearing redo.
    pub fn push(&mut self, cmd: Command) {
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(cmd);
        self.redo_stack.clear();
    }

    /// Pop the most recent undo command.
    pub fn undo(&mut self) -> Option<Command> {
        let cmd = self.undo_stack.pop()?;
        self.redo_stack.push(cmd.clone());
        Some(cmd)
    }

    /// Pop the most recent redo command.
    pub fn redo(&mut self) -> Option<Command> {
        let cmd = self.redo_stack.pop()?;
        self.undo_stack.push(cmd.clone());
        Some(cmd)
    }

    pub fn can_undo(&self) -> bool { !self.undo_stack.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo_stack.is_empty() }
    pub fn clear(&mut self) { self.undo_stack.clear(); self.redo_stack.clear(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::automation::ParameterId;

    #[test]
    fn test_undo_redo_cycle() {
        let mut h = History::new(100);
        h.push(Command::SetGain { track: 0, old: 0.5, new: 1.0 });
        h.push(Command::SetGain { track: 0, old: 1.0, new: 0.8 });
        assert!(h.can_undo());
        let cmd = h.undo().unwrap();
        assert!(matches!(cmd, Command::SetGain { new: 0.8, .. }));
        assert!(h.can_redo());
        let cmd = h.redo().unwrap();
        assert!(matches!(cmd, Command::SetGain { new: 0.8, .. }));
    }

    #[test]
    fn test_redo_cleared_on_push() {
        let mut h = History::new(100);
        h.push(Command::SetMuted { track: 0, old: false, new: true });
        h.undo();
        assert!(h.can_redo());
        h.push(Command::SetMuted { track: 1, old: false, new: true });
        assert!(!h.can_redo()); // redo cleared by new push
    }

    #[test]
    fn test_max_depth() {
        let mut h = History::new(3);
        for i in 0..5 {
            h.push(Command::SetGain { track: i, old: 0.0, new: 1.0 });
        }
        assert_eq!(h.undo_stack.len(), 3); // capped at 3
    }
}
