use libpulse_simple_sys as psimple;
use libpulse_sys as pulse;
use std::ffi::CString;
use std::ptr;

pub struct PulseOutput {
    pa: *mut psimple::pa_simple,
}

unsafe impl Send for PulseOutput {}

impl PulseOutput {
    pub fn new(sample_rate: u32, channels: u8, app_name: &str) -> Result<Self, String> {
        let ss = pulse::pa_sample_spec {
            format: pulse::PA_SAMPLE_S16LE,
            rate: sample_rate,
            channels,
        };
        let app = CString::new(app_name).map_err(|e| e.to_string())?;
        let stream_name = CString::new("playback").map_err(|e| e.to_string())?;
        let buf_attr = pulse::pa_buffer_attr {
            maxlength: sample_rate / 10,  // 100ms max buffer
            tlength: sample_rate / 200,   // 5ms target latency
            prebuf: sample_rate / 400,    // 2.5ms pre-buffering
            minreq: u32::MAX,
            fragsize: u32::MAX,
        };
        let pa = unsafe {
            psimple::pa_simple_new(
                ptr::null(), app.as_ptr(), pulse::PA_STREAM_PLAYBACK,
                ptr::null(), stream_name.as_ptr(), &ss,
                ptr::null(), &buf_attr, ptr::null_mut(),
            )
        };
        if pa.is_null() { return Err("pa_simple_new returned null".into()); }
        Ok(Self { pa })
    }

    /// Write f32 samples, converting to S16LE internally.
    pub fn write_f32(&self, data: &[f32]) -> Result<(), String> {
        let i16buf: Vec<i16> = data.iter().map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        let ret = unsafe {
            psimple::pa_simple_write(self.pa, i16buf.as_ptr() as *const _, i16buf.len() * 2, ptr::null_mut())
        };
        if ret < 0 { Err(format!("write error {ret}")) } else { Ok(()) }
    }
}

impl Drop for PulseOutput {
    fn drop(&mut self) {
        if !self.pa.is_null() { unsafe { psimple::pa_simple_free(self.pa); } }
    }
}
