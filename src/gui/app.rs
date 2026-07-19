use eframe::egui::*;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use crate::engine::{ChannelRack, Engine, Mixer, PatternManager, PianoRoll, Transport};
use super::arrange::{render_arrange, render_status};
use super::layout::{render_menu_bar, MenuAction, PanelVisibility};
use super::piano_roll::render_piano_roll;
use super::rack::render_channel_rack;
use super::theme::apply_ascension_visuals;
use super::tracks::render_track_list;
use super::transport::render_transport;

pub struct DawApp {
    #[allow(dead_code)]
    engine: Engine,
    transport: Arc<Mutex<Transport>>,
    mixer: Arc<Mutex<Mixer<12, 2>>>,
    channel_rack: Arc<Mutex<ChannelRack>>,
    piano_roll: Arc<Mutex<PianoRoll>>,
    pattern_manager: Arc<Mutex<PatternManager>>,
    track_solo: [bool; 12],
    track_armed: [bool; 12],
    panel_visibility: PanelVisibility,
    current_dir: PathBuf,
    dir_entries: Vec<(String, bool)>,
}

impl DawApp {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut engine = Engine::new()?;
        let transport = engine.transport().clone();
        let mixer = engine.mixer().clone();
        let channel_rack = engine.channel_rack().clone();
        let piano_roll = engine.piano_roll().clone();
        let pattern_manager = engine.pattern_manager().clone();
        engine.start()?;
        let current_dir = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir_entries = read_dir_entries(&current_dir);
        Ok(Self {
            engine, transport, mixer, channel_rack, piano_roll, pattern_manager,
            track_solo: [false; 12], track_armed: [false; 12],
            panel_visibility: PanelVisibility::default(),
            current_dir, dir_entries,
        })
    }

    fn refresh_dir(&mut self) {
        self.dir_entries = read_dir_entries(&self.current_dir);
    }

    fn render_file_explorer(&mut self, ui: &mut egui::Ui) {
        Panel::right("file_explorer")
            .resizable(true)
            .default_size(200.0)
            .min_size(140.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Files");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(Button::new("\u{21ba}").min_size(vec2(24.0, 20.0))).clicked() {
                            self.refresh_dir();
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add(Button::new("\u{2b06}").min_size(vec2(24.0, 20.0))).clicked() {
                        if self.current_dir.pop() { self.refresh_dir(); }
                    }
                    ui.label(RichText::new(self.current_dir.display().to_string()).size(11.0).color(Color32::from_gray(180)));
                });
                ui.separator();

                let mut navigate_to: Option<String> = None;
                let mut load_sample: Option<String> = None;
                ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    for (name, is_dir) in &self.dir_entries {
                        let is_wav = !is_dir && name.to_lowercase().ends_with(".wav");
                        let icon = if *is_dir { "\u{1f4c1} " } else if is_wav { "\u{1f3b5} " } else { "\u{1f4c4} " };
                        let color = if is_wav { Color32::from_rgb(180, 255, 180) } else { Color32::WHITE };
                        let text = RichText::new(format!("{icon}{name}")).size(11.0).color(color);
                        let resp = ui.add(Button::new(text).min_size(vec2(ui.available_width(), 18.0)).fill(Color32::TRANSPARENT));
                        if resp.clicked() {
                            if *is_dir { navigate_to = Some(name.clone()); }
                            else if is_wav { load_sample = Some(name.clone()); }
                        }
                    }
                });
                if let Some(dir_name) = navigate_to { self.current_dir.push(dir_name); self.refresh_dir(); }
                if let Some(wav_name) = load_sample {
                    let full_path = self.current_dir.join(&wav_name);
                    match self.engine.load_sample(&full_path.to_string_lossy()) {
                        Ok(idx) => println!("Loaded sample into slot {idx}: {wav_name}"),
                        Err(e) => eprintln!("Failed to load {wav_name}: {e}"),
                    }
                }
            });
    }

    pub fn run(self) -> Result<(), Box<dyn std::error::Error>> {
        let native_options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 720.0]),
            ..Default::default()
        };
        eframe::run_native("Ascension DAW", native_options, Box::new(|cc| {
            apply_ascension_visuals(cc.egui_ctx.clone());
            Ok(Box::new(self))
        }))?;
        Ok(())
    }
}

impl eframe::App for DawApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        apply_ascension_visuals(ui.ctx().clone());

        // Keyboard shortcuts
        let input = ui.input(|i| i.clone());
        if input.key_pressed(egui::Key::Space) {
            let mut t = self.transport.lock();
            if t.playing() { t.pause(); } else { t.play(); }
        }
        if input.key_pressed(egui::Key::Enter) { self.transport.lock().stop(); }
        if input.key_pressed(egui::Key::R) { self.transport.lock().record(); }
        if input.modifiers.ctrl && input.key_pressed(egui::Key::Z) {
            if input.modifiers.shift {
            } else {
            }
        }
        for key in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4,
                     egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8] {
            if input.key_pressed(key) {
                let idx = (key as u8 - egui::Key::Num1 as u8) as usize;
                let mut rack = self.channel_rack.lock();
                if idx < rack.strip_count() { rack.strips[idx].muted = !rack.strips[idx].muted; }
            }
        }

        render_ui(ui, &self.transport, &self.mixer, &self.channel_rack,
                  &self.piano_roll, &self.pattern_manager,
                  &mut self.track_solo, &mut self.track_armed);
        self.render_file_explorer(ui);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }
}

fn render_ui(
    ui: &mut egui::Ui,
    transport: &Arc<Mutex<Transport>>,
    mixer: &Arc<Mutex<Mixer<12, 2>>>,
    channel_rack: &Arc<Mutex<ChannelRack>>,
    piano_roll: &Arc<Mutex<PianoRoll>>,
    pattern_manager: &Arc<Mutex<PatternManager>>,
    track_solo: &mut [bool; 12],
    track_armed: &mut [bool; 12],
) {
    render_transport(ui, transport, mixer);
    render_track_list(ui, transport, mixer, track_solo, track_armed);
    render_channel_rack(ui, transport, channel_rack, pattern_manager);
    render_piano_roll(ui, piano_roll);
    render_status(ui, transport);
    render_arrange(ui, transport);
}

fn read_dir_entries(path: &PathBuf) -> Vec<(String, bool)> {
    let mut entries: Vec<(String, bool)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            entries.push((name, is_dir));
        }
    }
    entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    entries
}
