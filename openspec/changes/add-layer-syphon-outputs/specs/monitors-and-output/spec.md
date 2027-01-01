## ADDED Requirements

### Requirement: Syphon outputs for layers and groups
On macOS, the VJ SHALL be able to send any layer or group as its own Syphon output with **Send to Syphon** in its right-click menu. The picture SHALL be the layer or group with its effects, before its fader and blend mode, with transparency, at the composition size. Which layers and groups are sent SHALL be saved with the composition. Resolume has no per-layer switch; it does this with an Advanced Output screen on a Syphon device, which openVJ does not send yet.

#### Scenario: Send one layer to another app
- **GIVEN** a composition with three layers playing
- **WHEN** the VJ turns on Send to Syphon for Layer 2 and picks "openVJ - Layer 2" in another app
- **THEN** that app shows only Layer 2 with its effects, transparent where the layer is, while "openVJ" still shows the whole mix

#### Scenario: Hidden layer feeds an outside model
- **GIVEN** Layer 2 is sent and an outside app receives it and publishes its own Syphon picture
- **WHEN** the VJ pulls Layer 2's fader to zero and plays that app's Syphon source on Layer 3
- **THEN** the app keeps receiving Layer 2's picture, and the mix shows only the app's result

#### Scenario: Send a group
- **WHEN** the VJ turns on Send to Syphon for a group
- **THEN** other apps can receive the group's layers mixed together with the group's effects

#### Scenario: Nothing playing
- **WHEN** a sent layer is bypassed or has no clip playing
- **THEN** apps receiving it get a transparent picture

#### Scenario: Saved
- **GIVEN** Layer 2 is sent
- **WHEN** the VJ saves the composition and opens it again
- **THEN** Layer 2 is still sent

### Requirement: Syphon output names
Other apps SHALL list a layer or group output as "openVJ - " followed by the layer's or group's name, and the name SHALL follow renames. Two sent outputs with the same name SHALL be told apart by a number added to the later one.

#### Scenario: Rename
- **GIVEN** Layer 2 is sent
- **WHEN** the VJ renames it "Faces"
- **THEN** other apps list "openVJ - Faces" and no longer list "openVJ - Layer 2"

#### Scenario: Same name twice
- **GIVEN** two layers both named "Cam" are sent
- **THEN** other apps list "openVJ - Cam" and "openVJ - Cam 2"

### Requirement: Syphon outputs cost nothing unused
A layer or group output SHALL be off until the VJ turns it on, and a sent output SHALL add no work per frame until an app connects to it. Frames SHALL stay on the GPU.

#### Scenario: Nobody listening
- **GIVEN** two layers are sent and no app receives them
- **WHEN** the composition plays
- **THEN** openVJ does no extra work per frame for them

### Requirement: See and switch Syphon outputs
A sent layer or group SHALL show a mark on its header, lit while an app receives it. Settings → Output SHALL list every Syphon output (the mix, then sent groups and layers) and whether an app is receiving each. The Syphon output switch there SHALL turn all of them off and on together.

#### Scenario: Master switch
- **GIVEN** the mix and Layer 2 are sent
- **WHEN** the VJ turns off Syphon output in Settings → Output
- **THEN** other apps list neither "openVJ" nor "openVJ - Layer 2", and Layer 2 is sent again when the switch goes back on
