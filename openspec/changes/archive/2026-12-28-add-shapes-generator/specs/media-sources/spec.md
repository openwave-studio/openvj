## ADDED Requirements

### Requirement: Shapes generator
openVJ SHALL ship a Shapes generator that draws many copies of one shape. The VJ SHALL choose the shape (Rectangle, Ellipse, Triangle, Hexagon, Ring, Cross or an image file), the layout (Grid, Hex, Circle, Polar, Spiral or Sphere), the count (1 to 4,096), size, spacing and the layout's rotation. The idea follows HYPE Processing's drawable pools and layouts.

#### Scenario: Hex field
- **WHEN** the VJ plays Shapes with Hexagon, the Hex layout and a count of 600
- **THEN** the output shows 600 hexagons in a honeycomb

#### Scenario: Logo
- **WHEN** the VJ sets Shape to a PNG logo with transparency and Layout to Circle with a count of 24
- **THEN** 24 copies of the logo stand in a circle, with what is behind showing through the transparent parts

### Requirement: Shapes wave
Shapes SHALL animate its copies with one tempo shape (Sine, Triangle, Saw, Square, Pulse, Random or Noise loop) over ¼ to 64 beats. A Spread setting SHALL offset each copy's phase by its order, its distance from the centre, its position left to right, or at random. Separate depths SHALL set how far the wave moves each copy's scale, spin, opacity and distance from the centre.

#### Scenario: Wave through a grid
- **GIVEN** a Grid of rectangles with a Sine wave over 4 beats, Spread left to right and Scale depth 100%
- **WHEN** the music plays
- **THEN** a band of large rectangles sweeps across the grid once every 4 beats

#### Scenario: Breathing with the kick
- **GIVEN** Scale depth is mapped to Bass
- **WHEN** a kick hits
- **THEN** the wave's swing grows with the kick and settles between kicks

### Requirement: Shapes colours
Shapes SHALL colour each copy from the active colour pool, a chosen pool, or the pixels of an image or of another layer at the copy's position, as fill, outline or both. A copy SHALL keep its pool colour from frame to frame.

#### Scenario: Follows the active pool
- **GIVEN** Shapes is set to the active pool
- **WHEN** the VJ makes another pool active
- **THEN** the copies change to the new pool's colours

#### Scenario: Picture as shapes
- **GIVEN** Colours is set to the layer below, which plays a video
- **WHEN** the clip plays
- **THEN** each copy takes the video's colour at its position, so the video appears as a field of shapes

### Requirement: Shapes parameters
Every numeric Shapes setting SHALL be a normal parameter: it can be mapped to audio and tempo, MIDI, OSC and macros, and is saved with the clip.

#### Scenario: Saved
- **WHEN** a composition with a Shapes clip is saved and reopened
- **THEN** the clip shows the same shape, layout, wave and colours
