## ADDED Requirements

### Requirement: Audio detail values in shaders
ISF shaders SHALL be able to read openVJ's audio detail values without declaring them: `AUDIO_BANDS_LO`, `AUDIO_BANDS_HI`, `AUDIO_EVENTS`, `AUDIO_SHAPE`, `AUDIO_KEY` and `AUDIO_CHROMA0` to `AUDIO_CHROMA2`. A shader that reads any of them SHALL be listed as audio-reactive. The README lists what each component holds.

#### Scenario: Layout
- **WHEN** a shader reads the values
- **THEN** `AUDIO_BANDS_LO` is (Sub bass, Bass, Low mid, Mid), `AUDIO_BANDS_HI` is (Upper mid, Presence, Brilliance, overall level), `AUDIO_EVENTS` is (Kick, Onset, flux, strongest pitch class as 0 to 11/12 from C), `AUDIO_SHAPE` is (Brightness, Noisiness, rolloff, bandwidth), `AUDIO_KEY` is (tonic as 0 to 11/12 from C, 1 for minor, confidence, place on the circle of fifths) and the three `AUDIO_CHROMA` values hold the 12 pitch classes from C, four each

#### Scenario: Shader with a kick
- **WHEN** an ISF generator scales a ring by `AUDIO_EVENTS.x`
- **THEN** it compiles and the ring jumps on kick drums

#### Scenario: Twelve-note display
- **WHEN** an ISF generator draws twelve bars from `AUDIO_CHROMA0`, `AUDIO_CHROMA1` and `AUDIO_CHROMA2`
- **THEN** the bars of the notes being played stand tallest

## MODIFIED Requirements

### Requirement: Ghost Arcade ISF names
openVJ SHALL accept ISF files written for Ghost Arcade: its audio values (`audioLevel`, `audioBass`, `audioMid`, `audioHigh`, `audioBeat`, `audioBeatPhase`, `audioBPM`, `audioSpectralCentroid`), its `sampleFFT` and `sampleWaveform` functions, `renderSize`, and files that redeclare built-in uniforms or set a precision. `audioSpectralCentroid` SHALL read the measured Brightness.

#### Scenario: Ghost Arcade effect
- **WHEN** an ISF filter that reads `audioBass` is added to a layer
- **THEN** it compiles and follows the bass band of the audio input

#### Scenario: Centroid
- **WHEN** a Ghost Arcade generator colours itself by `audioSpectralCentroid` and the music gets brighter
- **THEN** its colour shifts with the brightness of the sound
