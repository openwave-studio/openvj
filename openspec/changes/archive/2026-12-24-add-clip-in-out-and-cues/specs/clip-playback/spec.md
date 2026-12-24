## ADDED Requirements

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
