## ADDED Requirements

### Requirement: Analogue looks
openVJ SHALL ship VHS Tape, CRT, Weak Signal, Static, Vertical Roll, Sync Tear, Digital Glitch, Ordered Dither, Halftone, Thermal Camera, Colourizer and Lens Finish as built-in effects in a Retro category, ported from the vhs-productions shaders with their defaults. Sizes given in pixels SHALL scale with the composition's size, so a look is the same at any resolution. Looks that change over time SHALL do so on their own, without a mapping.

#### Scenario: VHS on a layer
- **WHEN** the VJ adds VHS Tape to a layer
- **THEN** the layer looks played off a worn tape: soft late colour, leaning top lines, and a torn band that climbs the picture, more with Tracking raised

#### Scenario: Pick a tube
- **WHEN** the VJ adds CRT and sets Tube to Monochrome with an amber Phosphor
- **THEN** the picture shows in amber with scan lines and no colour mask

#### Scenario: Roll on the beat
- **WHEN** the VJ sets Vertical Roll's Speed to 0 and maps Position to a tempo shape
- **THEN** the picture rolls once per cycle, with the black bar between pictures

#### Scenario: Stack
- **WHEN** the VJ stacks Weak Signal, then CRT, then Lens Finish on the composition
- **THEN** the signal faults show on the tube's picture, and the lens bends and fringes the whole tube
