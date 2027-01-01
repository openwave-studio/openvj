# Proposal

## Why

One thread runs both the interface and the show. A 16 ms timer on the interface thread updates the inputs, renders the composition, updates the interface, then Slint draws the main window and the output windows on that same thread. So the output can only be as steady as the interface is fast.

Measured on the maintainer's Mac (M1 Pro, 2027-01-01, two recordings of 164 s and 128 s with the frame recorder from PR #55):

- The show work (inputs and rendering) takes 0.7 ms per frame, 1.5 ms at the 99th percentile.
- Drawing the main window takes 12 to 14 ms per frame, most of a 60 fps frame. The app averaged 52 to 56 fps, not 60.
- 3% and 8% of frames were late (over 25 ms). Of 829 late frames, 826 were held up by the interface or the event loop and 3 by the visuals.
- Interface stalls of 135 to 145 ms each froze the output for that long.

The output needs a fraction of a frame and is waiting behind work that is 15 times heavier. The maintainer also wants room for heavier rendering and AI-driven visuals later (2027-01-01), which makes an output that is independent of the interface more important.

## What Changes

- A **show thread** owns the engine and everything that makes the picture move: the clock and tempo, clip playback, video and live-input frames, audio analysis, parameter modulation, MIDI, OSC, key-triggered actions that reach it, output mapping and Syphon.
- The **output windows** are presented by the show thread, synced to their display's refresh rate (60 Hz, or more where the display offers it). They no longer wait for the main window.
- The **interface thread** keeps the main window, the library, dialogs, undo and files. It sends edits to the show thread as messages and shows a copy of the show's state. Preview, output monitor and thumbnails stay GPU textures that the interface samples.
- A stalled interface (a file dialog, a big library reload, a slow redraw) no longer stops or slows the output, and MIDI and OSC triggers keep working during it.
- The frame recorder reports the show thread and the interface separately.

It lands in two stages, each its own PR (see design.md):

1. Rendering and presenting move to the show thread. The interface still computes playback and sends the show a snapshot each tick.
2. Playback, inputs and control move to the show thread. The interface becomes a client of it.

Out of scope: rendering layers on several threads, a quality drop on weak GPUs, moving video decoding (already on its own threads), and changing what the main window looks like.

## Capabilities

### Modified Capabilities
- `monitors-and-output`: the output keeps its frame rate whatever the interface is doing.

## Touches

- crates/openvj-app: a new `src/show.rs` (the show thread and its messages), `src/output_window.rs` (plain winit output windows), `src/app.rs` (split into interface state and show state), `src/main.rs`, `src/syphon_out.rs`, `src/mapping_ui.rs`, `src/perf.rs`, `src/midi.rs`, `src/osc.rs`, `ui/main.slint` (the `OutputWindow` component goes away)
- crates/openvj-render: `src/lib.rs` only where the engine must be `Send` and where a readback waits on the device
- crates/openvj-core: `composition.rs` only if playback state is split from the saved composition (stage 2)
- Specs: monitors-and-output
- Shared hot spots: `src/app.rs` (heavily), `ui/main.slint`, `crates/openvj-render/src/lib.rs`, possibly `composition.rs`

## Conflicts

- PR #54 (X-Ray effect, a 3D pass and a tracking thread) and PR #56 (Syphon output per layer) touched the same loop and have merged. #56 left the shared pictures owned by the engine and Syphon with two per-frame entry points, which is what this change needs.
- The planned `Visual` interface in openvj-render (effects-plan thread) reshapes `Engine::render`. Merge it first: visuals that take data in only and hold `Send` state make this change smaller.
- Every open change edits `src/app.rs`. Stage 2 moves large parts of it, so it should land in a quiet window agreed with the other threads, and they merge main in straight after.
- Suggested order: the Visual refactor, then stage 1, then stage 2.

## Open questions

- Output frame rate: follow each display's refresh rate (the default here), or cap at 60 fps?
- Should the main window redraw only when something changed, and at most 30 times a second while a show is running? It would free most of the processor time the interface uses today. The default here is yes to "only when changed", no cap.
- With the output window on the same display as the main window (no projector connected), the two compete for that display. Is "steady on a second display, best effort on a shared one" acceptable?
