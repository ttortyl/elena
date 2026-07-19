pub mod audio_config;
pub mod automation;
pub mod channel;
pub mod compressor;
pub mod filter;
pub mod freeze;
pub mod graph;
pub mod history;
pub mod lfo;
pub mod midi;
pub mod midi_clock;
pub mod mixer;
pub mod mp3_export;
pub mod nodes;
pub mod pattern;
pub mod piano_roll;
pub mod plugin_rack;
pub mod pulse_output;
pub mod quantize;
pub mod recorder;
pub mod reverb;
pub mod sampler;
pub mod sequencer;
pub mod song_mode;
pub mod timestretch;
pub mod transport;

use parking_lot::Mutex;
use pulse_output::PulseOutput;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use std::sync::atomic::{AtomicBool, Ordering};
use compressor::CompressorNode;
use history::History;
use lfo::{LfoNode, ModMatrix};
use filter::FilterNode;

use graph::{AudioNode, Graph};
use midi::MidiRing;
use nodes::MetronomeNode;
pub use channel::ChannelRack;
pub use midi_clock::MidiClock;
use automation::AutomationStore;
use recorder::Recorder;
use crate::plugins::scanner::PluginRegistry;
pub use mixer::Mixer;
pub use pattern::PatternManager;
pub use piano_roll::PianoRoll;
pub use song_mode::SongMode;
pub use transport::Transport;

pub struct EngineState {
    pub transport: Arc<Mutex<Transport>>,
    pub mixer: Arc<Mutex<Mixer<12, 2>>>,
    pub midi_clock: Arc<Mutex<MidiClock>>,
}
pub struct Engine {
    transport: Arc<Mutex<Transport>>,
    mixer: Arc<Mutex<Mixer<12, 2>>>,
    graph: Option<Arc<Mutex<Graph<16, 64>>>>,
    channel_rack: Arc<Mutex<ChannelRack>>,
    metro_node: Arc<Mutex<MetronomeNode>>,
    piano_roll: Arc<Mutex<PianoRoll>>,
    lfos: Arc<Mutex<Vec<LfoNode>>>,
    mod_matrix: Arc<Mutex<ModMatrix>>,
    pattern_manager: Arc<Mutex<PatternManager>>,
    automation: Arc<Mutex<AutomationStore>>,
    history: Arc<Mutex<History>>,
    midi_clock: Arc<Mutex<MidiClock>>,
    song_mode: Arc<Mutex<Option<SongMode>>>,
    recorder: Arc<Mutex<Option<Recorder>>>,
    plugin_registry: Arc<Mutex<PluginRegistry>>,
    midi_ring: MidiRing,
    _midi_connections: Vec<midir::MidiInputConnection<()>>,
    running: Arc<AtomicBool>,
}

impl Engine {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let sr: f32 = 48000.0;
        println!("Engine: 2 ch, {:.1} kHz", sr / 1000.0);

        let midi_ring = MidiRing::new();
        let midi_connections = midi::start_midi(&midi_ring)?;
        let transport = Arc::new(Mutex::new(Transport::new(sr)));
        let mixer = Arc::new(Mutex::new(Mixer::new()));
        let channel_rack = Arc::new(Mutex::new(ChannelRack::default()));
        let metro_node = Arc::new(Mutex::new(MetronomeNode::new(sr)));
        let piano_roll = Arc::new(Mutex::new(PianoRoll::new()));
        let automation = Arc::new(Mutex::new(AutomationStore::new()));
        let pattern_manager = {
            let mut pm = PatternManager::new();
            pm.add_pattern("Basic", channel_rack.lock().strips.iter()
                .map(|s| s.steps)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap_or([[false; 16]; 8]));
            Arc::new(Mutex::new(pm))
        };
        let lfos = Arc::new(Mutex::new(Vec::<LfoNode>::new()));
        let mod_matrix = Arc::new(Mutex::new(ModMatrix::new()));

