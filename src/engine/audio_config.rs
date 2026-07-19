use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};

pub const COMMON_RATES: &[u32] = &[44100, 48000, 88200, 96000, 176400, 192000];
pub const COMMON_BUFFER_SIZES: &[u32] = &[32, 64, 128, 256, 512, 1024, 2048];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub input_channels: u16,
    pub output_channels: u16,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self { sample_rate: 48000, buffer_size: 128, input_channels: 0, output_channels: 2 }
    }
}

pub fn auto_configure() -> AudioConfig {
    let host = cpal::default_host();
    let device = host.default_output_device();
    let rate = device
        .and_then(|d| d.default_output_config().ok())
        .map(|c| c.sample_rate())
        .unwrap_or(48000);

    AudioConfig {
        sample_rate: rate,
        buffer_size: 128,
        input_channels: 0,
        output_channels: 2,
    }
}

pub fn latency_ms(buffer_size: u32, sample_rate: u32) -> f32 {
    buffer_size as f32 / sample_rate as f32 * 1000.0
}
