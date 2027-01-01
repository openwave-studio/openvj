## ADDED Requirements

### Requirement: X-Ray effect
openVJ SHALL ship an X-Ray effect that finds one face in its clip's picture, follows the head, and draws glowing anatomy layers over it (after the X-Ray Mirror web page): Skull, Brain, Muscles, Eyes and a Head outline, each with its own switch. With no face in the picture the effect SHALL pass the picture through unchanged.

#### Scenario: Skull over a camera
- **GIVEN** a camera clip showing the VJ's face, with X-Ray in its effect chain
- **WHEN** the VJ turns their head
- **THEN** a glowing skull and brain stay over the head and turn with it, and the jaw opens when the VJ opens their mouth

#### Scenario: No face
- **WHEN** nobody is in front of the camera
- **THEN** the clip plays as it would without the effect

#### Scenario: Layers
- **WHEN** the VJ switches Skull off and Muscles on
- **THEN** the skull disappears and the face muscles are drawn

### Requirement: X-Ray settings
The X-Ray effect SHALL have Brightness, Real me (how much of the real face shows through the layers), Feather and Size, mappable like any effect parameter.

#### Scenario: Real me
- **WHEN** the VJ turns Real me down to zero
- **THEN** the real face is hidden behind a dark head shape and only the layers show

### Requirement: X-Ray follows the beat
The X-Ray effect SHALL have Beat glow and Bass glow, which brighten the layers on each beat and with the bass level, and Throb, which makes the layers swell on each beat.

#### Scenario: Beat glow
- **GIVEN** X-Ray on a camera clip with Beat glow up, at 120 BPM
- **THEN** the skull flashes twice a second and fades between beats

### Requirement: Built-in face tracking
Face tracking for X-Ray SHALL run inside openVJ from model files that ship with it, without a network connection and without sending video anywhere. It SHALL run off the render thread, so the output frame rate does not depend on tracking speed, and only while an X-Ray effect is on screen. It SHALL work on pictures that reach openVJ as frames in memory: cameras, Syphon inputs, images and FFmpeg-decoded videos.

#### Scenario: Slow tracker
- **WHEN** tracking a frame takes longer than rendering one
- **THEN** the output keeps its frame rate and the layers follow the head slightly late

#### Scenario: No X-Ray in use
- **WHEN** no X-Ray effect is on screen
- **THEN** no face tracking runs
