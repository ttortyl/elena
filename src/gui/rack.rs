use eframe::egui;
use eframe::egui::*;
use parking_lot::Mutex;
use std::sync::Arc;
use crate::engine::{ChannelRack, PatternManager, Transport};
use super::common::{midi_note_name, TRACK_COLORS};

pub fn render_channel_rack(
    ui: &mut egui::Ui,
    transport: &Arc<Mutex<Transport>>,
    channel_rack: &Arc<Mutex<ChannelRack>>,
    pattern_manager: &Arc<Mutex<PatternManager>>,
) {
    let current_step = {
        let t = transport.lock();
        if t.playing() {
            let beat = t.beat_in_bar() as u32;
            let frac = t.beat_fraction();
            let s = (beat * 4) + (frac * 4.0) as u32;
            (s % 16) as usize
        } else {
            16
        }
    };

    let rack = channel_rack.lock();
    // Collect all data before rendering (release lock for UI thread)
    let strips_data: Vec<(String, u8, [bool; 16], bool)> = rack.strips.iter()
        .map(|s| (s.name.clone(), s.note, s.steps, s.muted))
        .collect();
    drop(rack);

    Panel::bottom("channel_rack")
        .resizable(true)
        .default_size(200.0)
        .min_size(120.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let pm = pattern_manager.lock();
                let pattern_names: Vec<String> = pm.patterns().keys().cloned().collect();
                let current = pm.current_pattern_name().unwrap_or("").to_string();
                drop(pm);

                ComboBox::from_id_salt("pattern_select")
                    .width(100.0)
                    .selected_text(current.clone())
                    .show_ui(ui, |ui| {
                        for name in &pattern_names {
                            if ui.selectable_label(name == &current, name.clone()).clicked() {
                                let pm = pattern_manager.lock();
                                if let Some(pat) = pm.patterns().get(name) {
                                    let mut rack = channel_rack.lock();
                                    for ci in 0..8.min(rack.strip_count()) {
                                        rack.strips[ci].steps = pat.steps[ci];
                                    }
                                }
                                drop(pm);
                                pattern_manager.lock().switch_to(name);
                            }
                        }
                    });

                ui.separator();
                ui.heading("Channel Rack");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new("+").min_size(vec2(24.0, 20.0))).clicked() {}
                });
            });

            ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                for (ci, (name, note, steps, muted)) in strips_data.iter().enumerate() {
                    let bg = if ci % 2 == 0 { Color32::from_gray(15) } else { Color32::from_gray(11) };
                    let muted = *muted;
                    let steps = *steps;
                    let note = *note;
                    let name = name.clone();

                    Frame::new().fill(bg).inner_margin(Margin::symmetric(2, 1)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let mute_fill = if muted { Color32::from_rgb(180, 40, 40) } else { Color32::from_gray(40) };
                            if ui.add_sized([20.0, 22.0], Button::new(RichText::new("M").size(9.0)).fill(mute_fill)).clicked() {
                                channel_rack.lock().strips[ci].muted = !muted;
                            }

                            let note_name = midi_note_name(note);
                            ui.add_sized([44.0, 22.0], Label::new(RichText::new(format!("{} {}", name, note_name)).size(10.0).color(TRACK_COLORS[ci % 8])));

                            let step_w = 22.0;
                            for (si, &is_active) in steps.iter().enumerate() {
                                let is_current = si == current_step;
                                let step_fill = if is_current { Color32::from_rgb(255, 180, 200) }
                                    else if is_active { Color32::from_rgb(255, 120, 160) }
                                    else if si % 4 == 0 { Color32::from_gray(35) }
                                    else { Color32::from_gray(25) };
                                if ui.add(Button::new("").min_size(vec2(step_w, 20.0)).fill(step_fill)).clicked() {
                                    channel_rack.lock().strips[ci].toggle_step(si);
                                }
                            }
                        });
                    });
                }
            });
        });
}
