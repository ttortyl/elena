use eframe::egui;
use eframe::egui::*;
use parking_lot::Mutex;
use std::sync::Arc;
use crate::engine::Transport;

pub fn render_arrange(ui: &mut egui::Ui, transport: &Arc<Mutex<Transport>>) {
    CentralPanel::default().show(ui, |ui| {
        let t = transport.lock();
        let available = ui.available_size();

        let ruler_h = 24.0;
        let ruler_rect = Rect::from_min_size(ui.next_widget_position(), vec2(available.x, ruler_h));
        ui.allocate_rect(ruler_rect, Sense::hover());

        let bar_w = 80.0;
        let beat_w = bar_w / 4.0;
        let bars_visible = ((available.x / bar_w).ceil() as u64).max(4);

        for bar in 0..bars_visible {
            let bx = ruler_rect.min.x + bar as f32 * bar_w;
            ui.painter().line_segment([pos2(bx, ruler_rect.min.y), pos2(bx, ruler_rect.max.y + available.y - ruler_h)], Stroke::new(1.0, Color32::from_gray(30)));
            for b in 1..4 {
                let beat_x = bx + b as f32 * beat_w;
                ui.painter().line_segment([pos2(beat_x, ruler_rect.min.y + 8.0), pos2(beat_x, ruler_rect.max.y + available.y - ruler_h)], Stroke::new(0.5, Color32::from_gray(18)));
            }
            ui.painter().text(pos2(bx + 4.0, ruler_rect.min.y + 4.0), Align2::LEFT_TOP, format!("{}", bar + 1), FontId::proportional(11.0), Color32::from_gray(120));
        }

        if t.playing() {
            let bar = t.bar() as f32;
            let beat_frac = t.beat_in_bar() as f32 + t.beat_fraction();
            let px = ruler_rect.min.x + (bar * bar_w) + (beat_frac * beat_w);
            ui.painter().line_segment([pos2(px, ruler_rect.min.y), pos2(px, ruler_rect.max.y + available.y - ruler_h)], Stroke::new(2.0, Color32::from_rgb(255, 192, 203)));
            let tri = [pos2(px, ruler_rect.min.y), pos2(px - 5.0, ruler_rect.min.y + 10.0), pos2(px + 5.0, ruler_rect.min.y + 10.0)];
            ui.painter().add(Shape::convex_polygon(tri.to_vec(), Color32::from_rgb(255, 192, 203), Stroke::NONE));
        } else {
            ui.painter().text(ruler_rect.center() + vec2(0.0, 40.0), Align2::CENTER_CENTER, "Press ▶ to start — MIDI keyboard connected", FontId::proportional(14.0), Color32::from_gray(100));
        }
    });
}

pub fn render_status(ui: &mut egui::Ui, transport: &Arc<Mutex<Transport>>) {
    let t = transport.lock();
    Panel::bottom("status").show(ui, |ui| {
        ui.horizontal(|ui| {
            let state = if t.recording() { RichText::new("⏺ REC").color(Color32::RED) }
                else if t.playing() { RichText::new("▶ PLAY").color(Color32::from_rgb(255, 192, 203)) }
                else { RichText::new("■ STOP").color(Color32::GRAY) };
            ui.label(state);
            ui.separator();
            ui.label(format!("{} BPM", t.tempo() as u32));
            ui.separator();
            let bar = t.bar() + 1;
            let beat = t.beat_in_bar() + 1;
            ui.label(format!("Bar {bar}:{beat}"));
            ui.separator();
            ui.label(format!("{} Hz", t.sample_rate() as u32));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("v0.1.0").size(10.0).color(Color32::GRAY));
            });
        });
    });
}
