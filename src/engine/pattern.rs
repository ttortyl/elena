// Pattern manager — stores multiple named step patterns
// and switches between them. Each pattern is 8 channels × 16 steps.
// This sits above StepSequencer: patterns are composed here, then
// a selected pattern drives the sequencer channels.

use std::collections::HashMap;

/// A pattern: 8 channels of 16 on/off steps each.
#[derive(Debug, Clone)]
pub struct Pattern {
    pub steps: [[bool; 16]; 8],
}

impl Default for Pattern {
    fn default() -> Self {
        Pattern {
            steps: [[false; 16]; 8],
        }
    }
}

impl Pattern {
    pub fn new(steps: [[bool; 16]; 8]) -> Self {
        Pattern { steps }
    }

    pub fn empty() -> Self {
        Self::default()
    }
}

/// Manages a collection of named patterns and tracks the active one.
pub struct PatternManager {
    patterns: HashMap<String, Pattern>,
    current: Option<String>,
}

impl PatternManager {
    /// Create an empty manager with no patterns loaded.
    pub fn new() -> Self {
        PatternManager {
            patterns: HashMap::new(),
            current: None,
        }
    }

    /// Add or replace a named pattern. If this is the first pattern
    /// stored, it automatically becomes the current pattern.
    /// Returns a reference to the stored pattern.
    pub fn add_pattern(&mut self, name: &str, steps: [[bool; 16]; 8]) -> &Pattern {
        let pattern = Pattern::new(steps);
        self.patterns.insert(name.to_string(), pattern);
        if self.current.is_none() {
            self.current = Some(name.to_string());
        }
        self.patterns.get(name).expect("just inserted")
    }

    /// Switch to a named pattern. Returns a reference to it.
    ///
    /// # Panics
    /// Panics if `name` has not been added via [`add_pattern`].
    pub fn switch_to(&mut self, name: &str) -> &Pattern {
        assert!(
            self.patterns.contains_key(name),
            "pattern '{}' not found",
            name
        );
        self.current = Some(name.to_string());
        self.patterns.get(name).expect("just checked")
    }

    /// Return the current pattern.
    ///
    /// # Panics
    /// Panics if no pattern has been loaded yet.
    pub fn current_pattern(&self) -> &Pattern {
        let name = self
            .current
            .as_ref()
            .expect("no pattern loaded — call add_pattern first");
        self.patterns.get(name).expect("current name exists")
    }

    /// Return the name of the current pattern, if any.
    pub fn current_pattern_name(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Return all patterns.
    pub fn patterns(&self) -> &HashMap<String, Pattern> {
        &self.patterns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_kick() -> [[bool; 16]; 8] {
        let mut steps = [[false; 16]; 8];
        // Four-on-the-floor kick on channel 0
        steps[0] = [
            true, false, false, false, true, false, false, false,
            true, false, false, false, true, false, false, false,
        ];
        steps
    }

    fn make_hat() -> [[bool; 16]; 8] {
        let mut steps = [[false; 16]; 8];
        // Offbeat hi-hat on channel 1
        steps[1] = [
            false, false, true, false, false, false, true, false,
            false, false, true, false, false, false, true, false,
        ];
        steps
    }

    #[test]
    fn new_manager_is_empty() {
        let mgr = PatternManager::new();
        // No current pattern set yet
        assert!(mgr.current.is_none());
        assert!(mgr.patterns.is_empty());
    }

    #[test]
    fn add_and_retrieve_pattern() {
        let mut mgr = PatternManager::new();
        let kick = make_kick();
        mgr.add_pattern("kick", kick);

        let pat = mgr.current_pattern();
        // First added pattern becomes current automatically
        assert!(pat.steps[0][0]);
        assert!(!pat.steps[1][0]);
        assert!(pat.steps[0][4]);
    }

    #[test]
    fn switch_between_patterns() {
        let mut mgr = PatternManager::new();
        mgr.add_pattern("kick", make_kick());
        mgr.add_pattern("hat", make_hat());

        // Default is first added
        assert!(mgr.current_pattern().steps[0][0]); // kick

        // Switch to hat
        mgr.switch_to("hat");
        let pat = mgr.current_pattern();
        assert!(!pat.steps[0][0]); // no kick
        assert!(pat.steps[1][2]); // hat on step 2

        // Switch back to kick
        mgr.switch_to("kick");
        assert!(mgr.current_pattern().steps[0][0]); // kick again
    }

    #[test]
    #[should_panic(expected = "not found")]
    fn switch_to_unknown_panics() {
        let mut mgr = PatternManager::new();
        mgr.add_pattern("kick", make_kick());
        mgr.switch_to("nonexistent");
    }
}
