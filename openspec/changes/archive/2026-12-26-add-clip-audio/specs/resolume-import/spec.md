## ADDED Requirements

### Requirement: Audio Track volumes import
Importing a Resolume composition SHALL bring over the Audio Track Volume (dB) of each clip, layer and the composition, and a clip's Pan when set. An AV clip whose audio file differs from its video file (such as Resolume's `Beat 001.wav` with `Beat 001.mov`) SHALL play that audio file as its sound.

#### Scenario: Quieter layer
- **GIVEN** a Resolume composition whose second layer's Audio Track Volume is −3 dB
- **WHEN** it is imported
- **THEN** that layer's Volume in openVJ is −3 dB
