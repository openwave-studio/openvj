## 1. Model and playback
- [x] 1.1 Clip `in_secs`, `out_secs`, `cues` (serde defaults); length and position within In..Out; `secs` stays seconds into the file; tests per play mode and beat sync
- [x] 1.2 `Playing` start offset; jump to a time, launching from a cue, scrubbing; tests

## 2. Clip tab
- [x] 2.1 Timeline: playhead, In/Out handles (drag, Shift-drag the range, double-click reset), scrub
- [x] 2.2 8 cue buttons: set, jump, right-click clear; markers on the timeline
- [x] 2.3 Undo covers In/Out and cue edits

## 3. MIDI
- [x] 3.1 `MidiTarget::LayerCue`; dispatch; learnable on the cue buttons in map mode

## 4. Wrap up
- [x] 4.1 README "What works" (Clip playback); archive the change
