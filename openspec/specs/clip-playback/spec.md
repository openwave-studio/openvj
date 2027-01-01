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

### Requirement: In and Out points
Each video clip SHALL have an In point and an Out point, set by dragging handles at the ends of the clip timeline, and every play mode and beat sync SHALL use only the range between them. Shift-dragging the range SHALL move it without changing its length. This matches the In and Out points on Resolume's clip timeline.

#### Scenario: Trimmed loop
- **GIVEN** a 20 s video clip set to Loop with In at 4 s and Out at 12 s
- **WHEN** it is launched
- **THEN** it starts at 4 s, plays to 12 s, and loops back to 4 s

#### Scenario: Trimmed beat sync
- **GIVEN** a video clip in beat sync at 8 beats, with In and Out 6 s apart
- **WHEN** it plays at 120 BPM
- **THEN** the In..Out range lasts 8 beats (4 s)

#### Scenario: Bounce inside the range
- **GIVEN** a video clip set to Bounce with In at 2 s and Out at 6 s
- **WHEN** it reaches 6 s
- **THEN** it plays backwards to 2 s, then forwards again

### Requirement: Cue points
Each video clip SHALL have 8 cue points. Setting a cue SHALL store the playhead's position. Triggering a set cue SHALL jump the clip there, launching it if it isn't playing; triggering an unset cue SHALL set it at the playhead. A cue can be cleared. This matches Resolume's clip Cue Points.

#### Scenario: Jump to a cue
- **GIVEN** a playing video clip with cue 3 set at 9.5 s
- **WHEN** cue 3 is triggered
- **THEN** the clip jumps to 9.5 s and plays on from there in its play mode

#### Scenario: Launch from a cue
- **GIVEN** a video clip that isn't playing, with cue 1 set at 30 s
- **WHEN** cue 1 is triggered
- **THEN** the clip launches on its layer from 30 s

#### Scenario: Cue outside the range
- **GIVEN** a clip with In at 10 s and a cue at 4 s
- **WHEN** the cue is triggered
- **THEN** the clip jumps to 10 s, the nearest point inside In..Out

### Requirement: Scrubbing
Dragging the playhead on a playing clip's timeline SHALL move the clip to that position, and it SHALL play on from there when released. This matches scrubbing Resolume's clip timeline.

#### Scenario: Scrub
- **GIVEN** a playing video clip
- **WHEN** the playhead is dragged to the middle of the timeline and released
- **THEN** the clip plays on from the middle

### Requirement: Clip transitions
Each clip SHALL have a transition setting: Layer (the default, which uses the layer's transition), Cut, Crossfade, Fade out, then in, or a shader transition, with a length in seconds or bars. Launching a clip whose setting is not Layer SHALL bring it in with its own transition instead of the layer's. Clearing a layer and launching a clip set to Layer SHALL use the layer's transition. This follows Resolume 7.25's individual clip transitions (the clip panel's Transition tab).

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

### Requirement: Shader transitions
While a clip's shader transition runs, both clips SHALL keep playing, each through its own effects, and the transition's shader SHALL mix them from the outgoing clip at the start to the incoming clip at the end. The layer's effects, opacity and blend SHALL apply to the result, and clip sound SHALL crossfade over the same time. A clip launched on an empty layer SHALL transition from a transparent picture. This covers what Resolume does with its transition mixers (wipes, pushes, zooms).

#### Scenario: Wipe between two clips
- **GIVEN** clip A playing, and clip B set to a left-to-right wipe over 2 s
- **WHEN** clip B is launched
- **THEN** after 1 s the left half of the layer shows B and the right half A, and after 2 s only B is drawn

#### Scenario: Missing transition
- **GIVEN** a composition whose clip uses a transition file that is no longer there, or that doesn't compile
- **WHEN** the clip is launched
- **THEN** it comes in with a crossfade of the same length, and the picker shows the missing transition's name

### Requirement: Transition picker and settings
A clip's Transition picker SHALL offer the loaded shader transitions after the fixed choices: a short list of picks first, then all of them by name, with a search box. The picked transition's settings SHALL show in the Clip tab under Length. The transition and its settings SHALL be saved with the clip, move with it and be undoable.

#### Scenario: Search
- **WHEN** the VJ opens the Transition picker and types "cube"
- **THEN** only the transitions with "cube" in their name are listed

#### Scenario: Settings
- **GIVEN** clip B set to a directional wipe
- **WHEN** the VJ changes its Direction setting
- **THEN** the next launch of B wipes in that direction, and the setting is saved with the composition
