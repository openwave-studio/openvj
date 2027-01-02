# Design

## Today

`main.rs` starts a repeated 16 ms Slint timer. Each tick calls `App::frame`: tempo, `Composition::tick`, video and live frames, MIDI, OSC, audio, modulation, `Engine::render`, `map_output`, Syphon, then `App::sync` and `request_redraw` on the main and output windows. Slint (femtovg on wgpu) then draws both windows on the same thread. The engine and Slint share one wgpu device and queue. Each window is an `AutoVsync` surface that Slint acquires and presents itself.

## Threads after the change

| Thread | Owns | Paced by |
| --- | --- | --- |
| Interface (main) | Slint windows, `Ui` state (selection, library, dialogs, undo, files), the winit event loop | events, and a redraw when something changed |
| Show | `Engine`, `Show` state (composition being played, clock, tempo, players, live inputs, audio inputs, MIDI and OSC handling, mapping, Syphon), the output surfaces | the output display's vsync |
| Existing workers | video decoders, cameras, Syphon inputs, clip sound, library scans, folder watchers | unchanged |

The wgpu device and queue stay shared: wgpu types are `Send + Sync`, and Slint must import the show's textures, which needs one device.

## Output windows

The output windows stop being Slint windows, because Slint presents its windows on the interface thread. They become plain winit windows created on the main thread through Slint's `with_winit_custom_application_handler` (the same event loop), and their `wgpu::Surface`s are handed to the show thread, which configures them with `PresentMode::AutoVsync` and presents the mapped screen texture with one full-screen pass.

- With one output window, its vsync paces the show loop. With several, the show renders once per tick of the fastest display and presents each surface without waiting on the slower ones (`AutoNoVsync` or a frame-latency of 1 on the others; to be settled by measuring on two projectors).
- With no output window open, the show loop runs on a 60 Hz timer (Syphon and the monitors still need frames).
- Keys (F, Esc), double-click, close and move events for those windows arrive on the main thread in the custom handler and are forwarded as today's callbacks.
- The slice and mask outlines drawn over the output while the mapping window is open move into the show's present pass (lines from the same geometry), since there is no Slint scene there any more.

Alternative considered: keep Slint output windows and only throttle the main window's redraws. It is a few lines and would remove most of today's late frames, but a dialog or a slow interface update would still freeze the output, and heavier interface work later would bring the problem back. It is kept as a separate quick win (see tasks) and not as the answer.

## Interface to show

A channel of `Edit` messages from the interface, and a shared `ShowView` the interface reads each time it redraws.

- Stage 1: the message is "here is the composition and the inputs for this tick" (a clone of `Composition` plus `ModInputs`). The show thread renders the latest one at its own pace, advancing shader time from its own clock between snapshots. Cloning the composition each tick is a few kilobytes for a normal set; if the recorder shows it matters, only changed snapshots are sent.
- Stage 2: the show owns the playing composition. The interface sends intents (launch clip, set parameter, replace composition after undo or load) and the show answers with a `ShowView`: what is live, playheads, modulated values for the parameter bars, tempo and beat, input status, errors. The interface keeps its own copy of the composition for editing and undo, and the two are kept equal by applying the same edit on both sides. The show's copy is the one that is played; the interface's is the one that is saved.
- MIDI, OSC and mapped keys are handled on the show thread in stage 2, so triggers land on time during an interface stall. Learn mode and LED feedback state are part of `ShowView`.

## Show to interface

The preview, output monitor, screen and thumbnail textures are created by the engine and imported into Slint with `Image::try_from(texture)`, as today. Submissions on a shared queue are ordered, so the interface samples a complete frame. When the engine recreates a texture (resize), the new handle is sent in `ShowView` and the interface re-imports it.

Readbacks (thumbnail copies, the Syphon fallback, mapping detection) must not wait on the device inside the show loop: they poll, as thumbnails.rs already does.

## Stage 1 as built

- The engine is not owned by the show thread yet. It sits behind one lock (`SharedEngine`): the show thread holds it while it renders, maps and records the present passes (about 1 ms on an M1 Pro), and the interface holds it for single calls (frame uploads, thumbnails, audition, Syphon). The interface never holds it while it draws or rebuilds lists, so an interface stall cannot block the show thread. Stage 2 removes the lock by giving the show thread the engine outright.
- The snapshot is the whole composition, cloned once per interface tick. The show thread renders the newest one, with its own clock for shader time, and never skips a snapshot that carries an event input (a momentary trigger), so events still fire for exactly one rendered frame.
- While the interface is stalled the show keeps animating (generators, effects, mapping), but clips are not triggered and video frames are not uploaded, because playback still runs on the interface thread. That is stage 2.
- Syphon stays on the interface thread: it asks the engine to share pictures before the snapshot is sent and publishes what the show thread rendered last. Receivers get the interface's tick rate.
- The output windows are presented one after the other with `AutoVsync`. With two projectors this may need one of them off vsync; to be measured.

## Risks

- `Engine` and everything it holds must be `Send`. Non-`Send` pieces today (Syphon's Objective-C objects, some `Rc`s in the app) need checking early: task 1.1.
- macOS requires windows on the main thread, but presenting a `CAMetalLayer` from another thread is supported by wgpu. Resizing while another thread presents needs the resize to be sent to the show thread, not done in place.
- Stage 2 moves a large part of `app.rs` while five other threads edit it. It needs an agreed merge window.
- Two queues' worth of work still share one GPU. If the interface's own GPU time ever delays the show, the fix is throttling interface redraws, which is why that question is asked in the proposal.

## Measuring

The recorder (`perf.rs`) gets a second set of marks on the show thread: time between presented frames per output window, show work per frame, and late frames. Each stage is accepted when, on the maintainer's Mac with a projector or second display, a recording that includes opening a file dialog and reloading the library shows under 0.1% late output frames.

### Configuring windows while the other thread uses the GPU

wgpu's `Surface::configure` waits for the GPU to go idle and fails if another thread submits,
takes a window's frame or presents meanwhile. The first Mac build of stage 1 crashed at start-up
on exactly that: Slint configured the main window while the show thread rendered its first
frame. `show::Gate` now keeps the two apart. The interface thread holds the show thread's frame
back for one turn of the event loop whenever Slint is about to configure a window (start-up, a
Slint window changing size, the mapping window opening). The show thread configures its own
windows inside an error scope and tries again on the next frame. As a last line, the device's
uncaptured-error handler logs in release builds instead of ending the app.
