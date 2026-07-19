// MIDI quantization — snap timing to grid, smooth velocities,
// and apply groove templates for swing and human feel.

/// Snap a note time (in beats) to the nearest grid division.
///
/// `grid_division` is the spacing between grid lines in beats
/// (e.g., 0.25 for 16th notes, 0.5 for 8th notes).
///
/// Returns `note_time` unchanged when `grid_division` is zero or negative.
///
/// # Examples
/// ```
/// use ascension_daw::engine::quantize::quantize_note;
/// assert!((quantize_note(0.33, 0.25) - 0.25).abs() < 1e-10);
/// assert!((quantize_note(0.38, 0.25) - 0.5).abs() < 1e-10);
/// ```
pub fn quantize_note(note_time: f64, grid_division: f64) -> f64 {
    if grid_division <= 0.0 {
        return note_time;
    }
    let bucket = (note_time / grid_division).round();
    bucket * grid_division
}

/// Lerp a velocity value toward the grid-expected velocity (100) by `strength`.
///
/// `strength = 0.0` leaves velocity unchanged; `strength = 1.0` snaps
/// to 100. Result is clamped to the valid MIDI range 0–127.
///
/// # Examples
/// ```
/// use ascension_daw::engine::quantize::quantize_velocity;
/// assert_eq!(quantize_velocity(50, 0.5), 75);
/// assert_eq!(quantize_velocity(0, 1.0), 100);
/// assert_eq!(quantize_velocity(80, 0.0), 80);
/// ```
pub fn quantize_velocity(vel: u8, strength: f32) -> u8 {
    const GRID_VELOCITY: f32 = 100.0;
    let v = vel as f32 + strength * (GRID_VELOCITY - vel as f32);
    (v.round() as i32).clamp(0, 127) as u8
}

/// A groove template: per-step timing offsets in beats.
///
/// Applied after quantization to add swing or human feel.
/// Offsets are typically small (e.g., ±0.02 beats for swing,
/// ±0.005 for humanize). Step indexing wraps via modulo so the
/// template cycles naturally through a pattern.
#[derive(Debug, Clone)]
pub struct GrooveTemplate {
    offsets: Vec<f64>,
}

impl GrooveTemplate {
    /// Create a groove template from a vector of per-step offsets.
    ///
    /// The template cycles through offsets in order, wrapping around
    /// when the step index exceeds the template length.
    pub fn new(offsets: Vec<f64>) -> Self {
        Self { offsets }
    }

    /// Create a classic swing template for 16th-note patterns.
    ///
    /// Even-numbered 16th notes (0, 2, 4, …) are delayed by `amount`,
    /// odd steps are pulled early by `amount`, creating the "dotted"
    /// swing feel. `amount` is typically in the range 0.02–0.05 beats.
    pub fn swing_16th(amount: f64) -> Self {
        let offsets: Vec<f64> = (0..16)
            .map(|i| if i % 2 == 0 { amount } else { -amount })
            .collect();
        Self { offsets }
    }

