## 1. Targets
- [x] 1.1 `ClipRef` and clip, group and layer Transform targets in core, applied by `apply_midi`; tests
- [x] 1.2 Map mode resolves clip, clip effect, clip Transform, layer Transform, group and group effect parameter rows; names in `describe_target`

## 2. Keyboard mapping
- [x] 2.1 Key mappings in the map model (key, shift, behaviour, min/max), handled on press and release; tests
- [x] 2.2 Cmd/Ctrl+K keyboard map mode, key tags on controls, mapped keys before number keys and search

## 3. MIDI feedback
- [x] 3.1 Feedback values per mapping (CC value, switch, clip state), change tracking; tests
- [x] 3.2 Open MIDI outputs matching connected controllers, send changes each frame and everything on connect

## 4. MIDI Fighter Twister
- [x] 4.1 Built-in Twister mapping and colour/brightness feedback; tests
- [x] 4.2 Auto-load when a Twister connects with no mappings; Load Twister mapping button

## 5. Finish
- [x] 5.1 README "What works"; `openspec archive add-keyboard-and-midi-feedback -y`; `openspec validate --all --strict`
