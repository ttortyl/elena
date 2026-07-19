// MIDI beat clock (24 PPQN) — slave sync and master clock generation.
//
// Slave mode: call `tick()` on each incoming 0xF8, `reset()` on 0xFA/0xFB,
// `stop()` on 0xFC.  Read `bpm()` for the derived tempo.
//
// Master mode: call `send_clock()` from the audio callback with the transport
// and a byte-sender closure.  It emits 0xFA/0xFB/0xFC on transport state
// edges and 0xF8 clock pulses at the transport tempo.

use std::time::Instant;

use crate::engine::transport::Transport;

/// 24 pulses per quarter note — the MIDI standard.
pub const PPQN: u32 = 24;

/// MIDI system real-time messages.
pub const MSG_CLOCK: u8 = 0xF8;
pub const MSG_START: u8 = 0xFA;
pub const MSG_CONTINUE: u8 = 0xFB;
pub const MSG_STOP: u8 = 0xFC;

/// Tracks MIDI beat clock state for both slave (receive) and master (send).
pub struct MidiClock {
    // ── Slave ──
    /// Total clock ticks received since the last reset.
    tick_count: u64,
    /// Wall-clock instant of the most recent tick.
    last_tick: Option<Instant>,
    /// Start of the current BPM measurement window.
    window_start: Option<Instant>,
    /// Ticks accumulated in the current measurement window.
    window_ticks: u32,
    /// BPM computed from incoming clock timing.
    current_bpm: f32,
    /// Whether the slave clock is running (start/continue received).
    running: bool,

    // ── Master ──
    /// Previous transport playing state, for edge detection.
    was_playing: bool,
    /// Wall-clock instant of the last outgoing clock pulse.
    last_clock_send: Option<Instant>,
    /// Cached tempo used for the current clock-interval calculation.
    cached_tempo: f32,
    /// Cached sample rate.
    cached_sr: f32,
    /// Interval between clock pulses, in seconds.
    clock_interval: f64,
    /// Fractional clock-pulse accumulator for sub-interval timing.
    clock_phase: f64,
}

impl Default for MidiClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiClock {
    pub fn new() -> Self {
        Self {
            tick_count: 0,
            last_tick: None,
            window_start: None,
            window_ticks: 0,
            current_bpm: 120.0,
            running: false,
            was_playing: false,
            last_clock_send: None,
            cached_tempo: 120.0,
            cached_sr: 48000.0,
            clock_interval: (60.0 / 120.0) / PPQN as f64,
            clock_phase: 0.0,
        }
    }

    // ── Slave (incoming clock) ──────────────────────────────────

    /// Call on each incoming MIDI clock message (0xF8).
    ///
    /// Updates the tick counter and re-computes BPM from the inter-tick
    /// interval.  BPM is averaged over a full quarter note (24 ticks).
    pub fn tick(&mut self) {
        let now = Instant::now();

        if self.window_start.is_none() {
            self.window_start = Some(now);
            self.window_ticks = 0;
        }

        self.tick_count = self.tick_count.wrapping_add(1);
        self.window_ticks += 1;
        self.last_tick = Some(now);
        self.running = true;

        // Re-compute BPM once per quarter note for a stable reading.
        if self.window_ticks >= PPQN {
            if let Some(start) = self.window_start {
                let elapsed = now.duration_since(start).as_secs_f64();
                if elapsed > 0.0 {
                    //   beats  = window_ticks / PPQN
                    //   BPM    = beats / minutes
                    //          = (window_ticks / PPQN) / (elapsed_sec / 60)
                    //          = (window_ticks * 60) / (PPQN * elapsed_sec)
                    self.current_bpm =
                        ((self.window_ticks as f64 * 60.0) / (PPQN as f64 * elapsed)) as f32;
                }
            }
            self.window_start = Some(now);
            self.window_ticks = 0;
        }
    }

    /// Call on MIDI start (0xFA) or continue (0xFB).
    ///
    /// Resets the tick counter and measurement window.  Subsequent
    /// `tick()` calls will ramp BPM from the first full quarter note.
    pub fn reset(&mut self) {
        self.tick_count = 0;
        self.last_tick = None;
        self.window_start = None;
        self.window_ticks = 0;
        self.running = true;
    }

