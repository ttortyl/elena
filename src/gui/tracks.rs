use eframe::egui;
use eframe::egui::*;
use parking_lot::Mutex;
use std::sync::Arc;
use crate::engine::{Mixer, Transport};
use super::common::{meter_color, TRACK_COLORS};

pub fn render_track_list(
    ui: &mut egui::Ui,
    transport: &Arc<Mutex<Transport>>,
    mixer: &Arc<Mutex<Mixer<12, 2>>>,
    track_solo: &mut [bool; 12],
    track_armed: &mut [bool; 12],
) {
    Panel::left("tracks")
        .resizable(true)
        .min_size(240.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Tracks");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(Button::new("+").min_size(vec2(24.0, 20.0))).clicked() {}
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.add_sized(vec2(56.0, 14.0), Label::new(RichText::new("M S R").size(9.0).color(Color32::GRAY)));
                ui.add_sized(vec2(68.0, 14.0), Label::new(RichText::new("Name").size(9.0).color(Color32::GRAY)));
                ui.add_sized(vec2(50.0, 14.0), Label::new(RichText::new("Gain").size(9.0).color(Color32::GRAY)));
                ui.label(RichText::new("Meter").size(9.0).color(Color32::GRAY));
            });

            let t = transport.lock();
            let mut m = mixer.lock();
            let track_count = t.track_count().min(12);

            ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                for i in 0..track_count {
                    let color = TRACK_COLORS[i % TRACK_COLORS.len()];
                    render_track_row(ui, i, color, &t, &mut m, track_solo, track_armed);
                }
            });
        });
}

pub fn render_track_row(
    ui: &mut egui::Ui, idx: usize, color: Color32,
    t: &Transport, m: &mut Mixer<12, 2>,
    track_solo: &mut [bool; 12], track_armed: &mut [bool; 12],
) {
    let bg = if idx % 2 == 0 { Color32::from_gray(16) } else { Color32::from_gray(12) };
    Frame::new().fill(bg).inner_margin(Margin::symmetric(2, 1)).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (color_rect, _) = ui.allocate_exact_size(vec2(4.0, 24.0), Sense::hover());
            ui.painter().rect_filled(color_rect, 0.0, color);
            ui.add_space(2.0);

            let muted = m.is_muted(idx);
            let mute_fill = if muted { Color32::from_rgb(180, 40, 40) } else { Color32::from_gray(45) };
            if ui.add(Button::new(RichText::new("M").size(10.0)).min_size(vec2(18.0, 22.0)).fill(mute_fill)).clicked() {
                m.set_muted(idx, !muted);
            }

            let solo_fill = if track_solo[idx] { Color32::from_rgb(200, 160, 40) } else { Color32::from_gray(45) };
            if ui.add(Button::new(RichText::new("S").size(10.0)).min_size(vec2(18.0, 22.0)).fill(solo_fill)).clicked() {
                track_solo[idx] = !track_solo[idx];
            }

            let arm_fill = if track_armed[idx] { Color32::from_rgb(180, 30, 30) } else { Color32::from_gray(45) };
            if ui.add(Button::new(RichText::new("R").size(10.0)).min_size(vec2(18.0, 22.0)).fill(arm_fill)).clicked() {
                track_armed[idx] = !track_armed[idx];
            }

            ui.add_space(4.0);
            let active = t.track_active(idx);
            let name_color = if active { Color32::WHITE } else { Color32::from_gray(140) };
            ui.add_sized(vec2(64.0, 20.0), Label::new(RichText::new(format!("Trk {}", idx + 1)).size(11.0).color(name_color)));

            let mut gain = m.gain(idx);
            let slider = egui::Slider::new(&mut gain, 0.0..=2.0).show_value(false).text_color(Color32::from_gray(140));
            let gain_resp = ui.add_sized(vec2(46.0, 20.0), slider);
            if gain_resp.changed() { m.set_gain(idx, gain); }

            let peak = m.track_peak(idx);
            let (meter_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            let peak_fill = peak.clamp(0.0, 1.0).sqrt();
            let fill_w = peak_fill * meter_rect.width();
            ui.painter().rect_filled(Rect::from_min_size(meter_rect.min, vec2(fill_w, meter_rect.height())), 1.0, meter_color(peak));
            ui.painter().rect_stroke(meter_rect, 1.0, Stroke::new(1.0, Color32::from_gray(40)), StrokeKind::Inside);
        });
    });
}
