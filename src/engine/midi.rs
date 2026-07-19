use midir::{Ignore, MidiInput, MidiInputConnection};
use parking_lot::Mutex;
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct NoteEvent {
    pub note: u8,
    pub velocity: u8,
    pub on: bool,
}

pub struct MidiRing {
    events: Arc<Mutex<Vec<NoteEvent>>>,
}

impl Default for MidiRing {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiRing {
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::with_capacity(64))),
        }
    }

    pub fn arc(&self) -> Arc<Mutex<Vec<NoteEvent>>> {
        self.events.clone()
    }
}

pub fn start_midi(ring: &MidiRing) -> Result<Vec<MidiInputConnection<()>>, Box<dyn std::error::Error>> {
    let mut connections = Vec::new();
    let events = ring.arc();

    // Get port count first
    let port_count = MidiInput::new("ascension-daw-probe")
        .map(|mi| mi.ports().len())
        .unwrap_or(0);

    if port_count == 0 {
        println!("MIDI: no input ports found");
        return Ok(connections);
    }

    for i in 0..port_count {
        let mut input = MidiInput::new(&format!("ascension-daw-midi-{i}"))?;
        input.ignore(Ignore::None);
        let ports = input.ports();

        if i >= ports.len() {
            break;
        }

        let name = input.port_name(&ports[i])?;
        println!("MIDI port {i}: {name}");

        let ev = events.clone();
        let conn = input.connect(
            &ports[i],
            &format!("in_{i}"),
            move |_timestamp, message, _| {
                if message.len() >= 3 {
                    let status = message[0];
                    let note = message[1];
                    let velocity = message[2];
                    let on = match status & 0xF0 {
                        0x90 => velocity > 0,
                        0x80 => false,
                        _ => return,
                    };
                    ev.lock().push(NoteEvent { note, velocity, on });
                }
            },
            (),
        )?;
        connections.push(conn);
    }

    println!("MIDI: listening on {} port(s)", connections.len());
    Ok(connections)
}
