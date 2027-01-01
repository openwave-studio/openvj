## ADDED Requirements

### Requirement: Fosfora effect files
openVJ SHALL load fosfora effect files (`.pfx`, with the `.wgsl` shaders they name) from the bundled shaders and the effect folders, unchanged, with hot reload and error reporting as for ISF files. A file that draws on its own SHALL be listed as a generator and one that reads the picture under it (`@backdrop`) as an effect. Its Float, Bool, Color and Point2D inputs SHALL be settings that map, save and copy like any effect's.

#### Scenario: Dropped in fosfora file
- **WHEN** a `.pfx` file and its shader are saved into the user's effects folder
- **THEN** it appears in Sources or Effects within about a second, under its name, with its inputs as settings

#### Scenario: Shader edited
- **WHEN** the VJ saves a change to a `.wgsl` file a playing fosfora clip uses
- **THEN** the clip picks the change up without being relaunched

#### Scenario: Needs particles
- **WHEN** a `.pfx` file has a particle section
- **THEN** it is reported with the other effect errors as needing GPU particles, and is not offered

### Requirement: Fosfora passes and finish
A fosfora file's passes, speed settings and finish (bloom, colour fringe, vignette, grain, tone mapping) SHALL run as the file describes. A file made as an overlay SHALL keep its transparency.

#### Scenario: Overlay over a video
- **WHEN** the VJ plays Fosfora's Reticle on a layer above a video clip
- **THEN** the video shows through everywhere the overlay draws nothing

#### Scenario: Fluid with feedback
- **WHEN** the VJ plays Fosfora's Sumi
- **THEN** its ink keeps flowing from frame to frame, as its pressure and velocity passes describe

### Requirement: Fosfora audio values
A fosfora file's shaders SHALL read openVJ's audio analysis and tempo clock through fosfora's own names: the seven narrow bands, level, kick, onset, flux, spectral shape, pitch classes and key, the beat and bar clocks, and the waveform, spectrum and spectrum-history pictures. Bands, kick, onset and flux SHALL follow the composition's Reactivity. Values openVJ does not measure SHALL read zero (stereo position: centred), and all SHALL read silence while there is no audio input.

#### Scenario: Bands drive Aurora
- **WHEN** the VJ plays Fosfora's Aurora with AUDIO on and a bass-heavy track
- **THEN** its lower curtains brighten with the bass and its upper ones with the highs

#### Scenario: No audio
- **WHEN** a fosfora generator plays with AUDIO off
- **THEN** it still animates from its own clock and the tempo

### Requirement: Bundled Fosfora pack
openVJ SHALL ship fosfora's pieces that need no GPU particles as the pack folder `fosfora`, unchanged, with fosfora's licence and author credited in THIRD_PARTY_NOTICES.md and Settings → About. A hand-picked few SHALL start in My library; the rest SHALL be in Discover.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** Discover lists the Fosfora pack and My library holds the picks
