## ADDED Requirements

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
