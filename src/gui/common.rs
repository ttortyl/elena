use eframe::egui;
use eframe::egui::*;

/// Track color palette — cycling 8 colors.
pub const TRACK_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xFF, 0xC0, 0xCB),
    Color32::from_rgb(0xD5, 0x00, 0xF9),
    Color32::from_rgb(0xB3, 0x9D, 0xDB),
    Color32::from_rgb(0xCE, 0x93, 0xD8),
    Color32::from_rgb(0x80, 0xCB, 0xC4),
    Color32::from_rgb(0xFF, 0xAB, 0x40),
    Color32::from_rgb(0x82, 0xAA, 0xFF),
    Color32::from_rgb(0xC3, 0xE8, 0x8D),
];

/// Peak → meter color mapping.
pub fn meter_color(peak: f32) -> Color32 {
    if peak > 1.0 { Color32::RED }
    else if peak > 0.7 { Color32::from_rgb(255, 200, 50) }
    else { Color32::from_rgb(100, 220, 100) }
}

/// MIDI note number → human-readable name (e.g. "C4").
pub fn midi_note_name(note: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let octave = (note as i32 / 12) - 1;
    format!("{}{}", NAMES[(note % 12) as usize], octave)
}
