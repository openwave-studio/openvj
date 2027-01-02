## MODIFIED Requirements

### Requirement: Audio detail sources
The map ▾ menu SHALL have an AUDIO DETAIL group, after the audio levels and hits, with Kick, Onset, Build-up, Drop (1 when a drop lands, falling back over about a second), Sub bass, Air (the 6–20 kHz band), Brightness, Note and Key. Kick, Onset, Sub bass and Air are scaled by the composition's Reactivity; the others are not.

#### Scenario: Punch on the kick only
- **WHEN** a clip's Scale is mapped to Kick and the track has a busy bassline
- **THEN** the clip punches on the kick drum and not on the bass notes

#### Scenario: Brightness follows a filter
- **WHEN** an effect's mix is mapped to Brightness and the DJ closes a low-pass filter
- **THEN** the mix falls as the sound gets duller

#### Scenario: Saved
- **WHEN** a composition with a parameter mapped to Kick is saved and reopened
- **THEN** the parameter is still mapped to Kick

#### Scenario: Zoom through a build-up
- **WHEN** a clip's Scale is mapped to Build-up and a riser plays
- **THEN** the clip grows through the riser and settles back after the drop
