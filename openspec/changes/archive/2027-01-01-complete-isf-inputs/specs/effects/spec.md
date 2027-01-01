## ADDED Requirements

### Requirement: Image inputs
An ISF file's image inputs other than `inputImage` SHALL each have a picker on the effect's card (and on the Clip tab for a generator) offering None, an image file, and the picture of any layer, any group or the composition, as the Layer Router lists them. The choice SHALL be saved with the composition and in effect presets. An input set to None, or whose file or layer is missing, SHALL read transparent black.

#### Scenario: Mask from a layer
- **GIVEN** a layer playing a black and white pattern
- **WHEN** the VJ adds Gnomalab's Pixel Repeat to another layer and picks the pattern's layer for its mask input
- **THEN** the effect is applied only where the pattern is white, and follows the pattern as it moves

#### Scenario: Lookup image from a file
- **WHEN** the VJ picks a PNG for a colour-lookup effect's image input
- **THEN** the effect recolours its layer with that picture, and does so again after the composition is saved and reopened

#### Scenario: Nothing picked
- **WHEN** an effect with an image input is added and its picker is left at None
- **THEN** the effect compiles and runs with a transparent picture for that input

### Requirement: Vertex shaders
An ISF file with a vertex shader file of the same name (`.vs`) beside it SHALL load with it: values the vertex shader passes on SHALL reach the fragment shader, and a vertex shader that moves the picture's corners SHALL move them. Saving a change to the `.vs` file SHALL reload the effect like a change to the `.fs` file. An error in the `.vs` file SHALL be shown like any other effect error.

#### Scenario: VDMX blur
- **WHEN** the VJ adds Vidvox's Soft Blur, which computes its sample positions in a vertex shader
- **THEN** the layer is blurred as in VDMX

#### Scenario: Moved corners
- **WHEN** the VJ adds Vidvox's 3d Rotate and turns its rotation
- **THEN** the layer's picture tilts in perspective

### Requirement: ISF audio inputs
An ISF input of type `audio` SHALL read the incoming sound's waveform and one of type `audioFFT` its spectrum, as pictures one row high, without a picker. Both SHALL read silence while there is no audio input.

#### Scenario: Spectrum generator
- **WHEN** the VJ plays Vidvox's FFT Spectrogram with AUDIO on
- **THEN** it draws the spectrum of the incoming sound

## MODIFIED Requirements

### Requirement: Effect folders
openVJ SHALL load ISF effects from `~/Documents/openVJ/Effects` (created on first launch), from the standard ISF folders `~/Library/Graphics/ISF` and `/Library/Graphics/ISF` on macOS, and from `OPENVJ_EFFECTS_DIR` when set, including subfolders, like Resolume's Extra Effects folder. ISF files without an `inputImage` input are generators and SHALL NOT be listed as effects. Files with other image inputs, a vertex shader file or ISF audio inputs SHALL load like any other.

#### Scenario: Drop in a shader
- **WHEN** the VJ copies `Glitch.fs` into `~/Documents/openVJ/Effects` and starts openVJ
- **THEN** Glitch is listed in the Effects tab after the built-in effects and can be added to any chain

#### Scenario: VDMX shaders
- **WHEN** ISF shaders are installed in `~/Library/Graphics/ISF`
- **THEN** the filters among them appear in the Effects tab without any setup

#### Scenario: Shader with a vertex file
- **WHEN** the VJ copies `Edges.fs` and `Edges.vs` into the effects folder
- **THEN** Edges is listed and works