    /// Create a "humanize" template with tiny deterministic offsets.
    ///
    /// Each of the 16 steps gets a pseudo-random offset in
    /// `[-amount, +amount]`. The same `seed` always produces the
    /// same offsets. `amount` is typically 0.003–0.01 beats.
    pub fn humanize_16th(amount: f64, seed: u64) -> Self {
        let mut state = seed;
        let offsets: Vec<f64> = (0..16)
            .map(|_| {
                state = state.wrapping_add(0x9E3779B97F4A7C15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
                z ^= z >> 31;
                let r = (z as f64) / (u64::MAX as f64);
                (r * 2.0 - 1.0) * amount
            })
            .collect();
        Self { offsets }
    }

    /// Return the timing offset for a given step index.
    ///
    /// Wraps via modulo so the template cycles naturally.
    /// Returns 0.0 if the template is empty.
    pub fn offset(&self, step: usize) -> f64 {
        if self.offsets.is_empty() {
            return 0.0;
        }
        self.offsets[step % self.offsets.len()]
    }

    /// Apply this groove template to an already-quantized time.
    ///
    /// Returns `quantized_time + self.offset(step)`.
    pub fn apply(&self, quantized_time: f64, step: usize) -> f64 {
        quantized_time + self.offset(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantize_exact_on_grid() {
        assert!((quantize_note(0.5, 0.25) - 0.5).abs() < 1e-10);
        assert!((quantize_note(1.0, 0.25) - 1.0).abs() < 1e-10);
    }

    #[test]
    fn quantize_snap_forward() {
        assert!((quantize_note(0.38, 0.25) - 0.5).abs() < 1e-10);
    }

    #[test]
    fn quantize_snap_backward() {
        assert!((quantize_note(0.12, 0.25) - 0.0).abs() < 1e-10);
    }

    #[test]
    fn quantize_midpoint_rounds_up() {
        // 0.375 is exactly halfway between 0.25 and 0.5 — rounds to 0.5
        assert!((quantize_note(0.375, 0.25) - 0.5).abs() < 1e-10);
    }

    #[test]
    fn quantize_zero_division_guard() {
        assert!((quantize_note(0.5, 0.0) - 0.5).abs() < 1e-10);
    }

    #[test]
    fn quantize_negative_time() {
        // -0.13 / 0.25 ≈ -0.52 → round to -1 → -0.25
        assert!((quantize_note(-0.13, 0.25) - (-0.25)).abs() < 1e-10);
    }

    #[test]
    fn quantize_eighth_note_grid() {
        assert!((quantize_note(0.6, 0.5) - 0.5).abs() < 1e-10);
        assert!((quantize_note(0.8, 0.5) - 1.0).abs() < 1e-10);
    }

    // ── velocity ──

    #[test]
    fn velocity_no_strength_unchanged() {
        assert_eq!(quantize_velocity(50, 0.0), 50);
    }

    #[test]
    fn velocity_full_strength_snaps() {
        assert_eq!(quantize_velocity(50, 1.0), 100);
    }

    #[test]
    fn velocity_half_strength_lerps() {
        assert_eq!(quantize_velocity(50, 0.5), 75);
    }

    #[test]
    fn velocity_above_target_pulls_down() {
        assert_eq!(quantize_velocity(120, 0.5), 110);
    }

    #[test]
    fn velocity_at_zero() {
        assert_eq!(quantize_velocity(0, 0.3), 30);
    }

    #[test]
    fn velocity_clamped_to_127() {
        // 127 with full strength to 100 → 100 (clamp not needed, but safe)
        assert_eq!(quantize_velocity(127, 1.0), 100);
    }

    // ── groove template ──

    #[test]
    fn groove_swing_offsets_alternate() {
        let swing = GrooveTemplate::swing_16th(0.03);
        assert!((swing.offset(0) - 0.03).abs() < 1e-10);
        assert!((swing.offset(1) + 0.03).abs() < 1e-10);
        assert!((swing.offset(2) - 0.03).abs() < 1e-10);
        assert!((swing.offset(3) + 0.03).abs() < 1e-10);
    }

    #[test]
    fn groove_apply_adds_offset() {
        let swing = GrooveTemplate::swing_16th(0.03);
        let result = swing.apply(0.5, 0);
        assert!((result - 0.53).abs() < 1e-10);
    }

    #[test]
    fn groove_wraps_modulo() {
        let tmpl = GrooveTemplate::new(vec![0.01, 0.02, 0.03]);
        assert!((tmpl.offset(0) - 0.01).abs() < 1e-10);
        assert!((tmpl.offset(3) - 0.01).abs() < 1e-10); // 3 % 3 = 0
        assert!((tmpl.offset(5) - 0.03).abs() < 1e-10); // 5 % 3 = 2
    }

    #[test]
    fn groove_empty_returns_zero() {
        let tmpl = GrooveTemplate::new(vec![]);
        assert!((tmpl.offset(0) - 0.0).abs() < 1e-10);
        assert!((tmpl.apply(0.5, 0) - 0.5).abs() < 1e-10);
    }

    #[test]
    fn humanize_is_deterministic() {
        let a = GrooveTemplate::humanize_16th(0.01, 42);
        let b = GrooveTemplate::humanize_16th(0.01, 42);
        for i in 0..16 {
            assert!(
                (a.offset(i) - b.offset(i)).abs() < 1e-10,
                "step {i} differs between same-seed templates"
            );
        }
    }

    #[test]
    fn humanize_stays_in_range() {
        let tmpl = GrooveTemplate::humanize_16th(0.01, 123);
        for i in 0..16 {
            assert!(
                tmpl.offset(i).abs() <= 0.01 + 1e-10,
                "step {i} offset {} exceeds ±0.01",
                tmpl.offset(i)
            );
        }
    }

    #[test]
    fn humanize_different_seeds_diverge() {
        let a = GrooveTemplate::humanize_16th(0.01, 1);
        let b = GrooveTemplate::humanize_16th(0.01, 2);
        // At least some offsets should differ
        let any_diff = (0..16).any(|i| (a.offset(i) - b.offset(i)).abs() > 1e-10);
        assert!(any_diff, "different seeds should produce different offsets");
    }

    #[test]
    fn quantize_then_groove_pipeline() {
        let swing = GrooveTemplate::swing_16th(0.02);
        // Note at 0.33 → quantize to 0.25 (step 1) → apply swing
        let q = quantize_note(0.33, 0.25);
        let step = (q / 0.25) as usize;
        let result = swing.apply(q, step);
        // step 1: swing offset is -0.02, so 0.25 - 0.02 = 0.23
        assert!((result - 0.23).abs() < 1e-10);
    }
}