    /// Call on MIDI stop (0xFC).
    pub fn stop(&mut self) {
        self.running = false;
    }

    /// Current BPM derived from incoming clock timing.
    ///
    /// Returns 120.0 (the default) until at least one full quarter note
    /// has been received.  The reading stabilises after ~24 ticks.
    pub fn bpm(&self) -> f32 {
        self.current_bpm
    }

    /// Whether the clock is currently running (start/continue received
    /// and no stop since).
    pub fn running(&self) -> bool {
        self.running
    }

    /// Total tick count since the last reset.  Wraps at `u64::MAX`.
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    // ── Master (outgoing clock) ─────────────────────────────────

    /// Generate MIDI clock / start / stop messages based on transport state.
    ///
    /// Call this from the audio callback or a timer thread.  On a
    /// `playing` edge the function emits a MIDI start; on a `!playing`
    /// edge it emits a stop.  While playing, clock pulses are emitted
    /// at 24 PPQN, paced by wall-clock time.
    ///
    /// The `sender` closure receives raw MIDI status bytes (`0xF8`,
    /// `0xFA`, `0xFC`).
    pub fn send_clock(&mut self, transport: &Transport, mut sender: impl FnMut(u8)) {
        let playing = transport.playing();

        // ── Transport-state edges ────────────────────────────
        if playing && !self.was_playing {
            sender(MSG_START);
            self.last_clock_send = Some(Instant::now());
            self.clock_phase = 0.0;
        } else if !playing && self.was_playing {
            sender(MSG_STOP);
        }
        self.was_playing = playing;

        if !playing {
            return;
        }

        // ── Recompute clock interval when tempo / sr change ──
        let tempo = transport.tempo();
        let sr = transport.sample_rate();
        if (tempo - self.cached_tempo).abs() > f32::EPSILON
            || (sr - self.cached_sr).abs() > f32::EPSILON
        {
            self.cached_tempo = tempo;
            self.cached_sr = sr;
            // One clock tick = 1/PPQN of a beat.
            // One beat at `tempo` BPM = 60/tempo seconds.
            // Interval = (60 / tempo) / PPQN  seconds.
            self.clock_interval = (60.0 / tempo as f64) / PPQN as f64;
        }

        // ── Emit clock pulses ────────────────────────────────
        let now = Instant::now();
        if let Some(last) = self.last_clock_send {
            let elapsed = now.duration_since(last).as_secs_f64();
            self.clock_phase += elapsed;

            while self.clock_phase >= self.clock_interval && self.clock_interval > 0.0 {
                sender(MSG_CLOCK);
                self.clock_phase -= self.clock_interval;
            }
        }
        self.last_clock_send = Some(now);
    }
}