        let mut g: Graph<16, 64> = Graph::new();
        g.add_node(Box::new(nodes::DelayNode::new(sr, (sr * 0.1875) as usize, 0.4, 0.35)));       // 0
        g.add_node(Box::new(FilterNode::new(filter::FilterMode::LowPass, sr, 5000.0, 0.7)));         // 1
        g.add_node(Box::new(CompressorNode::new(sr, -20.0, 4.0, 5.0, 50.0, 3.0, 10.0)));            // 2
        g.add_node(Box::new(nodes::SaturationNode::new(2.5)));                                       // 3
        g.add_node(Box::new(nodes::ChorusNode::new(sr, 0.6, 0.5, 0.4)));                             // 4
        g.add_node(Box::new(reverb::ReverbNode::new(sr, 0.5, 0.5, 0.25)));                           // 5
        g.add_node(Box::new(SinkNode));                                                        // 6
        // Delay → Filter → Comp → Sat → Chorus → Reverb → Sink:0,  Delay dry → Sink:1
        g.connect(0, 0, 1, 0);  g.connect(1, 0, 2, 0);  g.connect(2, 0, 3, 0);
        g.connect(3, 0, 4, 0);  g.connect(4, 0, 5, 0);  g.connect(5, 0, 6, 0);
        g.connect(0, 0, 6, 1);
        let graph = Arc::new(Mutex::new(g));

