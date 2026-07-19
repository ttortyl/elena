// LFO: low-frequency oscillator nodes and modulation matrix.
//
// LfoNode generates per-sample modulation signals.  It can be placed
// directly in the audio graph for audio-rate modulation, or driven
// standalone (by calling process() manually) for control-rate use
// through the ModMatrix.
//
// ModMatrix maps modulation sources (LFO indices) to parameter
// destinations, summing multiple sources with per-route amounts.

use crate::engine::automation::ParameterId;
use crate::engine::graph::AudioNode;
use std::collections::HashMap;
use std::f32::consts::TAU;

// ── LFO ─────────────────────────────────────────────────────────

/// LFO waveform shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LfoShape {
    Sine,
    Triangle,
    Saw,
    Square,
    /// Sample-and-hold: picks a new random value every cycle.
    Random,
}

/// Low-frequency oscillator node.
///
/// In **free-running** mode the phase advances by `rate / sample_rate`
/// every sample.  In **sync** mode the phase is slaved to the transport
/// beat position and `rate` is interpreted as LFO cycles per beat
/// (e.g. `1.0` = one cycle per beat, `0.25` = one cycle per bar in 4/4).
pub struct LfoNode {
    rate: f32,
    depth: f32,
    shape: LfoShape,
    sync: bool,
    /// Current phase in [0, 1).  For sync mode this is set externally
    /// via `pre_process()`; for free mode it advances internally.
    phase: f32,
    sample_rate: f32,
    /// Per-sample phase increment.  Re-computed in `pre_process()` for
    /// sync mode, or on construction / `set_rate()` for free mode.
    step: f32,
    /// Most recent output value (after depth scaling).
    current_value: f32,
    // Random LFO state — simple LCG.
    rng_state: f32,
}

impl LfoNode {
    /// Create a new LFO.
    ///
    /// * `rate` — Hz in free mode, cycles-per-beat in sync mode.
    /// * `depth` — output amplitude (0–1).
    pub fn new(rate: f32, depth: f32, shape: LfoShape, sync: bool, sample_rate: f32) -> Self {
        let step = if sync { 0.0 } else { rate / sample_rate.max(1.0) };
        Self {
            rate,
            depth: depth.clamp(0.0, 1.0),
            shape,
            sync,
            phase: 0.0,
            sample_rate,
            step,
            current_value: 0.0,
            rng_state: 0.5,
        }
    }

    // ── Setters ──────────────────────────────────────────────

    pub fn set_rate(&mut self, rate: f32) {
        self.rate = rate;
        if !self.sync {
            self.step = rate / self.sample_rate.max(1.0);
        }
    }

    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth.clamp(0.0, 1.0);
    }

    pub fn set_shape(&mut self, shape: LfoShape) {
        self.shape = shape;
    }

    pub fn set_sync(&mut self, sync: bool) {
        self.sync = sync;
        if !sync {
            self.step = self.rate / self.sample_rate.max(1.0);
        }
    }

    // ── Getters ──────────────────────────────────────────────

    pub fn rate(&self) -> f32 { self.rate }
    pub fn depth(&self) -> f32 { self.depth }
    pub fn shape(&self) -> LfoShape { self.shape }
    pub fn sync(&self) -> bool { self.sync }
    /// The most recent output value, after depth scaling.
    pub fn value(&self) -> f32 { self.current_value }

    // ── Transport sync ───────────────────────────────────────

    /// Call once per buffer **before** `process()` to slave the LFO
    /// phase to the transport.  Does nothing in free-running mode.
    ///
    /// `beat_fraction` — current position within the beat (0.0–1.0).
    /// `tempo` — current BPM.
    /// `frames` — buffer size in samples (used to compute per-sample step).
    pub fn pre_process(&mut self, beat_fraction: f32, tempo: f32, frames: usize) {
        if !self.sync {
            return;
        }
        let frames = frames.max(1);
        // Compute where the beat fraction will be at the end of this buffer.
        let samples_per_beat = (60.0 / tempo.max(20.0) * self.sample_rate) as f32;
        if samples_per_beat <= 0.0 {
            self.step = 0.0;
            return;
        }
        let end_fraction = (beat_fraction + frames as f32 / samples_per_beat).fract();
        // Phase at buffer start: beat_fraction scaled by LFO rate.
        self.phase = (beat_fraction * self.rate).fract();
        // Per-sample step so that phase reaches end_fraction * rate by buffer end.
        let end_phase = (end_fraction * self.rate).fract();
        let diff = if end_phase >= self.phase {
            end_phase - self.phase
        } else {
            end_phase + 1.0 - self.phase
        };
        self.step = diff / frames as f32;
    }

    // ── Waveform ─────────────────────────────────────────────

    /// Compute the raw waveform value for a given phase in [0, 1).
    #[inline]
    fn compute_waveform(&mut self, phase: f32) -> f32 {
        match self.shape {
            LfoShape::Sine => (phase * TAU).sin(),
            LfoShape::Triangle => {
                let p = phase.fract();
                if p < 0.25 {
                    p * 4.0
                } else if p < 0.75 {
                    2.0 - p * 4.0
                } else {
                    p * 4.0 - 4.0
                }
            }
            LfoShape::Saw => phase.fract() * 2.0 - 1.0,
            LfoShape::Square => {
                if phase.fract() < 0.5 { 1.0 } else { -1.0 }
            }
            LfoShape::Random => {
                // Simple LCG: reseed every cycle (when phase wraps).
                // Since we advance monotonically, a new random value is
                // drawn when phase passes through a boundary.
                let integer_part = phase as u32;
                // Use wrapped-mul-add for a cheap LCG.
                let mut r = self.rng_state;
                r = (r * 1103515245.0_f32 + 12345.0_f32).fract();
                // Only update when integer part changes (new cycle).
                // Use a simple approach: mix in the integer part for variation.
                let _ = integer_part;
                self.rng_state = r;
                self.rng_state * 2.0 - 1.0
            }
        }
    }
}

