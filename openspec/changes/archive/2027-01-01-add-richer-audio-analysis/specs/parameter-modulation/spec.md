## ADDED Requirements

### Requirement: Audio detail sources
The map ▾ menu SHALL have an AUDIO DETAIL group, after the audio levels and hits, with Kick, Onset, Sub bass, Air (the 6–20 kHz band), Brightness, Note and Key. Kick, Onset, Sub bass and Air are scaled by the composition's Reactivity; Brightness, Note and Key are not.

#### Scenario: Punch on the kick only
- **WHEN** a clip's Scale is mapped to Kick and the track has a busy bassline
- **THEN** the clip punches on the kick drum and not on the bass notes

#### Scenario: Brightness follows a filter
- **WHEN** an effect's mix is mapped to Brightness and the DJ closes a low-pass filter
- **THEN** the mix falls as the sound gets duller

#### Scenario: Saved
- **WHEN** a composition with a parameter mapped to Kick is saved and reopened
- **THEN** the parameter is still mapped to Kick

### Requirement: Note and Key on the circle of fifths
The Note and Key sources SHALL read the pitch's place on the circle of fifths (Camelot number 1 to 12 as 0 to 11/12, a key and its relative sharing one value), so harmonically close keys give close values. Key SHALL hold its last value while no key is detected.

#### Scenario: Colour follows the key
- **WHEN** an effect's Hue is mapped to Key and the DJ mixes from 8A into 9A
- **THEN** the hue moves one twelfth of the way round
