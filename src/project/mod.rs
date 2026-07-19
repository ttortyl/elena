// Project file format: save/load the full DAW session.
// Uses RON (Rusty Object Notation) — human-readable, serde-compatible.

use serde::{Deserialize, Serialize};
use crate::engine::channel::ChannelRack;
use crate::engine::mixer::Mixer;
use crate::engine::pattern::PatternManager;

// ── Serializable DAW state ───────────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    pub tempo: f32,
    pub tracks: Vec<TrackDef>,
    pub plugins: Vec<PluginDef>,
    pub channels: Vec<ChannelData>,
    pub patterns: Vec<PatternData>,
    /// Automation envelopes.
    pub automation: Vec<AutomationEntry>,
    /// Mixer send routing.
    pub sends: Vec<SendEntry>,
    /// Mixer sidechain routing.
    pub sidechains: Vec<SidechainEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TrackDef {
    pub name: String,
    pub gain: f32,
    pub pan: f32,
    pub muted: bool,
    pub solo: bool,
    pub track_type: String, // "audio", "bus", "vca"
    pub plugin_index: Option<usize>,
    pub midi_channel: Option<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PluginDef {
    pub format: String,
    pub uri: String,
    pub path: String,
    pub preset: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelData {
    pub name: String,
    pub note: u8,
    pub steps: [bool; 16],
    pub muted: bool,
    pub solo: bool,
    pub mixer_track: usize,
    pub color: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternData {
    pub name: String,
    pub steps: [[bool; 16]; 8],
}

/// A single automation point.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationPointData {
    pub time_secs: f64,
    pub value: f32,
}

/// Serialized automation lane.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationEntry {
    pub param: String, // serialized ParameterId
    pub points: Vec<AutomationPointData>,
}

/// Serialized send routing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendEntry {
    pub from_track: usize,
    pub to_track: usize,
    pub level: f32,
    pub pre_fader: bool,
}

/// Serialized sidechain routing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidechainEntry {
    pub target: usize,
    pub source: usize,
    pub level: f32,
}

// ── Project impl ─────────────────────────────────────────────────

impl Project {
    pub fn new(tempo: f32) -> Self {
        Self {
            version: 2,
            tempo,
            tracks: Vec::new(),
            plugins: Vec::new(),
            channels: Vec::new(),
            patterns: Vec::new(),
            automation: Vec::new(),
            sends: Vec::new(),
            sidechains: Vec::new(),
        }
    }

