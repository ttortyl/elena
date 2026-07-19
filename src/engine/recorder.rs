use crossbeam_channel::{bounded, Receiver, Sender};
use parking_lot::Mutex;
use std::sync::Arc;

/// Lock-free SPSC ring buffer for audio input.
/// Uses crossbeam-channel for the hot path (audio callback),
/// with a shared Vec<f32> for bulk reads by the engine.
pub struct Recorder {
    #[allow(dead_code)]
    tx: Sender<f32>,
    rx: Receiver<f32>,
    buffer: Arc<Mutex<Vec<f32>>>,
}

impl Recorder {
    /// How many unread samples are available in the ring buffer.
    pub fn available(&self) -> usize {
        self.rx.len()
    }

    /// Drain the ring buffer into the shared Vec.
    /// Returns the number of samples transferred.
    pub fn drain(&self) -> usize {
        let mut buf = self.buffer.lock();
        buf.clear();
        let mut count = 0;
        while let Ok(sample) = self.rx.try_recv() {
            buf.push(sample);
            count += 1;
        }
        count
    }

    /// Shared buffer for direct read access.
    pub fn buffer(&self) -> &Arc<Mutex<Vec<f32>>> {
        &self.buffer
    }
}

/// Start recording audio input from the given device.
///
/// Returns the live `cpal::Stream` and a shared buffer that the engine
/// can lock and read at any time. The audio callback pushes samples into
/// both a lock-free crossbeam ring buffer and the shared Vec.
pub fn start_recording(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
) -> (cpal::Stream, Arc<Mutex<Vec<f32>>>) {
    use cpal::traits::DeviceTrait;

    // ~341ms at 48kHz mono — large enough to avoid drops under load
    let (tx, _rx) = bounded::<f32>(16384);
    let buffer = Arc::new(Mutex::new(Vec::with_capacity(4096)));
    let buf = buffer.clone();

    let stream = device
        .build_input_stream(
            *config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                // Lock-free path: push to ring buffer
                for &sample in data {
                    let _ = tx.try_send(sample);
                }
                // Shared buffer for bulk reads
                buf.lock().extend_from_slice(data);
            },
            |err| eprintln!("recording error: {err}"),
            None,
        )
        .expect("failed to build input stream");

    (stream, buffer)
}
