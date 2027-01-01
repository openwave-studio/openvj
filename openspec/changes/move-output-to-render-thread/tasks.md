# Tasks

## 0. Quick wins on today's loop (own small PR, no spec change)

- [ ] 0.1 Redraw the main window only when something changed, not on every tick
- [ ] 0.2 Find and fix the 140 ms interface update that repeats about once a second (seen in the 2027-01-01 recording)

## 1. Stage 1: render and present on the show thread

- [ ] 1.1 Make `Engine` and the Syphon publisher `Send`; list what is not and fix it
- [ ] 1.2 `show.rs`: the show thread, its loop, the snapshot message and the textures it hands back
- [ ] 1.3 `output_window.rs`: plain winit output windows through Slint's custom application handler; fullscreen, F, Esc, double-click, close, display placement as today
- [ ] 1.4 Present mapped screens from the show thread with vsync; draw mapping outlines in that pass
- [ ] 1.5 Recorder: show-thread marks and per-window present intervals
- [ ] 1.6 Record on the maintainer's Mac and compare with the 2027-01-01 numbers

## 2. Stage 2: playback and control on the show thread

- [ ] 2.1 Split `App` into `Ui` and `Show`; define `Edit` and `ShowView`
- [ ] 2.2 Move clock, tempo, `Composition::tick`, players, live inputs, audio inputs and modulation to `Show`
- [ ] 2.3 Move MIDI, OSC and mapped-key handling to `Show`; learn and LED feedback through `ShowView`
- [ ] 2.4 Undo, load, save and Resolume import replace the show's composition through one message
- [ ] 2.5 Record on the maintainer's Mac with a file dialog open and during a library reload

## 3. Finish

- [ ] 3.1 Update README.md ("What works") and CHANGELOG.md
- [ ] 3.2 `openspec archive move-output-to-render-thread -y` and `openspec validate --all --strict`
