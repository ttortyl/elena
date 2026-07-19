use eframe::egui;
use eframe::egui::*;
use parking_lot::Mutex;
use std::sync::Arc;
use crate::engine::{Mixer, Transport};
use super::common::meter_color;

pub fn render_transport(ui: &mut egui::Ui, transport: &Arc<Mutex<Transport>>, mixer: &Arc<Mutex<Mixer<12, 2>>>) {
    let t = transport.lock();
    let playing = t.playing();
    let recording = t.recording();
    let tempo = t.tempo();
    let bar = t.bar() + 1;
    let beat = t.beat_in_bar() + 1;
    let tick = (t.beat_fraction() * 960.0) as u32;
    let loop_on = t.loop_start().is_some();
    let metro_on = t.metronome_enabled();
    drop(t);

    Panel::top("transport").show(ui, |ui| {
        ui.horizontal(|ui| {
            let play_label = if playing { "⏸" } else { "▶" };
            let play_btn = Button::new(RichText::new(play_label).size(18.0)).min_size(vec2(36.0, 28.0));
            if ui.add(play_btn).clicked() {
                let mut t = transport.lock();
                if t.playing() { t.pause(); } else { t.play(); }
            }

            let stop_btn = Button::new(RichText::new("⏹").size(16.0)).min_size(vec2(36.0, 28.0));
            if ui.add(stop_btn).clicked() { transport.lock().stop(); }

            let rec_color = if recording { Color32::RED } else { Color32::from_rgb(180, 80, 80) };
            let rec_btn = Button::new(RichText::new("⏺").size(18.0).color(rec_color)).min_size(vec2(36.0, 28.0));
            if ui.add(rec_btn).clicked() { transport.lock().record(); }

            ui.separator();

            let loop_color = if loop_on { Color32::from_rgb(0xFF, 0xC0, 0xCB) } else { Color32::GRAY };
            let loop_btn = Button::new(RichText::new("🔁").size(14.0).color(loop_color)).min_size(vec2(36.0, 28.0));
            if ui.add(loop_btn).clicked() {
                let mut t = transport.lock();
                if t.loop_start().is_some() { t.set_loop(None, None); }
                else { let pos = t.position(); let spb = t.samples_per_beat(); t.set_loop(Some(0), Some(pos + spb * 16)); }
            }

            let metro_color = if metro_on { Color32::from_rgb(0xFF, 0xC0, 0xCB) } else { Color32::GRAY };
            let metro_btn = Button::new(RichText::new("🔊").size(14.0).color(metro_color)).min_size(vec2(36.0, 28.0));
            if ui.add(metro_btn).clicked() {
                let mut t = transport.lock();
                let on = t.metronome_enabled();
                t.set_metronome(!on);
            }

            ui.separator();
            ui.label("BPM");
            let mut tempo_val = tempo;
            let tempo_resp = ui.add(DragValue::new(&mut tempo_val).range(20.0..=300.0).speed(0.5));
            if tempo_resp.changed() { transport.lock().set_tempo(tempo_val); }

            ui.separator();
            ui.label(RichText::new(format!("{bar:>3}:{beat}.{tick:03}")).size(14.0).color(Color32::WHITE));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let m = mixer.lock();
                let peak = m.master_peak();
                drop(m);
                let db = if peak > 0.0 { 20.0 * peak.log10() } else { -60.0 };
                ui.label(RichText::new(format!("{db:>5.1} dB")).size(11.0).color(meter_color(peak)));
                let desired = vec2(60.0, 14.0);
                let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
                let meter_w = (peak.clamp(0.0, 1.0).sqrt()) * rect.width();
                ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(meter_w, rect.height())), 2.0, meter_color(peak));
                ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, Color32::from_gray(60)), StrokeKind::Inside);
            });
        });
    });
}