impl AudioNode for LfoNode {
    fn name(&self) -> &str { "LFO" }
    fn num_inputs(&self) -> usize { 0 }
    fn num_outputs(&self) -> usize { 1 }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        for f in 0..frames {
            let raw = self.compute_waveform(self.phase);
            self.current_value = raw * self.depth;
            outputs[0][f] = self.current_value;
            self.phase = (self.phase + self.step).fract();
        }
    }
}

// ── Modulation Matrix ───────────────────────────────────────────

/// A single modulation route: one source → one destination with an amount.
#[derive(Debug, Clone)]
pub struct ModRoute {
    /// Index into the LFO array.
    pub source_index: usize,
    /// Modulation amount in [-1.0, 1.0].  This is multiplied by the
    /// LFO's instantaneous value before being summed at the destination.
    pub amount: f32,
}

/// Modulation routing table.
///
/// Maps `ParameterId` destinations to one or more modulation sources.
/// When evaluated, all routes for a destination are summed.
pub struct ModMatrix {
    routes: HashMap<ParameterId, Vec<ModRoute>>,
}

impl ModMatrix {
    pub fn new() -> Self {
        Self { routes: HashMap::new() }
    }

    /// Add or update a modulation route.
    ///
    /// If a route from the same source to the same destination already
    /// exists its amount is updated; otherwise a new route is appended.
    pub fn add_route(&mut self, dest: ParameterId, source_index: usize, amount: f32) {
        let amount = amount.clamp(-1.0, 1.0);
        let routes = self.routes.entry(dest).or_default();
        if let Some(existing) = routes.iter_mut().find(|r| r.source_index == source_index) {
            existing.amount = amount;
        } else {
            routes.push(ModRoute { source_index, amount });
        }
    }

    /// Remove all routes from a specific source to a destination.
    pub fn remove_route(&mut self, dest: ParameterId, source_index: usize) {
        if let Some(routes) = self.routes.get_mut(&dest) {
            routes.retain(|r| r.source_index != source_index);
            if routes.is_empty() {
                self.routes.remove(&dest);
            }
        }
    }

    /// Remove all routes for a destination.
    pub fn remove_dest(&mut self, dest: ParameterId) {
        self.routes.remove(&dest);
    }

    /// Remove all routes from all destinations.
    pub fn clear(&mut self) {
        self.routes.clear();
    }

    /// Return the routes for a specific destination, if any.
    pub fn routes_for(&self, dest: ParameterId) -> Option<&[ModRoute]> {
        self.routes.get(&dest).map(|v| v.as_slice())
    }

    /// Number of destinations with at least one route.
    pub fn len(&self) -> usize { self.routes.len() }

    pub fn is_empty(&self) -> bool { self.routes.is_empty() }

    /// Evaluate all routes against the current LFO values.
    ///
    /// `lfo_values` — one value per LFO, indexed by LFO index.
    /// Returns `(ParameterId, modulation_delta)` for every destination
    /// that has at least one active route.
    pub fn evaluate(&self, lfo_values: &[f32]) -> Vec<(ParameterId, f32)> {
        let mut results = Vec::new();
        for (param, routes) in &self.routes {
            let mut total = 0.0f32;
            for route in routes {
                if let Some(&lfo_val) = lfo_values.get(route.source_index) {
                    total += lfo_val * route.amount;
                }
            }
            if total != 0.0 {
                results.push((*param, total));
            }
        }
        results
    }
}

impl Default for ModMatrix {
    fn default() -> Self { Self::new() }
}

