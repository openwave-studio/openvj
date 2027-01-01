# Tasks

## 0. Quick wins on today's loop (own small PR, no spec change)

- [ ] 0.1 Redraw the main window only when something changed, not on every tick
- [x] 0.2 Find and fix the 140 ms interface update that repeats about once a second (seen in the 2027-01-01 recording): folder reloads, PR #65

## 1. Stage 1: render and present on the show thread

- [x] 1.1 Make `Engine` `Send` (done in PR #59). The Syphon publisher stays on the interface thread until stage 2
- [x] 1.2 `show.rs`: the show thread, its loop and the snapshot message; the engine is shared through one lock
- [x] 1.3 `output_window.rs`: plain winit output windows through Slint's custom application handler; fullscreen, F, Esc, double-click, close, display placement as today
- [x] 1.4 Present mapped screens from the show thread with vsync; draw mapping outlines in that pass (`present.rs` in openvj-render)
- [x] 1.5 Recorder: the show thread's frames, reported apart from the interface's ticks
- [ ] 1.6 Record on the maintainer's Mac and compare with the 2027-01-01 numbers
- [ ] 1.7 Remove the unused Slint `OutputWindow` component and the `out` parameter passed around `main.rs` and `app.rs` (left in to keep stage 1's diff away from other open PRs)

## 2. Stage 2: playback and control on the show thread

- [ ] 2.1 Split `App` into `Ui` and `Show`; define `Edit` and `ShowView`
- [ ] 2.2 Move clock, tempo, `Composition::tick`, players, live inputs, audio inputs and modulation to `Show`
- [ ] 2.3 Move MIDI, OSC and mapped-key handling to `Show`; learn and LED feedback through `ShowView`
- [ ] 2.3b Move the Syphon publisher to `Show`, so Syphon receivers get every show frame
- [ ] 2.4 Undo, load, save and Resolume import replace the show's composition through one message
- [ ] 2.5 Record on the maintainer's Mac with a file dialog open and during a library reload

## 3. Finish

- [ ] 3.1 Update README.md ("What works") and CHANGELOG.md
- [ ] 3.2 `openspec archive move-output-to-render-thread -y` and `openspec validate --all --strict`
