# clip-audio Specification

## Purpose

Video clips play their sound track in step with the picture, with Resolume-style Audio Track volumes on clips, layers and the composition.

## Requirements

### Requirement: Clip sound follows clip position
A video clip with a sound track SHALL play that sound while the clip plays, at the clip's current position, like Resolume's clip Audio Track. Speed changes SHALL change pitch with speed, playing backwards (Bounce, negative direction) SHALL play the sound backwards, beat-synced clips SHALL follow the tempo, and a paused clip SHALL be silent.

#### Scenario: Faster clip
- **GIVEN** a music video clip playing at speed 1
- **WHEN** the VJ sets its speed to 2
- **THEN** the sound plays twice as fast and an octave higher, in step with the picture

#### Scenario: Bounce
- **GIVEN** a clip with sound set to Bounce
- **WHEN** it reaches its end
- **THEN** the sound plays backwards along with the picture

### Requirement: Jumps without clicks
When a clip's position jumps (retrigger, Random mode, a loop wrapping round, a cue point), the sound SHALL cut to the new position with a fade of a few milliseconds, so it doesn't click.

#### Scenario: Retrigger
- **GIVEN** a clip with sound playing halfway through
- **WHEN** the VJ launches it again
- **THEN** the sound starts again from the beginning without a click

### Requirement: Sound fades with transitions
When a clip replaces another on a layer with a transition, the new clip's sound SHALL fade in and the old clip's sound fade out with the same weights as the picture.

#### Scenario: Crossfade
- **GIVEN** a layer with a 2 s crossfade playing clip A with sound
- **WHEN** clip B with sound is launched on it
- **THEN** A's sound fades out and B's fades in over 2 s

### Requirement: Volume and pan
Each clip SHALL have an audio Volume (−48 to +12 dB, default 0 dB) and Pan, each layer a Volume, and the composition a master Volume, as Resolume's Audio Track has, saved with the composition and shown only where there is sound to set. A bypassed layer, a layer muted by another's solo, and a layer faded out by the A/B crossfader SHALL be silent (or faded) too. The layer's opacity SHALL NOT change its sound.

#### Scenario: Turn a layer down
- **GIVEN** two layers playing clips with sound
- **WHEN** the VJ sets the top layer's Volume to −48 dB
- **THEN** only the bottom layer's clip is heard

### Requirement: Audio output
Settings → Audio SHALL have an Output section with the output device (the system default unless chosen) and a Clip sound switch, on by default. Turning it off silences every clip. The chosen device SHALL be remembered between launches.

#### Scenario: Silent set
- **WHEN** the VJ turns Clip sound off
- **THEN** no clip makes a sound, and the clips play on as before
