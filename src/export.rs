// Offline audio rendering: bounce mixer output to WAV.
use crate::engine::graph::AudioNode;
use crate::engine::Engine;
use hound::{SampleFormat, WavSpec, WavWriter};

/// Render the engine's transport+mixer output to a 32-bit float stereo WAV file.
pub fn render_to_wav(
    engine: &Engine,
    path: &str,
    duration_secs: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    let sample_rate = {
        let t = engine.transport().lock();
        t.sample_rate()
    };
    const CHANNELS: usize = 2;

    let total_frames = (duration_secs * sample_rate) as usize;
    let spec = WavSpec {
        channels: CHANNELS as u16,
        sample_rate: sample_rate as u32,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };

    let mut writer = WavWriter::create(path, spec)?;
    let mut output = vec![0.0f32; total_frames * CHANNELS];
    let chunk_size: usize = 128;
    let mut edge_data = vec![0.0f32; 256];
    let mut metro_out = vec![0.0f32; 256];

    let mut t = engine.transport().lock();
    t.play();
    drop(t);

    let mut last_beat: u64 = 0;

    for chunk_start in (0..total_frames).step_by(chunk_size) {
        let frames = chunk_size.min(total_frames - chunk_start);

        // Phase 1: snapshot transport
        let (_playing, beat, metro_enabled, midi_events) = {
            let mut t = engine.transport().lock();
            let evs = t.drain_midi();
            (t.playing(), t.beat(), t.metronome_enabled(), evs)
        };

        // Phase 2: metronome
        if beat != last_beat && metro_enabled {
            engine.metro_node().lock().trigger();
        }
        last_beat = beat;

        // Phase 3: dispatch MIDI + process graph
        {
            let mut g = engine.graph().lock();
            for &(n, v, on) in &midi_events {
                for ni in 0..g.node_count() {
                    if let Some(node) = g.node_mut(ni) { node.handle_midi(n, v, on); }
                }
            }
            g.process(frames, &[]);
        }

        // Phase 4: read edges + metronome + mix
        {
            let mut m = engine.mixer().lock();
            m.clear(frames);

            let g = engine.graph().lock();
            for ci in 0..7 {
                g.read_edge(ci, &mut edge_data, frames);
                let track_buf = m.track_buffer(ci);
                for f in 0..frames {
                    track_buf[f][0] += edge_data[f];
                    track_buf[f][1] += edge_data[f];
                }
            }
            drop(g);

            {
                let mut metro = engine.metro_node().lock();
                metro_out[..frames].fill(0.0);
                metro.process(&[], &mut [&mut metro_out[..frames]], frames);
                let track_buf = m.track_buffer(7);
                for f in 0..frames {
                    track_buf[f][0] += metro_out[f];
                    track_buf[f][1] += metro_out[f];
                }
            }

            let offset = chunk_start * CHANNELS;
            let end = offset + frames * CHANNELS;
            m.mix_to(&mut output[offset..end], frames);
            m.compute_peaks(frames);
        }

        // Phase 5: advance
        engine.transport().lock().advance(frames);
    }

    engine.transport().lock().stop();

    for &sample in &output {
        writer.write_sample(sample)?;
    }
    writer.finalize()?;

    println!("Exported {} frames ({:.1}s, {} kHz) to {path}", total_frames, duration_secs, sample_rate as u32);
    Ok(())
}