        let history = Arc::new(Mutex::new(History::new(256)));
        let midi_clock = Arc::new(Mutex::new(MidiClock::new()));
        let song_mode = Arc::new(Mutex::new(None));
        let recorder = Arc::new(Mutex::new(None));
        let plugin_registry = Arc::new(Mutex::new(PluginRegistry::new()));
        Ok(Self { transport, mixer, graph: Some(graph), channel_rack, metro_node, piano_roll, lfos, mod_matrix, pattern_manager, automation, history, midi_clock, midi_ring, _midi_connections: midi_connections, song_mode, recorder, plugin_registry, running: Arc::new(AtomicBool::new(false)) })
    }

    pub fn start(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let transport = self.transport.clone();
        let mixer = self.mixer.clone();
        let graph = self.graph.take().expect("graph already consumed");
        let metro_node = self.metro_node.clone();
        let automation = self.automation.clone();
        let lfos = self.lfos.clone();
        let mod_matrix = self.mod_matrix.clone();
        let running = self.running.clone();
        let midi_ring = self.midi_ring.arc();
        running.store(true, Ordering::SeqCst);

        let sr: u32 = 48000;
        let channels: u8 = 2;
        let buffer_size: usize = 128;
        let _buffer_dur = Duration::from_secs_f64(buffer_size as f64 / sr as f64);

        thread::spawn(move || {
            let pa = match PulseOutput::new(sr, channels, "Ascension DAW") {
                Ok(p) => p,
                Err(e) => { eprintln!("PulseAudio error: {e}"); return; }
            };
            let mut buf = vec![0.0f32; buffer_size * channels as usize];
            let mut last_beat: u64 = 0;
            let mut edge_data = vec![0.0f32; 256];
            let mut metro_out = vec![0.0f32; 256];
            // Pre-allocated collections — reused every cycle to avoid allocations
            let mut auto_vals_buf: Vec<(automation::ParameterId, f32)> = Vec::with_capacity(32);
            let mut lfo_vals_buf: Vec<f32> = Vec::with_capacity(8);
            let mut mod_vals_buf: Vec<(automation::ParameterId, f32)> = Vec::with_capacity(32);
            while running.load(Ordering::SeqCst) {
                // ── Phase 1: snapshot transport + drain MIDI ──
                let (playing, beat, metro_enabled, beat_fraction, tempo, midi_events) = {
                    let mut t = transport.lock();
                    for ev in midi_ring.lock().drain(..) {
                        t.handle_note(ev.note, ev.velocity, ev.on);
                    }
                    let evs = t.drain_midi();
                    (t.playing(), t.beat(), t.metronome_enabled(), t.beat_fraction(), t.tempo(), evs)
                };

                // ── Phase 2: metronome trigger ──
                if beat != last_beat && metro_enabled {
                    metro_node.lock().trigger();
                }
                last_beat = beat;


                // ── Phase 4: dispatch external MIDI + process graph ──
                {
                    let mut g = graph.lock();
                    // Dispatch external MIDI to all nodes
                    for &(n, v, on) in &midi_events {
                        for ni in 0..g.node_count() {
                            if let Some(node) = g.node_mut(ni) {
                                node.handle_midi(n, v, on);
                            }
                        }
                    }
                    g.process(buffer_size, &[]);
                }

                // ── Phase 5: read edges + metronome + mix ──
                {
                    let mut m = mixer.lock();
                    m.clear(buffer_size);

                    let g = graph.lock();
                    for ci in 0..7 {
                        g.read_edge(ci, &mut edge_data, buffer_size);
                        let track_buf = m.track_buffer(ci);
                        for f in 0..buffer_size {
                            track_buf[f][0] += edge_data[f];
                            track_buf[f][1] += edge_data[f];
                        }
                        // Report per-edge source latency for delay compensation.
                        m.set_track_latency(ci, g.edge_source_latency(ci));
                    }
                    drop(g);

                    // Metronome
                    {
                        let mut metro = metro_node.lock();
                        metro.process(&[], &mut [&mut metro_out[..buffer_size]], buffer_size);
                        let track_buf = m.track_buffer(7);
                        for f in 0..buffer_size {
                            track_buf[f][0] += metro_out[f];
                            track_buf[f][1] += metro_out[f];
                        }
                    }

                    m.mix_to(&mut buf, buffer_size);
                    m.compute_peaks(buffer_size);
                }

                // ── Phase 6: advance transport ──
                transport.lock().advance(buffer_size);

                // ── Apply automation + LFO modulation (batched) ──
                {
                    let t = transport.lock();
                    let time = t.position() as f64 / sr as f64;
                    drop(t);

                    let auto = automation.lock();
                    auto_vals_buf.clear();
                    auto_vals_buf.extend(auto.evaluate(time));
                    drop(auto);

                    let mut lfos_lock = lfos.lock();
                    for lfo in lfos_lock.iter_mut() { lfo.pre_process(beat_fraction, tempo, buffer_size); }
                    let mut lfo_buf = [0.0f32; 256];
                    for lfo in lfos_lock.iter_mut() { lfo.process(&[], &mut [&mut lfo_buf[..buffer_size]], buffer_size); }
                    lfo_vals_buf.clear();
                    lfo_vals_buf.extend(lfos_lock.iter().map(|l| l.value()));
                    drop(lfos_lock);

                    let mm = mod_matrix.lock();
                    mod_vals_buf.clear();
                    mod_vals_buf.extend(mm.evaluate(&lfo_vals_buf));
                    drop(mm);

                    let mut m = mixer.lock();
                    for (param, val) in &auto_vals_buf {
                        match param {
                            automation::ParameterId::TrackGain(t) => m.set_gain(*t, val * 2.0),
                            automation::ParameterId::TrackPan(t) => m.set_pan(*t, val * 2.0 - 1.0),
                            automation::ParameterId::TrackMute(t) => m.set_muted(*t, *val > 0.5),
                            _ => {}
                        }
                    }
                    for (param, mod_val) in &mod_vals_buf {
                        match param {
                            automation::ParameterId::TrackGain(t) => {
                                let g = m.gain(*t); m.set_gain(*t, (g + mod_val).clamp(0.0, 2.0));
                            }
                            automation::ParameterId::TrackPan(t) => {
                                let p = m.pan(*t); m.set_pan(*t, (p + mod_val).clamp(-1.0, 1.0));
                            }
                            _ => {}
                        }
                    }
                    drop(m);

                    // Filter modulation requires graph lock
                    for (param, mod_val) in &mod_vals_buf {
                        match param {
                            automation::ParameterId::FilterCutoff => {
                                let mut g = graph.lock();
                                if let Some(node) = g.node_mut(1) {
                                    if let Some(f) = node.as_any_mut().downcast_mut::<FilterNode>() {
                                        f.set_cutoff((5000.0 + mod_val * 4000.0).clamp(20.0, 20000.0));
                                    }
                                }
                            }
                            automation::ParameterId::FilterResonance => {
                                let mut g = graph.lock();
                                if let Some(node) = g.node_mut(1) {
                                    if let Some(f) = node.as_any_mut().downcast_mut::<FilterNode>() {
                                        f.set_resonance((0.7 + mod_val * 0.6).clamp(0.5, 20.0));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }

                // ── Evaluate LFOs + modulation matrix ──
                {
                    // Step 1: update sync phases and advance each LFO
                    let mut lfos_lock = lfos.lock();
                    for lfo in lfos_lock.iter_mut() {
                        lfo.pre_process(beat_fraction, tempo, buffer_size);
                    }
                    // Process each LFO to advance its internal state
                    let mut lfo_out = [0.0f32; 256];
                    for lfo in lfos_lock.iter_mut() {
                        lfo.process(&[], &mut [&mut lfo_out[..buffer_size]], buffer_size);
                    }
                    let lfo_vals: Vec<f32> = lfos_lock.iter().map(|l| l.value()).collect();
                    drop(lfos_lock);

                    // Step 2: evaluate mod matrix
                    let mm = mod_matrix.lock();
                    let mods = mm.evaluate(&lfo_vals);
                    drop(mm);

                    // Step 3: apply modulation to parameters
                    for (param, mod_val) in mods {
                        match param {
                            automation::ParameterId::TrackGain(t) => {
                                let mut m = mixer.lock();
                                let cur = m.gain(t);
                                m.set_gain(t, (cur + mod_val).clamp(0.0, 2.0));
                            }
                            automation::ParameterId::TrackPan(t) => {
                                let mut m = mixer.lock();
                                let cur = m.pan(t);
                                m.set_pan(t, (cur + mod_val).clamp(-1.0, 1.0));
                            }
                            automation::ParameterId::FilterCutoff => {
                                let mut g = graph.lock();
                                if let Some(node) = g.node_mut(1) {
                                    if let Some(filter) = node.as_any_mut().downcast_mut::<FilterNode>() {
                                        // Modulate cutoff: base 5000 Hz ± 4000 Hz from modulation
                                        let new_cutoff = (5000.0 + mod_val * 4000.0).clamp(20.0, 20000.0);
                                        filter.set_cutoff(new_cutoff);
                                    }
                                }
                            }
                            automation::ParameterId::FilterResonance => {
                                let mut g = graph.lock();
                                if let Some(node) = g.node_mut(1) {
                                    if let Some(filter) = node.as_any_mut().downcast_mut::<FilterNode>() {
                                        // Modulate resonance: base 0.7 ± 0.6 from modulation
                                        let new_res = (0.7 + mod_val * 0.6).clamp(0.5, 20.0);
                                        filter.set_resonance(new_res);
                                    }
                                }
                            }
                            _ => {} // Other params not yet wired
                        }
                    }
                }
                if !playing {
                    let has_signal = buf.iter().any(|&s| s.abs() > 0.0001);
                    if !has_signal { buf.fill(0.0); }
                }
                for s in &mut buf { *s *= 0.25; }

                if let Err(e) = pa.write_f32(&buf) {
                    eprintln!("PulseAudio write error: {e}");
                }
            }
        });

        println!("Engine: started");
        Ok(())
    }

    pub fn stop(&mut self) { self.running.store(false, Ordering::SeqCst); }
    pub fn transport(&self) -> &Arc<Mutex<Transport>> { &self.transport }
    pub fn mixer(&self) -> &Arc<Mutex<Mixer<12, 2>>> { &self.mixer }
    pub fn graph(&self) -> &Arc<Mutex<Graph<16, 64>>> { self.graph.as_ref().expect("graph unavailable") }
    pub fn channel_rack(&self) -> &Arc<Mutex<ChannelRack>> { &self.channel_rack }
    pub fn metro_node(&self) -> &Arc<Mutex<MetronomeNode>> { &self.metro_node }
    pub fn piano_roll(&self) -> &Arc<Mutex<PianoRoll>> { &self.piano_roll }
    pub fn pattern_manager(&self) -> &Arc<Mutex<PatternManager>> { &self.pattern_manager }
    pub fn automation(&self) -> &Arc<Mutex<AutomationStore>> { &self.automation }
    pub fn history(&self) -> &Arc<Mutex<History>> { &self.history }
    pub fn midi_clock(&self) -> &Arc<Mutex<MidiClock>> { &self.midi_clock }
    pub fn song_mode(&self) -> &Arc<Mutex<Option<SongMode>>> { &self.song_mode }
    pub fn lfos(&self) -> &Arc<Mutex<Vec<LfoNode>>> { &self.lfos }
    pub fn mod_matrix(&self) -> &Arc<Mutex<ModMatrix>> { &self.mod_matrix }
    pub fn state(&self) -> Arc<EngineState> {
        Arc::new(EngineState { transport: self.transport.clone(), mixer: self.mixer.clone(), midi_clock: self.midi_clock.clone() })
    }

    /// Load a .wav sample into the sampler node. Returns the slot index.
    pub fn load_sample(&self, path: &str) -> Result<usize, String> {
        let mut g = self.graph.as_ref().expect("graph unavailable").lock();
        if let Some(node) = g.node_mut(0) {
            if let Some(sampler) = node.as_any_mut().downcast_mut::<crate::engine::sampler::SamplerNode>() {
                return sampler.load_wav(path);
            }
        }
        Err("sampler node not found".into())
    }
}

struct SinkNode;

impl graph::AudioNode for SinkNode {
    fn name(&self) -> &str { "sink" }
    fn num_inputs(&self) -> usize { 2 }
    fn process(&mut self, _i: &[&[f32]], _o: &mut [&mut [f32]], _f: usize) {}
}
