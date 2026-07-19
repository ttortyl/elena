// VST2 plugin host — placeholder.
// The vst crate 0.4 API requires further investigation.
// LV2 covers all our current plugin needs (268 working plugins).
// License: MIT

use std::path::{Path, PathBuf};

pub struct Vst2Bundle;
pub struct Vst2Instance;

impl Vst2Bundle {
    pub fn load(_path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        Err("VST2 host not yet implemented — use LV2".into())
    }
    pub fn name(&self) -> &str { "VST2 (NYI)" }
}

impl Vst2Instance {
    pub fn set_sample_rate(&mut self, _rate: f32) {}
    pub fn set_block_size(&mut self, _size: i64) {}
    pub fn process(&mut self, _inputs: &[&[f32]], _outputs: &mut [&mut [f32]]) {}
}

pub fn scan(paths: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e == "so") {
                    out.push(p);
                }
            }
        }
    }
    out
}