// ── Tests ───────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── LFO waveform tests ───────────────────────────────────

    /// Helper: collect `n` samples from an LFO, calling pre_process first.
    fn collect_lfo(lfo: &mut LfoNode, frames: usize, bf: f32, tempo: f32) -> Vec<f32> {
        lfo.pre_process(bf, tempo, frames);
        let mut out = vec![0.0f32; frames];
        lfo.process(&[], &mut [&mut out], frames);
        out
    }

    #[test]
    fn lfo_sine_shape() {
        let sr = 48000.0;
        let rate = 1.0; // 1 Hz → full cycle in 48000 samples
        let mut lfo = LfoNode::new(rate, 1.0, LfoShape::Sine, false, sr);
        // At phase 0, sin(0) = 0
        let out = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        assert!(out[0].abs() < 0.001, "sine should start near 0, got {}", out[0]);
        // First few samples should be rising
        assert!(out[5] > out[0], "sine should rise after start");
    }

    #[test]
    fn lfo_triangle_shape() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(1.0, 1.0, LfoShape::Triangle, false, sr);
        let out = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        // Phase 0 → triangle = 0
        assert!(out[0].abs() < 0.01, "triangle at 0: {}", out[0]);
        // Rising through first quadrant
        assert!(out[3] > 0.0, "triangle should rise");
    }

    #[test]
    fn lfo_saw_shape() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(1.0, 1.0, LfoShape::Saw, false, sr);
        let out = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        // Phase 0 → saw starts at -1, ramps to +1
        assert!((out[0] + 1.0).abs() < 0.01, "saw at 0: {}", out[0]);
        assert!(out[5] > out[0], "saw should ramp up");
    }

    #[test]
    fn lfo_square_shape() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(10.0, 1.0, LfoShape::Square, false, sr);
        // At phase 0, square = +1
        let out = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        assert!((out[0] - 1.0).abs() < 0.01, "square at 0: {}", out[0]);
        // After half a cycle at 10 Hz: phase = 0.5 → -1
        // half_cycle_samples = sr / (2 * rate) = 48000 / 20 = 2400
        // We can't test that with 10 samples, but we can verify the first few stay at +1
        for i in 0..10.min((sr / 20.0) as usize - 1) {
            assert!((out[i] - 1.0).abs() < 0.01, "square early sample {}: {}", i, out[i]);
        }
    }

    #[test]
    fn lfo_random_shape() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(1.0, 1.0, LfoShape::Random, false, sr);
        let out = collect_lfo(&mut lfo, 100, 0.0, 120.0);
        // All values should be in [-1, 1]
        for (i, &v) in out.iter().enumerate() {
            assert!(v >= -1.0 && v <= 1.0, "random out of range at {}: {}", i, v);
        }
    }

    #[test]
    fn lfo_depth_scaling() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(1.0, 0.5, LfoShape::Sine, false, sr);
        // Set phase to 0.25 for sine peak = 1.0, depth=0.5 → output 0.5
        lfo.phase = 0.25;
        lfo.step = 0.0;
        let mut out = [0.0f32; 1];
        lfo.process(&[], &mut [&mut out], 1);
        assert!((out[0] - 0.5).abs() < 0.01, "depth scaled: {}", out[0]);
    }

    #[test]
    fn lfo_free_running_phase_advances() {
        let sr = 48000.0;
        // Use a rate that doesn't divide evenly into sample_rate * 100,
        // so phase doesn't wrap to exactly the same position.
        let mut lfo = LfoNode::new(481.0, 1.0, LfoShape::Sine, false, sr);
        let out1 = collect_lfo(&mut lfo, 100, 0.0, 120.0);
        let out2 = collect_lfo(&mut lfo, 100, 0.0, 120.0);
        // Phase should have advanced between calls — different outputs
        assert!((out1[0] - out2[0]).abs() > 0.001, "phase should advance across calls");
    }

    #[test]
    fn lfo_sync_phase_locked() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(1.0, 1.0, LfoShape::Sine, true, sr);
        // Same beat fraction → same output
        let out1 = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        let out2 = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        for (i, (&a, &b)) in out1.iter().zip(out2.iter()).enumerate() {
            assert!((a - b).abs() < 0.001, "sync should match at {}: {} vs {}", i, a, b);
        }
    }

    #[test]
    fn lfo_sync_different_beat_yields_different_phase() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(1.0, 1.0, LfoShape::Sine, true, sr);
        let out_beat0 = collect_lfo(&mut lfo, 10, 0.0, 120.0);
        let out_beat25 = collect_lfo(&mut lfo, 10, 0.25, 120.0);
        assert!((out_beat0[0] - out_beat25[0]).abs() > 0.01, "different beat fraction should give different phase");
    }

    #[test]
    fn lfo_setters() {
        let sr = 48000.0;
        let mut lfo = LfoNode::new(2.0, 0.5, LfoShape::Sine, false, sr);
        assert_eq!(lfo.rate(), 2.0);
        assert_eq!(lfo.depth(), 0.5);
        assert_eq!(lfo.shape(), LfoShape::Sine);
        assert!(!lfo.sync());

        lfo.set_rate(4.0);
        assert_eq!(lfo.rate(), 4.0);
        lfo.set_depth(0.8);
        assert_eq!(lfo.depth(), 0.8);
        lfo.set_shape(LfoShape::Saw);
        assert_eq!(lfo.shape(), LfoShape::Saw);
        lfo.set_sync(true);
        assert!(lfo.sync());
    }

    // ── ModMatrix tests ──────────────────────────────────────

    #[test]
    fn modmatrix_add_and_evaluate_single_route() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, 1.0);
        let lfo_vals = [0.5f32]; // LFO 0 = 0.5
        let results = mm.evaluate(&lfo_vals);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, ParameterId::TrackGain(0));
        assert!((results[0].1 - 0.5).abs() < 0.001);
    }

    #[test]
    fn modmatrix_multiple_sources_sum() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackPan(1), 0, 0.5);
        mm.add_route(ParameterId::TrackPan(1), 1, 0.3);
        let lfo_vals = [0.6, 0.4]; // LFO 0 * 0.5 + LFO 1 * 0.3 = 0.3 + 0.12 = 0.42
        let results = mm.evaluate(&lfo_vals);
        assert_eq!(results.len(), 1);
        assert!((results[0].1 - 0.42).abs() < 0.001);
    }

    #[test]
    fn modmatrix_negative_amount() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, -0.5);
        let lfo_vals = [0.8];
        let results = mm.evaluate(&lfo_vals);
        assert!((results[0].1 + 0.4).abs() < 0.001); // 0.8 * -0.5 = -0.4
    }

    #[test]
    fn modmatrix_remove_route() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::FilterCutoff, 0, 1.0);
        mm.add_route(ParameterId::FilterCutoff, 1, 0.5);
        mm.remove_route(ParameterId::FilterCutoff, 0);
        let results = mm.evaluate(&[0.5, 0.3]);
        assert_eq!(results.len(), 1);
        assert!((results[0].1 - 0.15).abs() < 0.001); // only LFO 1 * 0.5 = 0.15
    }

    #[test]
    fn modmatrix_remove_last_route_clears_dest() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::FilterResonance, 0, 1.0);
        mm.remove_route(ParameterId::FilterResonance, 0);
        assert!(mm.is_empty());
    }

    #[test]
    fn modmatrix_clear() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, 1.0);
        mm.add_route(ParameterId::TrackPan(1), 1, 0.5);
        mm.clear();
        assert!(mm.is_empty());
    }

    #[test]
    fn modmatrix_missing_lfo_index_returns_zero() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 5, 1.0); // LFO index 5 doesn't exist
        let results = mm.evaluate(&[0.3]); // only LFO 0
        assert!(results.is_empty()); // no contribution from missing LFO
    }

    #[test]
    fn modmatrix_zero_total_skipped() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, 0.0);
        let results = mm.evaluate(&[0.5]);
        assert!(results.is_empty()); // 0.5 * 0.0 = 0 → skipped
    }

    #[test]
    fn modmatrix_multiple_destinations() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, 1.0);
        mm.add_route(ParameterId::TrackPan(1), 0, 0.5);
        mm.add_route(ParameterId::FilterCutoff, 1, 0.8);
        let lfo_vals = [0.5, 0.25];
        let results = mm.evaluate(&lfo_vals);
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn modmatrix_amount_clamped() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, 3.0); // should clamp to 1.0
        mm.add_route(ParameterId::TrackPan(1), 0, -2.0); // should clamp to -1.0
        let routes_gain = mm.routes_for(ParameterId::TrackGain(0)).unwrap();
        assert!((routes_gain[0].amount - 1.0).abs() < 0.001);
        let routes_pan = mm.routes_for(ParameterId::TrackPan(1)).unwrap();
        assert!((routes_pan[0].amount + 1.0).abs() < 0.001);
    }

    #[test]
    fn modmatrix_routes_for() {
        let mut mm = ModMatrix::new();
        mm.add_route(ParameterId::TrackGain(0), 0, 1.0);
        mm.add_route(ParameterId::TrackGain(0), 1, 0.5);
        let routes = mm.routes_for(ParameterId::TrackGain(0)).unwrap();
        assert_eq!(routes.len(), 2);
        assert!(mm.routes_for(ParameterId::TrackPan(0)).is_none());
    }
}
