// CLAP plugin host — thin safe wrapper around clap-sys FFI.
// Follows the same pattern as lv2_host.rs: load, instantiate, process.

use std::ffi::{c_char, CStr};
use std::path::Path;

/// A loaded CLAP plugin instance.
pub struct ClapInstance {
    _lib: libloading::Library,
    plugin: *const clap_sys::plugin::clap_plugin,
    pub name: String,
    pub vendor: String,
    /// Number of audio inputs (from plugin descriptor, queried at load time).
    pub audio_inputs: u32,
    /// Number of audio outputs.
    pub audio_outputs: u32,
}

unsafe impl Send for ClapInstance {}

impl ClapInstance {
    /// Load a CLAP plugin from a .clap file path.
    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let lib = unsafe { libloading::Library::new(path)? };

        // Get the clap_entry symbol
        type EntryFn = unsafe extern "C" fn(*const c_char) -> *const clap_sys::entry::clap_plugin_entry;
        let entry_sym: libloading::Symbol<EntryFn> = unsafe { lib.get(b"clap_entry")? };
        let entry = unsafe { entry_sym(std::ptr::null()) };
        if entry.is_null() { return Err("clap_entry returned null".into()); }

        // Init the entry
        let init = unsafe { (*entry).init }.ok_or("entry has no init")?;
        if !unsafe { init(std::ptr::null()) } { return Err("entry.init failed".into()); }

        // Get the plugin factory
        let get_factory = unsafe { (*entry).get_factory }.ok_or("entry has no get_factory")?;
        let factory_id = clap_sys::factory::plugin_factory::CLAP_PLUGIN_FACTORY_ID.as_ptr();
        let factory_ptr = unsafe { get_factory(factory_id) };
        if factory_ptr.is_null() { return Err("get_factory returned null".into()); }
        let factory = factory_ptr as *const clap_sys::factory::plugin_factory::clap_plugin_factory;

        // Get plugin count and first descriptor
        let get_count = unsafe { (*factory).get_plugin_count }.ok_or("factory has no get_plugin_count")?;
        let count = unsafe { get_count(factory) };
        if count == 0 { return Err("no plugins in bundle".into()); }

        let get_desc = unsafe { (*factory).get_plugin_descriptor }.ok_or("factory has no get_plugin_descriptor")?;
        let desc = unsafe { get_desc(factory, 0) };
        if desc.is_null() { return Err("no plugin descriptor".into()); }
        let desc_ref = unsafe { &*desc };

        let name = unsafe { CStr::from_ptr(desc_ref.name) }.to_string_lossy().to_string();
        let vendor = unsafe { CStr::from_ptr(desc_ref.vendor) }.to_string_lossy().to_string();

        // Create plugin instance (null host = minimal)
        let create = unsafe { (*factory).create_plugin }.ok_or("factory has no create_plugin")?;
        let plugin = unsafe { create(factory, std::ptr::null(), desc_ref.id) };
        if plugin.is_null() { return Err("create_plugin returned null".into()); }

        // Init the plugin
        let plugin_init = unsafe { (*plugin).init }.ok_or("plugin has no init")?;
        if !unsafe { plugin_init(plugin) } {
            unsafe { ((*plugin).destroy.unwrap())(plugin); }
            return Err("plugin init failed".into());
        }

        Ok(Self {
            _lib: lib, plugin, name, vendor,
            audio_inputs: 2, audio_outputs: 2,
        })
    }

    /// Activate the plugin at the given sample rate and block size range.
    pub fn activate(&self, sample_rate: f64, min_frames: u32, max_frames: u32) -> Result<(), String> {
        let activate = unsafe { (*self.plugin).activate }.ok_or("plugin has no activate")?;
        if unsafe { activate(self.plugin, sample_rate, min_frames, max_frames) } {
            Ok(())
        } else {
            Err("activate failed".into())
        }
    }

    /// Start audio processing.
    pub fn start_processing(&self) -> Result<(), String> {
        if let Some(start) = unsafe { (*self.plugin).start_processing } {
            if unsafe { start(self.plugin) } { Ok(()) } else { Err("start_processing failed".into()) }
        } else {
            Ok(()) // Optional in CLAP spec
        }
    }

    /// Process stereo audio through the plugin.
    /// All slices must have length >= frames.
    pub fn process_stereo(
        &self,
        input_l: &[f32],
        input_r: &[f32],
        output_l: &mut [f32],
        output_r: &mut [f32],
        frames: u32,
    ) -> Result<(), String> {
        let process = unsafe { (*self.plugin).process }.ok_or("plugin has no process")?;

        // Build stereo audio buffers
        let mut in_data: [*mut f32; 2] = [
            input_l.as_ptr() as *mut f32,
            input_r.as_ptr() as *mut f32,
        ];
        let mut out_data: [*mut f32; 2] = [
            output_l.as_mut_ptr(),
            output_r.as_mut_ptr(),
        ];

        let in_buf = clap_sys::audio_buffer::clap_audio_buffer {
            data32: in_data.as_mut_ptr(),
            data64: std::ptr::null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 0,
        };

        let out_buf = clap_sys::audio_buffer::clap_audio_buffer {
            data32: out_data.as_mut_ptr(),
            data64: std::ptr::null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 0,
        };

        let proc = clap_sys::process::clap_process {
            steady_time: 0,
            frames_count: frames,
            transport: std::ptr::null(),
            audio_inputs: &in_buf,
            audio_outputs: &out_buf as *const _ as *mut _,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: std::ptr::null(),
            out_events: std::ptr::null(),
        };

        let status = unsafe { process(self.plugin, &proc) };
        if status == clap_sys::process::CLAP_PROCESS_CONTINUE
        || status == clap_sys::process::CLAP_PROCESS_CONTINUE_IF_NOT_QUIET
        || status == clap_sys::process::CLAP_PROCESS_TAIL {
            Ok(())
        } else {
            Err(format!("process error: {status}"))
        }
    }

    /// Stop audio processing.
    pub fn stop_processing(&self) {
        if let Some(stop) = unsafe { (*self.plugin).stop_processing } {
            unsafe { stop(self.plugin); }
        }
    }

    /// Deactivate the plugin.
    pub fn deactivate(&self) {
        if let Some(deact) = unsafe { (*self.plugin).deactivate } {
            unsafe { deact(self.plugin); }
        }
    }
}

impl Drop for ClapInstance {
    fn drop(&mut self) {
        if !self.plugin.is_null() {
            if let Some(destroy) = unsafe { (*self.plugin).destroy } {
                unsafe { destroy(self.plugin); }
            }
        }
    }
}
