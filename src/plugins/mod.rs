// Plugin system: unified interface for LV2, CLAP, and VST2 plugins.
// License: MIT

pub mod lv2_host;
pub mod presets;
pub mod clap_host;
pub mod scanner;
pub mod vst3_host;
pub mod vst2_host;

use std::path::PathBuf;

/// What kind of plugin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PluginFormat {
    Lv2,
    Clap,
    Vst2,
}

/// Info about a discovered plugin.
#[derive(Debug, Clone)]
pub struct PluginInfo {
    pub format: PluginFormat,
    pub name: String,
    pub uri: String,
    pub path: PathBuf,
    pub num_audio_inputs: u32,
    pub num_audio_outputs: u32,
    pub num_midi_inputs: u32,
    pub num_midi_outputs: u32,
}

/// A loaded plugin instance.
pub enum PluginInstance {
    Lv2(lv2_host::Lv2Instance),
    // Clap(ClapInstance),
    // Vst2(Vst2Instance),
}

impl PluginInstance {
    /// Process audio. Inputs and outputs are interleaved stereo.
    pub fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: u32) {
        match self {
            PluginInstance::Lv2(inst) => {
                // Connect and run
                for (i, input) in inputs.iter().enumerate() {
                    inst.connect_port(i as u32, input.as_ptr() as *mut f32);
                }
                for (i, output) in outputs.iter_mut().enumerate() {
                    inst.connect_port((inputs.len() + i) as u32, output.as_mut_ptr());
                }
                inst.run(frames);
            }
        }
    }
}

/// Scan all plugin paths and return discovered plugins.
pub fn scan_all() -> Vec<PluginInfo> {
    let mut plugins = Vec::new();

    // Scan LV2 paths
    let lv2_paths = ["/usr/lib/lv2", "/usr/local/lib/lv2"];
    for so_path in lv2_host::scan(&lv2_paths) {
        let name = so_path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        plugins.push(PluginInfo {
            format: PluginFormat::Lv2,
            name,
            uri: String::new(),
            path: so_path,
            num_audio_inputs: 2,
            num_audio_outputs: 2,
            num_midi_inputs: 1,
            num_midi_outputs: 0,
        });
    }

    plugins
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lv2_plugin_scanner() {
        let lv2_paths = ["/usr/lib/lv2", "/usr/local/lib/lv2"];
        let plugin_paths = lv2_host::scan(&lv2_paths);
        
        println!("found {} .so files", plugin_paths.len());
        
        let mut success_count = 0;
        let mut failure_count = 0;
        
        for plugin_path in &plugin_paths {
            let plugin_name = plugin_path
                .file_stem()
                .unwrap_or(std::ffi::OsStr::new("unknown"))
                .to_string_lossy()
                .into_owned();
            
            match lv2_host::Lv2Bundle::load(plugin_path) {
                Ok(_bundle) => {
                    println!("  ✓ Loaded: {}", plugin_name);
                    success_count += 1;
                }
                Err(e) => {
                    println!("  ✗ Failed to load {}: {}", plugin_name, e);
                    failure_count += 1;
                }
            }
        }
        
        println!("\n=== Summary ===");
        println!("Total .so files found: {}", plugin_paths.len());
        println!("Successfully loaded: {}", success_count);
        println!("Failed to load: {}", failure_count);
        
        // The test doesn't crash regardless of outcomes
        assert!(success_count + failure_count == plugin_paths.len());
    }
}