// ── Tests ─────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// A single tick shouldn't crash, but BPM stays at default until a
    /// full window accumulates.
    #[test]
    fn bpm_default_until_full_window() {
        let mut mc = MidiClock::new();
        assert!((mc.bpm() - 120.0).abs() < 0.01);
        assert!(!mc.running());

        // One tick — not enough to compute BPM.
        mc.tick();
        assert!(mc.running());
        assert!((mc.bpm() - 120.0).abs() < 0.01);
    }

    /// After 24 ticks the BPM should be computed from the elapsed time.
    #[test]
    fn bpm_computed_after_window() {
        let mut mc = MidiClock::new();

        // Simulate 24 ticks at ~120 BPM → one tick every ~20.83 ms.
        // We can't control the clock, so just verify the method doesn't
        // panic and bpm eventually updates when ticks arrive fast enough.
        for _ in 0..24 {
            mc.tick();
            // Spin a tiny bit so ticks are not all at the same Instant.
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        // After 24 ticks we should have a computed BPM (very fast tempo
        // since ticks came rapidly).
        let bpm = mc.bpm();
        assert!(bpm > 120.0, "expected BPM > 120 (fast ticks), got {bpm}");
    }

    /// reset() clears the tick counter and running state.
    #[test]
    fn reset_clears_state() {
        let mut mc = MidiClock::new();
        mc.tick();
        mc.tick();
        assert!(mc.running());
        assert_eq!(mc.tick_count(), 2);

        mc.reset();
        assert!(mc.running());
        assert_eq!(mc.tick_count(), 0);
    }

    /// stop() sets running to false without clearing the counter.
    #[test]
    fn stop_pauses_clock() {
        let mut mc = MidiClock::new();
        mc.tick();
        assert!(mc.running());

        mc.stop();
        assert!(!mc.running());
        // tick_count is preserved across stop.
        assert_eq!(mc.tick_count(), 1);
    }

    /// reset → tick → stop → reset sequence.
    #[test]
    fn lifecycle_start_stop_reset() {
        let mut mc = MidiClock::new();
        assert!(!mc.running());

        mc.reset();
        assert!(mc.running());
        assert_eq!(mc.tick_count(), 0);

        for _ in 0..12 {
            mc.tick();
        }
        assert_eq!(mc.tick_count(), 12);

        mc.stop();
        assert!(!mc.running());
        assert_eq!(mc.tick_count(), 12); // preserved

        mc.reset();
        assert!(mc.running());
        assert_eq!(mc.tick_count(), 0);
    }

    /// send_clock emits START on playing edge and STOP on stop edge.
    #[test]
    fn send_clock_start_stop_edges() {
        let mut mc = MidiClock::new();
        let mut events: Vec<u8> = Vec::new();

        let sr = 48000.0;
        let mut t = Transport::new(sr);

        // Initially stopped — no messages.
        mc.send_clock(&t, |b| events.push(b));
        assert!(events.is_empty());

        // Transition to playing → START.
        t.play();
        mc.send_clock(&t, |b| events.push(b));
        assert_eq!(events, &[MSG_START]);
        events.clear();

        // Second call while still playing — no edge, just clock pulses.
        // (Clock pulses may or may not fire depending on wall-clock
        // timing, so we only assert no START/STOP here.)
        mc.send_clock(&t, |b| events.push(b));
        assert!(!events.contains(&MSG_START));
        assert!(!events.contains(&MSG_STOP));
        events.clear();

        // Transition to stopped → STOP.
        t.stop();
        mc.send_clock(&t, |b| events.push(b));
        assert_eq!(events, &[MSG_STOP]);
    }

    /// send_clock emits clock pulses at roughly the right rate when
    /// called repeatedly while playing.
    #[test]
    fn send_clock_emits_pulses() {
        let mut mc = MidiClock::new();
        let sr = 48000.0;
        let mut t = Transport::new(sr);
        t.play();

        // Call send_clock repeatedly over a short interval.
        // At 120 BPM, 24 PPQN → one pulse every ~20.83 ms.
        // We should get at least 1-2 pulses in 50 ms.
        let mut total_pulses: u32 = 0;
        let start = Instant::now();
        while start.elapsed().as_millis() < 60 {
            mc.send_clock(&t, |b| {
                if b == MSG_CLOCK {
                    total_pulses += 1;
                }
            });
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        // At 120 BPM we expect ~3 pulses in 60 ms.
        // Be generous: allow 1–6 (accounts for timing jitter in CI).
        assert!(
            total_pulses >= 1 && total_pulses <= 6,
            "expected 1–6 clock pulses in 60 ms at 120 BPM, got {total_pulses}"
        );
    }

    /// tick_count wraps correctly.
    #[test]
    fn tick_count_wraps() {
        let mut mc = MidiClock::new();
        // Directly set near u64::MAX to test wrapping.
        mc.tick_count = u64::MAX - 1;
        mc.tick(); // u64::MAX
        mc.tick(); // 0 (wrapping_add)
        assert_eq!(mc.tick_count(), 0);
    }

    /// default() matches new().
    #[test]
    fn default_equals_new() {
        let a = MidiClock::new();
        let b = MidiClock::default();
        assert!((a.bpm() - b.bpm()).abs() < 0.01);
        assert_eq!(a.running(), b.running());
        assert_eq!(a.tick_count(), b.tick_count());
    }
}
