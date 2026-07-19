// PluginRack: unified plugin container for LV2, CLAP, and VST3 plugins.

use crate::engine::graph::AudioNode;
use crate::plugins::clap_host::ClapInstance;
use crate::plugins::lv2_host::{Lv2Bundle, Lv2Instance};
use parking_lot::Mutex;
use std::sync::Arc;

pub enum RackSlot {
    Empty,
    Lv2 { bundle: Arc<Lv2Bundle>, instance: Lv2Instance, input_buf: Vec<f32>, output_buf: Vec<f32> },
    Clap { instance: ClapInstance, input_buf: Vec<f32>, output_buf: Vec<f32> },
}

pub struct PluginRack { slots: Vec<RackSlot>, sample_rate: f64 }

unsafe impl Send for PluginRack {}
unsafe impl Sync for PluginRack {}

impl PluginRack {
    pub fn new(sample_rate: f64, max_slots: usize) -> Self {
        Self { slots: (0..max_slots).map(|_| RackSlot::Empty).collect(), sample_rate }
    }

    pub fn load_lv2(&mut self, path: &std::path::Path) -> Result<usize, Box<dyn std::error::Error>> {
        let bundle = Arc::new(Lv2Bundle::load(path)?);
        let mut instance = bundle.instantiate(self.sample_rate)?;
        instance.activate();
        let buf_size = 256;
        let input_buf = vec![0.0f32; buf_size * 2];
        let output_buf = vec![0.0f32; buf_size * 2];
        instance.connect_port(0, input_buf.as_ptr() as *mut f32);
        instance.connect_port(1, input_buf.as_ptr().wrapping_add(1) as *mut f32);
        instance.connect_port(2, output_buf.as_ptr() as *mut f32);
        instance.connect_port(3, output_buf.as_ptr().wrapping_add(1) as *mut f32);
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if matches!(slot, RackSlot::Empty) {
                *slot = RackSlot::Lv2 { bundle, instance, input_buf, output_buf };
                return Ok(i);
            }
        }
        Err("no free plugin slots".into())
    }

    pub fn load_clap(&mut self, path: &std::path::Path) -> Result<usize, Box<dyn std::error::Error>> {
        let instance = ClapInstance::load(path)?;
        instance.activate(self.sample_rate, 32, 256)?;
        instance.start_processing()?;
        let buf_size = 256;
        let input_buf = vec![0.0f32; buf_size * 2];
        let output_buf = vec![0.0f32; buf_size * 2];
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if matches!(slot, RackSlot::Empty) {
                *slot = RackSlot::Clap { instance, input_buf, output_buf };
                return Ok(i);
            }
        }
        Err("no free plugin slots".into())
    }

    pub fn process(&mut self, slot_idx: usize, input: &[f32], frames: usize) -> Option<&[f32]> {
        match &mut self.slots[slot_idx] {
            RackSlot::Lv2 { instance, input_buf, output_buf, .. } => {
                for (i, s) in input.iter().enumerate().take(frames.min(input_buf.len())) { input_buf[i] = *s; }
                instance.run(frames as u32);
                Some(&output_buf[..frames])
            }
            RackSlot::Clap { instance, input_buf, output_buf } => {
                let n = frames.min(input_buf.len() / 2);
                for i in 0..n {
                    input_buf[i * 2] = input.get(i).copied().unwrap_or(0.0);
                    input_buf[i * 2 + 1] = input.get(i).copied().unwrap_or(0.0);
                }
                let (out_l, out_r) = output_buf.split_at_mut(n);
                let _ = instance.process_stereo(&input_buf[..n], &input_buf[n..n*2], out_l, out_r, n as u32);
                Some(&output_buf[..n])
            }
            _ => None,
        }
    }

    pub fn slot_count(&self) -> usize { self.slots.len() }
    pub fn unload(&mut self, slot_idx: usize) { if slot_idx < self.slots.len() { self.slots[slot_idx] = RackSlot::Empty; } }
}

// ── PluginSlotNode ───────────────────────────────────────────────

pub struct PluginSlotNode { rack: Arc<Mutex<PluginRack>>, slot: usize }
impl PluginSlotNode { pub fn new(rack: Arc<Mutex<PluginRack>>, slot: usize) -> Self { Self { rack, slot } } }

impl AudioNode for PluginSlotNode {
    fn name(&self) -> &str { "plugin" }
    fn num_inputs(&self) -> usize { 1 }
    fn num_outputs(&self) -> usize { 1 }
    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], frames: usize) {
        let input = if inputs.is_empty() { return; } else { inputs[0] };
        let out = &mut outputs[0];
        let mut rack = self.rack.lock();
        if let Some(plugin_out) = rack.process(self.slot, input, frames) {
            out[..frames].copy_from_slice(&plugin_out[..frames]);
        } else {
            out[..frames].copy_from_slice(&input[..frames]);
        }
    }
}
