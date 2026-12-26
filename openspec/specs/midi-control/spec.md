# midi-control Specification

## Purpose

MIDI controllers drive openVJ through mappings imported from Resolume MIDI shortcut presets.

## Requirements

### Requirement: MIDI input
openVJ SHALL listen to every MIDI input when MIDI is on, pick up controllers plugged in while it runs, and show the last message received in the Composition tab.

#### Scenario: Hot-plug
- **WHEN** a controller is plugged in while openVJ runs
- **THEN** its messages are received without a restart

### Requirement: Import Resolume presets
Importing an .avc SHALL load the MIDI preset it was saved with (looked up next to the .avc and in ~/Documents/Resolume Arena/Shortcuts/MIDI/), and Import Resolume preset… SHALL load any preset .xml into the current composition.

#### Scenario: Preset with the set
- **WHEN** an .avc saved with the "Circuit Tracks" preset is imported
- **THEN** that preset's mappings are active

### Requirement: Supported shortcuts
Mappings SHALL cover clip and column launch, next/previous clip, column and deck, clear layer and clear all, layer opacity, bypass, solo, select, blend modes, master, effect parameters, mix and bypass, tap, resync and tempo, keeping Resolume's min/max range and toggle, momentary or press behaviour.

#### Scenario: Fader range
- **GIVEN** a preset maps a CC to layer opacity with range 20–80%
- **WHEN** the CC moves from 0 to 127
- **THEN** opacity moves from 20% to 80%

### Requirement: Per-controller mappings
Each mapping SHALL keep the controller it was made for, and while that controller is connected, the same note or CC from another controller SHALL be ignored.

#### Scenario: Two controllers
- **GIVEN** a preset maps CC 12 on Circuit Tracks
- **WHEN** a different controller sends CC 12
- **THEN** nothing changes

### Requirement: Saved with the composition
MIDI mappings SHALL be saved with the composition and carry over to New.

#### Scenario: New composition
- **WHEN** the VJ chooses New
- **THEN** the MIDI mappings stay

### Requirement: Cue jump target
A MIDI note or button SHALL be mappable to "Jump to cue N" on a layer (N from 1 to 8), which triggers that cue point on the clip the layer plays. It can be learned in MIDI map mode like other layer buttons.

#### Scenario: Pads jump to cues
- **GIVEN** pads mapped to cues 1 to 8 on layer 1, and layer 1 playing a video clip with cues set
- **WHEN** pad 5 is pressed
- **THEN** that clip jumps to its cue 5

### Requirement: Clip, group and Transform targets
Mappings SHALL be able to drive a clip's speed, generator parameters, Transform and effect parameters, mix and bypass; a group's opacity, bypass, solo and effect parameters, mix and bypass; and a layer's Transform. A clip is named by its slot or as the clip playing on a layer (or the selected layer). These match Resolume's clip, group and Transform shortcuts.

#### Scenario: Map a clip effect
- **GIVEN** MIDI map mode is on and a clip's Blur amount is clicked
- **WHEN** the VJ turns a knob
- **THEN** the knob moves that clip's Blur amount

#### Scenario: Playing clip
- **GIVEN** a knob is mapped to the speed of the clip playing on the selected layer
- **WHEN** another clip is launched on that layer and the knob turns
- **THEN** the new clip's speed changes

### Requirement: Keyboard mapping
Cmd+K (Ctrl+K on Linux and Windows) SHALL toggle a keyboard map mode, as in Resolume's Edit Keyboard: click a control, press a key, and that key drives it. Plain keys and Shift+key can be mapped, keys act as buttons with toggle, press or hold behaviour, and a mapped key SHALL take effect before the built-in number keys and type-to-search.

#### Scenario: Launch a clip from the keyboard
- **GIVEN** the key Q is mapped to layer 1, column 2
- **WHEN** the VJ presses Q with no text field focused
- **THEN** that clip launches and the library search doesn't change

#### Scenario: Hold
- **GIVEN** Space is mapped to layer 2 bypass with hold behaviour
- **WHEN** the VJ holds Space and lets go
- **THEN** layer 2 is bypassed while Space is held

### Requirement: MIDI feedback
openVJ SHALL send each mapped MIDI control its target's state on the MIDI output named like the controller, as Resolume does: a CC value for faders and knobs, on or off for switches, and empty, loaded or playing for clip pads. It SHALL send only changes, and every value when the controller connects.

#### Scenario: Knob follows the screen
- **GIVEN** CC 3 on a controller is mapped to layer 1 opacity
- **WHEN** the VJ drags layer 1 opacity to 50% with the mouse
- **THEN** the controller receives CC 3 with value 64

### Requirement: MIDI Fighter Twister mapping
When a DJ TechTools MIDI Fighter Twister is connected and the composition has no mappings for it, openVJ SHALL load a built-in Twister mapping across its four banks (mix, selected layer effects, playing clip, clip effects), colour each knob by kind of target and dim knobs whose target doesn't exist.

#### Scenario: Plug in a Twister
- **GIVEN** a composition with no Twister mappings
- **WHEN** a MIDI Fighter Twister is plugged in
- **THEN** its first bank's top row controls layer 1-4 opacity and its rings show the current values
