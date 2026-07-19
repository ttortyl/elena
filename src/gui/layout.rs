// GUI layout system — menu bar and panel visibility toggles.

use eframe::egui;
use eframe::egui::*;

#[derive(Debug, Clone)]
pub struct PanelVisibility {
    pub transport: bool,
    pub tracks: bool,
    pub channel_rack: bool,
    pub piano_roll: bool,
    pub file_explorer: bool,
    pub status_bar: bool,
}

impl Default for PanelVisibility {
    fn default() -> Self {
        Self { transport: true, tracks: true, channel_rack: true, piano_roll: true, file_explorer: true, status_bar: true }
    }
}

#[derive(Debug, Clone)]
pub enum MenuAction {
    SaveProject, LoadProject, ExportWav, ExportMp3, Undo, Redo,
    TogglePanel(&'static str), Quit,
}

pub fn render_menu_bar(ui: &mut egui::Ui, visibility: &mut PanelVisibility) -> Vec<MenuAction> {
    let mut actions = Vec::new();

    Panel::top("menu_bar").min_size(24.0).show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Save Project").clicked() { actions.push(MenuAction::SaveProject); ui.close_menu(); }
                if ui.button("Load Project").clicked() { actions.push(MenuAction::LoadProject); ui.close_menu(); }
                ui.separator();
                if ui.button("Export WAV...").clicked() { actions.push(MenuAction::ExportWav); ui.close_menu(); }
                if ui.button("Export MP3...").clicked() { actions.push(MenuAction::ExportMp3); ui.close_menu(); }
                ui.separator();
                if ui.button("Quit").clicked() { actions.push(MenuAction::Quit); ui.close_menu(); }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Undo").clicked() { actions.push(MenuAction::Undo); ui.close_menu(); }
                if ui.button("Redo").clicked() { actions.push(MenuAction::Redo); ui.close_menu(); }
            });
            ui.menu_button("View", |ui| {
                for (label, visible) in [
                    ("Transport", &mut visibility.transport),
                    ("Tracks", &mut visibility.tracks),
                    ("Channel Rack", &mut visibility.channel_rack),
                    ("Piano Roll", &mut visibility.piano_roll),
                    ("File Explorer", &mut visibility.file_explorer),
                    ("Status Bar", &mut visibility.status_bar),
                ] {
                    if ui.checkbox(visible, label).changed() {
                        actions.push(MenuAction::TogglePanel(label));
                    }
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("Ascension DAW v0.2.0").size(11.0).color(Color32::from_gray(160)));
            });
        });
    });

    actions
}
