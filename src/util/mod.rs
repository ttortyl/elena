// Utilities: audio helpers, DSP, conversions.

/// Convert a MIDI note number to frequency (A4 = 440 Hz).
pub fn midi_to_freq(note: u8) -> f32 {
    440.0 * 2.0f32.powf((note as f32 - 69.0) / 12.0)
}

/// Convert frequency to MIDI note (nearest).
pub fn freq_to_midi(freq: f32) -> u8 {
    (69.0 + 12.0 * (freq / 440.0).log2()).round().clamp(0.0, 127.0) as u8
}

/// Linear interpolation between two samples.
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Convert decibels to linear gain.
pub fn db_to_gain(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

/// Convert linear gain to decibels.
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.max(0.000001).log10()
}

/// Stereo pan law: -1.0 = full left, 0.0 = center, 1.0 = full right.
/// Uses -3dB center pan law.
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let pan = pan.clamp(-1.0, 1.0);
    let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    (angle.cos() * std::f32::consts::SQRT_2 / 2.0,
     angle.sin() * std::f32::consts::SQRT_2 / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_midi_to_freq() {
        assert!((midi_to_freq(69) - 440.0).abs() < 0.01);
        assert!((midi_to_freq(81) - 880.0).abs() < 1.0);
    }

    #[test]
    fn test_db_gain_roundtrip() {
        let db = -6.0;
        let gain = db_to_gain(db);
        assert!((gain_to_db(gain) - db).abs() < 0.01);
    }

    #[test]
    fn test_pan_center() {
        let (l, r) = pan_gains(0.0);
        assert!((l - r).abs() < 0.01);
    }
}
