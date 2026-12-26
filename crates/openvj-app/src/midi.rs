//! MIDI input: listens on every MIDI input port and queues raw messages for the frame loop.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use midir::{Ignore, MidiInput, MidiInputConnection};

const CLIENT: &str = "openVJ";

/// A raw MIDI message, the index of the port it came from, and when it arrived.
type Incoming = (usize, Instant, Vec<u8>);

pub struct MidiPorts {
    /// Open connections, by port name. Dropping one closes the port.
    conns: Vec<(String, MidiInputConnection<()>)>,
    rx: Receiver<Incoming>,
}

/// Names of the MIDI input ports on this machine, or `None` if the system has no MIDI
/// service (such as Linux without the ALSA sequencer).
pub fn port_names() -> Option<Vec<String>> {
    let input = MidiInput::new(CLIENT).ok()?;
    Some(input.ports().iter().filter_map(|p| input.port_name(p).ok()).collect())
}

impl MidiPorts {
    /// Connects to every input port. Ports that fail to open are skipped and listed in the
    /// returned errors.
    pub fn open_all() -> (Self, Vec<String>) {
        let (tx, rx) = mpsc::channel();
        let mut conns = Vec::new();
        let mut errors = Vec::new();
        let count = MidiInput::new(CLIENT).map(|i| i.port_count()).unwrap_or(0);
        for i in 0..count {
            match connect(i, conns.len(), tx.clone()) {
                Ok(c) => conns.push(c),
                Err(e) => errors.push(e),
            }
        }
        (Self { conns, rx }, errors)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.conns.iter().map(|(n, _)| n.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.conns.is_empty()
    }

    /// Messages received since the last call, with the name of their port and the moment they
    /// arrived (MIDI clock is timed from it, not from the frame that reads it).
    pub fn drain(&self) -> Vec<(&str, Instant, Vec<u8>)> {
        self.rx.try_iter().filter_map(|(port, at, msg)| Some((self.conns.get(port)?.0.as_str(), at, msg))).collect()
    }
}

/// Opens port `index` (in the system's list); messages are tagged with `slot`.
fn connect(index: usize, slot: usize, tx: Sender<Incoming>) -> Result<(String, MidiInputConnection<()>), String> {
    // midir needs one MidiInput per connection.
    let mut input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    // Keep timing messages: MIDI clock, Start, Continue and Stop drive the tempo.
    input.ignore(Ignore::SysexAndActiveSense);
    let port = input.ports().into_iter().nth(index).ok_or("port went away")?;
    let name = input.port_name(&port).unwrap_or_else(|_| format!("MIDI port {}", index + 1));
    let conn = input
        .connect(&port, "openvj-in", move |_, msg, _| drop(tx.send((slot, Instant::now(), msg.to_vec()))), ())
        .map_err(|e| format!("{name}: {e}"))?;
    Ok((name, conn))
}

/// MIDI outputs for feedback: one per controller that is also an input, so lights, LED
/// rings and motor faders can show openVJ's state.
pub struct MidiOuts {
    conns: Vec<Out>,
}

struct Out {
    /// The name of the input port this output belongs to.
    input: String,
    conn: midir::MidiOutputConnection,
    /// What each control was last sent, so only changes go out.
    sent: std::collections::HashMap<openvj_core::MidiControl, u8>,
}

impl MidiOuts {
    /// Opens the output of every controller in `inputs` (matched by name, since a
    /// controller's input and output ports share it). Outputs that fail to open are skipped.
    pub fn open_for(inputs: &[String]) -> Self {
        let mut conns = Vec::new();
        let Ok(probe) = midir::MidiOutput::new(CLIENT) else { return Self { conns } };
        let names: Vec<String> = probe.ports().iter().filter_map(|p| probe.port_name(p).ok()).collect();
        for input in inputs {
            let Some(index) = names.iter().position(|n| openvj_core::same_device(n, input)) else { continue };
            let Ok(out) = midir::MidiOutput::new(CLIENT) else { continue };
            let Some(port) = out.ports().into_iter().nth(index) else { continue };
            match out.connect(&port, "openvj-out") {
                Ok(conn) => conns.push(Out { input: input.clone(), conn, sent: Default::default() }),
                Err(e) => eprintln!("midi out {input}: {e}"),
            }
        }
        Self { conns }
    }

    pub fn is_empty(&self) -> bool {
        self.conns.is_empty()
    }

    /// Sends each controller the messages `wanted(input port name)` returns that differ
    /// from what it was last sent.
    pub fn send_changes(&mut self, mut wanted: impl FnMut(&str) -> Vec<openvj_core::midi_out::Feedback>) {
        for out in &mut self.conns {
            for f in wanted(&out.input) {
                if out.sent.get(&f.control) == Some(&f.value) {
                    continue;
                }
                if out.conn.send(&f.bytes()).is_ok() {
                    out.sent.insert(f.control, f.value);
                }
            }
        }
    }

    /// Forgets what a control on `input` was sent, so it is sent again: the controller
    /// may have changed its own light when the control was pressed.
    pub fn touched(&mut self, input: &str, control: openvj_core::MidiControl) {
        for out in self.conns.iter_mut().filter(|o| o.input == input) {
            out.sent.remove(&control);
        }
    }

    /// Sends everything again (after the mappings were replaced).
    pub fn resend(&mut self) {
        for out in &mut self.conns {
            out.sent.clear();
        }
    }
}
