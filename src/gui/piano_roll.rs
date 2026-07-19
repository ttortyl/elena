use eframe::egui;
use eframe::egui::*;
use parking_lot::Mutex;
use std::sync::Arc;
use crate::engine::PianoRoll;
use super::common::{midi_note_name, TRACK_COLORS};

pub fn render_piano_roll(ui: &mut egui::Ui, piano_roll: &Arc<Mutex<PianoRoll>>) {
    Panel::bottom("piano_roll")
        .resizable(true)
        .default_size(180.0)
        .min_size(100.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Piano Roll");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new("Clear").min_size(vec2(48.0, 20.0))).clicked() {
                        piano_roll.lock().clear();
                    }
                });
            });
            ui.separator();

            let note_min: u8 = 48;
            let note_max: u8 = 84;
            let note_count = (note_max - note_min + 1) as usize;
            let row_h = 16.0;
            let step_w = 22.0;
            let label_w = 36.0;

            let mut grid = vec![vec![false; 16]; note_count];
            {
                let pr = piano_roll.lock();
                for step in 0u8..16u8 {
                    for (note, _, _) in pr.get_notes_at_step(step) {
                        if note >= note_min && note <= note_max {
                            let row = (note_max - note) as usize;
                            grid[row][step as usize] = true;
                        }
                    }
                }
            }

            ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                for row in 0..note_count {
                    let midi_note = note_max - row as u8;
                    let note_name = midi_note_name(midi_note);

                    ui.horizontal(|ui| {
                        ui.add_sized([label_w, row_h],
                            Label::new(RichText::new(note_name).size(9.0).color(Color32::from_gray(160))));

                        for step in 0u8..16u8 {
                            let active = grid[row][step as usize];
                            let fill = if active {
                                TRACK_COLORS[(midi_note % 8) as usize]
                            } else if step % 4 == 0 {
                                Color32::from_gray(30)
                            } else {
                                Color32::from_gray(20)
                            };
                            let btn = Button::new("").min_size(vec2(step_w, row_h)).fill(fill);
                            if ui.add(btn).clicked() {
                                let mut pr = piano_roll.lock();
                                if active {
                                    pr.remove_note(midi_note, step);
                                } else {
                                    pr.add_note(midi_note, step, 1, 100);
                                }
                            }
                        }
                    });
                }
            });
        });
}
