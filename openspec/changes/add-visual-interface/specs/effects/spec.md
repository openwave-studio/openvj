## ADDED Requirements

### Requirement: Render resolution per clip
A generator clip (built-in, ISF, MilkDrop or Shapes) SHALL have a Resolution setting: Full, Half or Quarter of the composition size, Full by default. The clip SHALL be drawn at that size and scaled up smoothly to fill its layer, so its effects, blend and position are unchanged. The setting SHALL be saved with the composition and travel with the clip when it is copied or added to a playlist.

#### Scenario: Heavy generator at half size
- **WHEN** the VJ sets a generator clip's Resolution to Half on a 1920×1080 composition
- **THEN** the generator is drawn at 960×540, fills the layer as before, and the layers above and below stay at full size

#### Scenario: Default
- **WHEN** a composition saved before this setting existed is opened
- **THEN** every clip plays at Full resolution
