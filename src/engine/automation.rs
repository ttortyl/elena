// Automation: parameter envelopes for mixer and effect parameters.
// Each lane targets one parameter and stores time/value points.
// Linear interpolation between points, constant hold before first / after last.

/// Identifies a specific automatable parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParameterId {
    /// Mixer track gain.
    TrackGain(usize),
    /// Mixer track pan.
    TrackPan(usize),
    /// Mixer track mute (0.0 = unmuted, 1.0 = muted).
    TrackMute(usize),
    /// Send level from track to dest.
    SendLevel(usize, usize),
    /// Effect parameter on a specific node.
    EffectParam { node: usize, param: usize },
    /// Filter cutoff.
    FilterCutoff,
    /// Filter resonance.
    FilterResonance,
    /// Compressor threshold.
    CompThreshold,
}

/// A single automation point: (time in seconds, value 0.0–1.0).
#[derive(Debug, Clone, Copy)]
pub struct AutomationPoint {
    pub time_secs: f64,
    pub value: f32,
}

/// An automation lane: sorted points for one parameter.
#[derive(Debug, Clone)]
pub struct AutomationLane {
    pub param: ParameterId,
    points: Vec<AutomationPoint>,
}

impl AutomationLane {
    pub fn new(param: ParameterId) -> Self {
        Self { param, points: Vec::new() }
    }

    /// Add or update a point at the given time.
    pub fn set_point(&mut self, time_secs: f64, value: f32) {
        let value = value.clamp(0.0, 1.0);
        match self.points.binary_search_by(|p| p.time_secs.partial_cmp(&time_secs).unwrap()) {
            Ok(idx) => self.points[idx].value = value,
            Err(idx) => self.points.insert(idx, AutomationPoint { time_secs, value }),
        }
    }

    /// Remove a point near the given time (±1ms tolerance).
    pub fn remove_point(&mut self, time_secs: f64) {
        self.points.retain(|p| (p.time_secs - time_secs).abs() > 0.001);
    }

    /// Evaluate the lane at a given time. Returns the interpolated value 0.0–1.0.
    pub fn value_at(&self, time_secs: f64) -> f32 {
        if self.points.is_empty() {
            return 0.5; // default center when no automation
        }
        // Before first point: hold first value
        if time_secs <= self.points[0].time_secs {
            return self.points[0].value;
        }
        // After last point: hold last value
        let last = self.points.last().unwrap();
        if time_secs >= last.time_secs {
            return last.value;
        }
        // Interpolate between two points
        for i in 0..self.points.len() - 1 {
            let a = &self.points[i];
            let b = &self.points[i + 1];
            if time_secs >= a.time_secs && time_secs <= b.time_secs {
                let t = ((time_secs - a.time_secs) / (b.time_secs - a.time_secs)) as f32;
                return a.value + (b.value - a.value) * t;
            }
        }
        0.5
    }

    pub fn points(&self) -> &[AutomationPoint] { &self.points }
    pub fn clear(&mut self) { self.points.clear(); }
    pub fn is_empty(&self) -> bool { self.points.is_empty() }
}

/// Collection of automation lanes, keyed by ParameterId.
#[derive(Debug, Clone, Default)]
pub struct AutomationStore {
    lanes: Vec<AutomationLane>,
}

impl AutomationStore {
    pub fn new() -> Self { Self { lanes: Vec::new() } }

    /// Get or create a lane for a parameter.
    pub fn lane_mut(&mut self, param: ParameterId) -> &mut AutomationLane {
        if let Some(idx) = self.lanes.iter().position(|l| l.param == param) {
            &mut self.lanes[idx]
        } else {
            self.lanes.push(AutomationLane::new(param));
            self.lanes.last_mut().unwrap()
        }
    }

    /// Get a lane if it exists.
    pub fn lane(&self, param: ParameterId) -> Option<&AutomationLane> {
        self.lanes.iter().find(|l| l.param == param)
    }

    /// Evaluate all lanes at a given time, applying values to the mixer.
    /// Returns overridden values for parameters that have automation data.
    pub fn evaluate(&self, time_secs: f64) -> Vec<(ParameterId, f32)> {
        self.lanes.iter()
            .filter(|l| !l.is_empty())
            .map(|l| (l.param, l.value_at(time_secs)))
            .collect()
    }

    pub fn clear(&mut self) { self.lanes.clear(); }
    pub fn lane_count(&self) -> usize { self.lanes.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interpolation() {
        let mut lane = AutomationLane::new(ParameterId::TrackGain(0));
        lane.set_point(0.0, 0.0);
        lane.set_point(1.0, 1.0);
        assert!((lane.value_at(0.5) - 0.5).abs() < 0.01);
        assert_eq!(lane.value_at(-0.1), 0.0);  // before first
        assert_eq!(lane.value_at(2.0), 1.0);   // after last
    }

    #[test]
    fn test_set_update_point() {
        let mut lane = AutomationLane::new(ParameterId::TrackGain(0));
        lane.set_point(0.5, 0.3);
        assert!((lane.value_at(0.5) - 0.3).abs() < 0.01);
        lane.set_point(0.5, 0.8); // update
        assert!((lane.value_at(0.5) - 0.8).abs() < 0.01);
    }

    #[test]
    fn test_remove_point() {
        let mut lane = AutomationLane::new(ParameterId::TrackGain(0));
        lane.set_point(0.5, 0.3);
        lane.remove_point(0.5);
        assert!(lane.is_empty());
    }

    #[test]
    fn test_store_multiple_lanes() {
        let mut store = AutomationStore::new();
        store.lane_mut(ParameterId::TrackGain(0)).set_point(0.0, 0.5);
        store.lane_mut(ParameterId::TrackPan(0)).set_point(0.0, 0.0);
        assert_eq!(store.lane_count(), 2);
    }
}
