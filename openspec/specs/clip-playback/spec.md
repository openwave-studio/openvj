# clip-playback Specification

## Purpose

Clip playback follows Resolume's clip transport: each clip has a play mode and plays at its own speed or synced to the beat.

## Requirements

### Requirement: Play modes
Each clip SHALL have a play mode: Loop, Bounce, Random, Play once & clear, or Play once & hold.

#### Scenario: Play once and clear
- **GIVEN** a clip set to Play once & clear
- **WHEN** it reaches its end
- **THEN** its layer is cleared

#### Scenario: Bounce
- **GIVEN** a video clip set to Bounce
- **WHEN** it reaches its end
- **THEN** it plays backwards to the start, then forwards again

### Requirement: Beat sync
A clip SHALL either play at its own speed (Timeline) or in beat sync, where one pass lasts a set number of beats from ¼ to 256 at the current tempo, following Ableton Link when it is on. This matches Resolume's BPM Sync transport.

#### Scenario: Tempo change
- **GIVEN** a clip synced to 16 beats
- **WHEN** the tempo changes from 120 to 140 BPM
- **THEN** one pass of the clip still lasts 16 beats

### Requirement: Durations for stills and generators
Stills and generators SHALL have a duration so that play modes that need an end work for them.

#### Scenario: Still with play once
- **GIVEN** an image clip with a 4 s duration set to Play once & hold
- **WHEN** it is launched
- **THEN** it holds after 4 s

### Requirement: Layer transitions
Each layer SHALL have a transition time, and launching a clip on a playing layer SHALL crossfade from the old clip over that time.

#### Scenario: Crossfade
- **GIVEN** a layer with a 1 s transition playing clip A
- **WHEN** clip B is launched on it
- **THEN** A fades into B over 1 s

### Requirement: Frame-accurate clock
Clip time SHALL come from one composition clock, so speed changes, retriggers and crossfades stay frame-accurate, and video drops frames rather than drifting.

#### Scenario: Slow decode
- **WHEN** video decoding falls behind
- **THEN** frames are skipped and the clip stays in time

### Requirement: Clip transitions
Each clip SHALL have a transition setting: Layer (the default, which uses the layer's transition), Cut, Crossfade or Fade out, then in, with a length in seconds or bars. Launching a clip whose setting is not Layer SHALL bring it in with its own transition instead of the layer's. Clearing a layer and launching a clip set to Layer SHALL use the layer's transition. This follows Resolume 7.25's individual clip transitions (the clip panel's Transition tab).

#### Scenario: Clip overrides the layer
- **GIVEN** a layer with a 1 s transition playing clip A, and clip B set to Crossfade over 4 s
- **WHEN** clip B is launched
- **THEN** A crossfades into B over 4 s

#### Scenario: Cut on a fading layer
- **GIVEN** a layer with a 2 s transition playing clip A, and clip B set to Cut
- **WHEN** clip B is launched
- **THEN** B replaces A at once

#### Scenario: Length in bars
- **GIVEN** clip B set to Crossfade over 1 bar at 120 BPM
- **WHEN** clip B is launched
- **THEN** the crossfade takes 2 s, and it takes longer if the tempo slows during it

#### Scenario: Fade out, then in
- **GIVEN** clip A playing on a layer above other layers, and clip B set to Fade out, then in over 2 s
- **WHEN** clip B is launched
- **THEN** A fades out over the first second, the layers below show, and B fades in over the next second

#### Scenario: Old composition
- **WHEN** a composition saved before clip transitions is opened
- **THEN** every clip uses its layer's transition