    pub fn save(&self, path: &str) -> Result<(), Box<dyn std::error::Error>> {
        let data = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())?;
        std::fs::write(path, data)?;
        Ok(())
    }

    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let data = std::fs::read_to_string(path)?;
        let project: Self = ron::from_str(&data)?;
        Ok(project)
    }

    /// Populate channel rack strips from project data.
    pub fn to_channel_rack(&self) -> ChannelRack {
        let mut rack = ChannelRack::new();
        for ch in &self.channels {
            let mut strip = crate::engine::channel::ChannelStrip::new(&ch.name, ch.note, ch.color);
            strip.steps = ch.steps;
            strip.muted = ch.muted;
            strip.solo = ch.solo;
            strip.mixer_track = ch.mixer_track;
            rack.add_strip(strip);
        }
        rack
    }

    /// Populate pattern manager from project data.
    pub fn to_patterns(&self) -> PatternManager {
        let mut pm = PatternManager::new();
        for p in &self.patterns {
            pm.add_pattern(&p.name, p.steps);
        }
        pm
    }

    /// Populate this project from live engine state.
    pub fn from_engine<const T: usize, const C: usize>(
        rack: &ChannelRack,
        mixer: &Mixer<T, C>,
        patterns: &PatternManager,
        tempo: f32,
    ) -> Self {
        let channels: Vec<ChannelData> = rack.strips.iter().map(|s| ChannelData {
            name: s.name.clone(),
            note: s.note,
            steps: s.steps,
            muted: s.muted,
            solo: s.solo,
            mixer_track: s.mixer_track,
            color: s.color,
        }).collect();

        let pattern_vec: Vec<PatternData> = patterns.patterns().iter()
            .map(|(name, pat)| PatternData { name: name.clone(), steps: pat.steps })
            .collect();

        let tracks: Vec<TrackDef> = (0..T).map(|i| TrackDef {
            name: mixer.track_name(i).to_string(),
            gain: mixer.gain(i),
            pan: mixer.pan(i),
            muted: mixer.is_muted(i),
            solo: mixer.is_solo(i),
            track_type: "audio".into(),
            plugin_index: None,
            midi_channel: None,
        }).collect();

        let sends: Vec<SendEntry> = (0..T).flat_map(|t| {
            mixer.sends_for(t).iter().map(move |s| SendEntry {
                from_track: t,
                to_track: s.dest,
                level: s.level,
                pre_fader: s.pre_fader,
            })
        }).collect();

        let sidechains: Vec<SidechainEntry> = (0..T).flat_map(|t| {
            mixer.sidechains_for(t).iter().map(move |s| SidechainEntry {
                target: t,
                source: s.source,
                level: s.level,
            })
        }).collect();

        Self {
            version: 2,
            tempo,
            tracks,
            plugins: Vec::new(),
            channels,
            patterns: pattern_vec,
            automation: Vec::new(),
            sends,
            sidechains,
        }
    }

    /// Apply saved mixer state to a live mixer.
    pub fn apply_mixer<const T: usize, const C: usize>(&self, mixer: &mut Mixer<T, C>) {
        for (i, track) in self.tracks.iter().enumerate() {
            if i < T {
                mixer.set_gain(i, track.gain);
                mixer.set_pan(i, track.pan);
                mixer.set_muted(i, track.muted);
                mixer.set_solo(i, track.solo);
                mixer.set_track_name(i, track.name.clone());
            }
        }
        for send in &self.sends {
            mixer.add_send(send.from_track, send.to_track, send.level, send.pre_fader);
        }
        for sc in &self.sidechains {
            mixer.add_sidechain(sc.target, sc.source, sc.level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::channel::ChannelRack;
    use crate::engine::mixer::Mixer;
    use crate::engine::pattern::PatternManager;

    #[test]
    fn roundtrip_serialize_deserialize() {
        let mut project = Project::new(140.0);
        project.channels.push(ChannelData {
            name: "Kick".into(), note: 36, steps: [true; 16],
            muted: false, solo: false, mixer_track: 0, color: 0,
        });
        let data = ron::ser::to_string(&project).unwrap();
        let loaded: Project = ron::from_str(&data).unwrap();
        assert_eq!(loaded.channels.len(), 1);
        assert_eq!(loaded.channels[0].name, "Kick");
    }

    #[test]
    fn from_engine_roundtrip() {
        let rack = ChannelRack::new();
        let mixer = Mixer::<12, 2>::new();
        let patterns = PatternManager::new();
        let proj = Project::from_engine(&rack, &mixer, &patterns, 120.0);
        assert_eq!(proj.version, 2);
        assert_eq!(proj.tracks.len(), 12);
    }

    #[test]
    fn apply_mixer_restores_state() {
        let mut proj = Project::new(128.0);
        proj.tracks.push(TrackDef {
            name: "Test".into(), gain: 0.8, pan: -0.5,
            muted: true, solo: false, track_type: "audio".into(),
            plugin_index: None, midi_channel: None,
        });
        proj.sends.push(SendEntry { from_track: 0, to_track: 4, level: 0.5, pre_fader: true });
        proj.sidechains.push(SidechainEntry { target: 1, source: 0, level: 0.8 });

        let mut mixer = Mixer::<12, 2>::new();
        proj.apply_mixer(&mut mixer);
        assert!((mixer.gain(0) - 0.8).abs() < 0.01);
        assert!((mixer.pan(0) + 0.5).abs() < 0.01);
        assert!(mixer.is_muted(0));
        assert_eq!(mixer.sends_for(0).len(), 1);
        assert_eq!(mixer.sidechains_for(1).len(), 1);
    }
}
