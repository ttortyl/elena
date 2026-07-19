// VST3 plugin host — wraps vst3-host for simple loading and processing.
// Follows the same pattern as lv2_host.rs and clap_host.rs.

use std::path::Path;
use vst3_host::audio::AudioBuffers;
use vst3_host::plugin::Plugin;
use vst3_host::simple;

/// A loaded VST3 plugin instance.
pub struct Vst3Instance {
    plugin: Plugin,
    buffers: AudioBuffers,
    pub name: String,
    pub vendor: String,
    pub audio_inputs: u32,
    pub audio_outputs: u32,
}

impl Vst3Instance {
    /// Load a VST3 plugin from a .vst3 path.
    pub fn load(path: &Path, sample_rate: f64, block_size: usize) -> Result<Self, Box<dyn std::error::Error>> {
        let plugin = simple::load_plugin(path)?;
        let info = plugin.info();

        let name = info.name.clone().to_string();
        let vendor = info.vendor.clone().to_string();

        // Assume stereo I/O — query capabilities later
        let buffers = AudioBuffers::new(2, 2, block_size, sample_rate);

        Ok(Self {
            plugin, buffers, name, vendor,
            audio_inputs: 2,
            audio_outputs: 2,
        })
    }

    /// Start audio processing.
    pub fn start_processing(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.plugin.start_processing()?;
        Ok(())
    }

    /// Process stereo audio through the plugin.
    pub fn process_stereo(
        &mut self,
        input_l: &[f32],
        input_r: &[f32],
        output_l: &mut [f32],
        output_r: &mut [f32],
        frames: usize,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let n = frames.min(self.buffers.block_size);

        // Copy input into plugin buffers
        for i in 0..n {
            self.buffers.inputs[0][i] = input_l.get(i).copied().unwrap_or(0.0);
            self.buffers.inputs[1][i] = input_r.get(i).copied().unwrap_or(0.0);
        }

        self.plugin.process_audio(&mut self.buffers)?;

        // Copy output from plugin buffers
        for i in 0..n {
            output_l[i] = self.buffers.outputs[0][i];
            output_r[i] = self.buffers.outputs[1][i];
        }

        Ok(())
    }

    /// Stop processing.
    pub fn stop_processing(&mut self) {
        let _ = self.plugin.stop_processing();
    }

    /// Mute all audio outputs.
    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.buffers.clear();
        self.buffers.clear();
    }
}
