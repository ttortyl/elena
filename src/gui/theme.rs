// Ascension OS color palette for the DAW GUI.
//
// Colors are stored as [r, g, b, a] u8 arrays so the struct compiles
// without egui. The `apply_ascension_visuals` function in app.rs
// converts them to egui::Color32 and sets the full Visuals.

/// Complete Ascension theme holding every semantic color.
#[derive(Debug, Clone)]
pub struct AscensionTheme {
    pub bg:              [u8; 4], // #030307
    pub surface:         [u8; 4], // #0c0c14
    pub raised:          [u8; 4], // #12121c
    pub elevated:        [u8; 4], // #1a1a28
    pub accent_pink:     [u8; 4], // #FFC0CB
    pub accent_magenta:  [u8; 4], // #D500F9
    pub accent_lavender: [u8; 4], // #B39DDB
    pub accent_lilac:    [u8; 4], // #CE93D8
    pub selection:       [u8; 4], // #2A1F2D
    pub text:            [u8; 4], // #d1d8e4
    pub text_bright:     [u8; 4], // #ffffff
}

impl Default for AscensionTheme {
    fn default() -> Self {
        Self {
            bg:              [0x03, 0x03, 0x07, 0xFF],
            surface:         [0x0C, 0x0C, 0x14, 0xFF],
            raised:          [0x12, 0x12, 0x1C, 0xFF],
            elevated:        [0x1A, 0x1A, 0x28, 0xFF],
            accent_pink:     [0xFF, 0xC0, 0xCB, 0xFF],
            accent_magenta:  [0xD5, 0x00, 0xF9, 0xFF],
            accent_lavender: [0xB3, 0x9D, 0xDB, 0xFF],
            accent_lilac:    [0xCE, 0x93, 0xD8, 0xFF],
            selection:       [0x2A, 0x1F, 0x2D, 0xFF],
            text:            [0xD1, 0xD8, 0xE4, 0xFF],
            text_bright:     [0xFF, 0xFF, 0xFF, 0xFF],
        }
    }
}


/// Apply the Ascension dark theme to an egui context.
pub fn apply_ascension_visuals(ctx: egui::Context) {
    use egui::{Color32, Visuals};
    let mut v = Visuals::dark();
    v.override_text_color = Some(Color32::WHITE);
    v.panel_fill = Color32::from_rgb(12, 12, 20);
    v.window_fill = Color32::from_rgb(3, 3, 7);
    v.extreme_bg_color = Color32::from_rgb(3, 3, 7);
    v.widgets.noninteractive.bg_fill = Color32::from_rgb(18, 18, 28);
    v.widgets.inactive.bg_fill = Color32::from_rgb(18, 18, 28);
    v.widgets.hovered.bg_fill = Color32::from_rgb(26, 26, 40);
    v.widgets.active.bg_fill = Color32::from_rgb(213, 0, 249);
    ctx.set_visuals(v);
    ctx.set_pixels_per_point(1.0);
}
