// Plugin preset save/load system.
// License: MIT

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;

/// A plugin preset: named parameter snapshot keyed to a plugin URI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub plugin_uri: String,
    /// (port_index, value) pairs.
    pub parameters: Vec<(u32, f32)>,
}

/// Serialize a preset to a `.ron` file at `path`.
pub fn save_preset(p: &Preset, path: &str) -> Result<()> {
    let encoded = ron::ser::to_string_pretty(p, ron::ser::PrettyConfig::default())?;
    fs::write(path, encoded)?;
    Ok(())
}

/// Load a preset from a `.ron` file at `path`.
pub fn load_preset(path: &str) -> Result<Preset> {
    let data = fs::read_to_string(path)?;
    let preset = ron::from_str(&data)?;
    Ok(preset)
}
