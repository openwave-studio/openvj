## MODIFIED Requirements

### Requirement: Fosfora audio values
A fosfora file's shaders SHALL read openVJ's audio analysis and tempo clock through fosfora's own names: the seven narrow bands, level, kick, onset, flux, spectral shape, zero-crossing rate, build-up, drop, pitch classes and key, the beat and bar clocks, and the waveform, spectrum and spectrum-history pictures. Bands, kick, onset and flux SHALL follow the composition's Reactivity. Values openVJ does not measure SHALL read zero (stereo position: centred), and all SHALL read silence while there is no audio input.

#### Scenario: Bands drive Aurora
- **WHEN** the VJ plays Fosfora's Aurora with AUDIO on and a bass-heavy track
- **THEN** its lower curtains brighten with the bass and its upper ones with the highs

#### Scenario: No audio
- **WHEN** a fosfora generator plays with AUDIO off
- **THEN** it still animates from its own clock and the tempo

#### Scenario: Drop slams Reticle
- **WHEN** the VJ plays Fosfora's Reticle and a drop lands after a riser
- **THEN** its brackets lock faster as the riser builds and flash on the frame of the drop
