use libloading::{Library, Symbol};
use lv2_raw::core::*;
use std::ffi::CStr;
use std::os::raw::{c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Lv2DescriptorFn = unsafe extern "C" fn(index: u32) -> *const LV2Descriptor;

/// A loaded LV2 plugin bundle (shared library + descriptor).
pub struct Lv2Bundle {
    _lib: Arc<Library>,
    desc_ptr: *const LV2Descriptor,
    uri: String,
    name: String,
}

/// A running instance of an LV2 plugin.
pub struct Lv2Instance {
    _bundle: Arc<Library>,
    desc: &'static LV2Descriptor,
    handle: LV2Handle,
}

impl Lv2Bundle {
    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        unsafe {
            let lib = Arc::new(Library::new(path)?);
            let descriptor_fn: Symbol<Lv2DescriptorFn> = lib.get(b"lv2_descriptor")?;
            let desc_ptr = descriptor_fn(0);
            if desc_ptr.is_null() {
                return Err("lv2_descriptor(0) returned null".into());
            }

            let desc = &*desc_ptr;
            let uri = CStr::from_ptr(desc.uri).to_string_lossy().into_owned();
            let name = uri.rsplit('/').next().unwrap_or(&uri).to_string();

            Ok(Self { _lib: lib, desc_ptr, uri, name })
        }
    }

    pub fn uri(&self) -> &str { &self.uri }
    pub fn name(&self) -> &str { &self.name }

    #[allow(clippy::manual_c_str_literals)]
    pub fn instantiate(&self, sample_rate: f64) -> Result<Lv2Instance, Box<dyn std::error::Error>> {
        unsafe {
            let desc = &*self.desc_ptr;
            let features: [LV2Feature; 1] = [LV2Feature {
                uri: b"http://lv2plug.in/ns/lv2core#isLive\0".as_ptr() as *const c_char,
                data: std::ptr::null_mut(),
            }];
            let feature_ptrs = [&features[0] as *const LV2Feature, std::ptr::null()];

            let handle = (desc.instantiate)(
                self.desc_ptr, sample_rate, std::ptr::null(), feature_ptrs.as_ptr(),
            );
            if handle.is_null() {
                return Err("instantiate returned null".into());
            }

            Ok(Lv2Instance {
                _bundle: self._lib.clone(),
                desc: &*self.desc_ptr,
                handle,
            })
        }
    }
}

impl Lv2Instance {
    pub fn connect_port(&mut self, port: u32, buffer: *mut f32) {
        (self.desc.connect_port)(self.handle, port, buffer as *mut c_void);
    }

    pub fn run(&mut self, frames: u32) {
        (self.desc.run)(self.handle, frames);
    }

    pub fn activate(&mut self) {
        if let Some(f) = self.desc.activate { f(self.handle); }
    }

    pub fn deactivate(&mut self) {
        if let Some(f) = self.desc.deactivate { f(self.handle); }
    }
}

impl Drop for Lv2Instance {
    fn drop(&mut self) {
        (self.desc.cleanup)(self.handle);
    }
}

/// Scan LV2 paths for plugin .so files.
pub fn scan(paths: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        let dir = Path::new(path);
        if !dir.is_dir() { continue; }
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.extension().is_some_and(|e| e == "lv2")
                    && let Ok(files) = std::fs::read_dir(&p) {
                        for f in files.flatten() {
                            let fp = f.path();
                            if fp.extension().is_some_and(|e| e == "so") {
                                out.push(fp);
                            }
                        }
                    }
            }
        }
    }
    out
}
