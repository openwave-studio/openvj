# parameter-modulation Specification

## Purpose

Parameters move with the music: any normalised parameter can follow an audio band or a tempo-synced shape.

## Requirements

### Requirement: Map a parameter
Every normalised parameter (clip parameters, layer opacity, master, effect parameters and mix) SHALL have a map ▾ button that maps it to an audio band level (Bass, Low mid, High mid, Treble), the overall Level, audio hits (Bass hits, Low mid hits, High mid hits, Treble hits, Hits) or a tempo shape (Sine, Saw, Square, Pulse over ¼ to 16 beats), with a depth from −100% to +100%. Audio sources are scaled by the composition's Reactivity.

#### Scenario: Tempo shape
- **WHEN** layer opacity is mapped to Sine over 4 beats with 50% depth
- **THEN** opacity swings by up to half its range once every 4 beats

#### Scenario: Flash on kicks
- **WHEN** an effect's mix is mapped to Bass hits with 100% depth from 0
- **THEN** the effect flashes in on each kick and fades out between them

### Requirement: Show base and live value
A mapped parameter's bar SHALL show its base value and a live marker for the modulated value.

#### Scenario: Live marker
- **WHEN** a mapped parameter is moving
- **THEN** its bar shows the base value and the current value separately

### Requirement: Saved with the composition
Mappings SHALL be saved and loaded with the composition.

#### Scenario: Reopen
- **WHEN** a composition with mappings is saved and reopened
- **THEN** the same parameters are mapped the same way

### Requirement: More tempo shapes
The map ▾ menu SHALL offer the tempo shapes Sine, Saw, Ramp down, Triangle, Square, Pulse, Random and Smooth random, over ¼ to 64 beats.

#### Scenario: Random
- **WHEN** a parameter is mapped to Random over 1 beat
- **THEN** it jumps to a new value on every beat and holds it until the next

#### Scenario: Smooth random
- **WHEN** a parameter is mapped to Smooth random over 4 beats
- **THEN** it glides to a new value every 4 beats, without jumps

### Requirement: Phase
Every tempo shape SHALL have a phase offset from 0 to 100% of its cycle.

#### Scenario: Opposite motion
- **GIVEN** two parameters mapped to Sine over 2 beats, one at 0% phase and one at 50%
- **WHEN** the first is at its top
- **THEN** the second is at its bottom

### Requirement: Restart on launch
A tempo-shape mapping on a clip SHALL be able to restart its cycle when the clip is launched instead of following the global beat.

#### Scenario: Retrigger
- **GIVEN** a clip parameter mapped to Saw over 4 beats with Restart on launch
- **WHEN** the clip is launched mid-bar
- **THEN** the saw starts at 0 at that moment

### Requirement: Noise loop shape
The map ▾ menu SHALL offer the tempo shape Noise loop, over ¼ to 64 beats. It SHALL move smoothly and irregularly within a cycle and repeat exactly from one cycle to the next, with no jump where the cycle wraps. Two Noise loop mappings made separately SHALL move differently.

#### Scenario: Loops on the phrase
- **WHEN** a parameter is mapped to Noise loop over 16 beats
- **THEN** it wanders smoothly for 16 beats, and the next 16 beats repeat the same movement

#### Scenario: No jump at the wrap
- **WHEN** a Noise loop cycle ends and the next begins
- **THEN** the parameter carries on without a visible jump

#### Scenario: Two mappings differ
- **WHEN** two parameters are each mapped to Noise loop over 4 beats
- **THEN** they do not move together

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

### Requirement: Note and Key on the circle of fifths
The Note and Key sources SHALL read the pitch's place on the circle of fifths (Camelot number 1 to 12 as 0 to 11/12, a key and its relative sharing one value), so harmonically close keys give close values. Key SHALL hold its last value while no key is detected.

#### Scenario: Colour follows the key
- **WHEN** an effect's Hue is mapped to Key and the DJ mixes from 8A into 9A
- **THEN** the hue moves one twelfth of the way round
