# media-sources Specification

## Purpose

Clips play images, video files and built-in GPU generators.

## Requirements

### Requirement: Images
Clips SHALL play png, jpg, gif, webp and bmp images.

#### Scenario: Image clip
- **WHEN** a png is placed and launched
- **THEN** it shows on its layer for its duration

### Requirement: Video files
Clips SHALL play common video files (mov, mp4, mkv, webm, avi and others) decoded by FFmpeg, found on PATH, in /opt/homebrew/bin or in OPENVJ_FFMPEG_DIR. Video SHALL seek and play backwards for Bounce and Random.

#### Scenario: No FFmpeg
- **GIVEN** FFmpeg is not installed
- **WHEN** a non-DXV video is launched
- **THEN** loading that clip fails with an "is FFmpeg installed?" error, and images, generators and DXV still work

### Requirement: Built-in generators
openVJ SHALL ship GPU generators (Plasma, Tunnel, Bars, Rings, Noise, Kaleido, Gradient, Strobe, Checker), each with parameters and a speed, with Bars, Rings and Strobe locked to the BPM. New generators are planned for v0.4.

#### Scenario: Tempo-locked generator
- **WHEN** Strobe plays at 120 BPM
- **THEN** it flashes in time with the beat

### Requirement: ISF generators
openVJ SHALL play ISF files without an `inputImage` input as generator clips, listed in the browser's Sources tab after the built-in generators and grouped by their ISF categories, like the Sources list in Resolume. A generator's ISF inputs SHALL show as clip parameters with units, ranges and modulation, and SHALL be saved by name with the composition.

#### Scenario: Place a generator
- **WHEN** the VJ double-clicks an ISF generator in the Sources tab
- **THEN** a clip with that generator is placed in the selected slot, plays when launched, and its inputs show as parameters in the Clip panel

#### Scenario: Audio-reactive generator
- **GIVEN** an ISF generator that reads the bass level
- **WHEN** audio input is on and music plays
- **THEN** the generator reacts to the bass

#### Scenario: Missing generator
- **WHEN** a composition uses an ISF generator that isn't installed
- **THEN** the clip keeps its settings, shows as missing, and plays once the file is added

### Requirement: Generator folders
openVJ SHALL load ISF generators from the same folders as effects, with the same hot reload and error display.

#### Scenario: Drop in a generator
- **WHEN** the VJ copies a generator `.fs` file into `~/Documents/openVJ/Effects`
- **THEN** it appears in the Sources tab within about a second

### Requirement: Bundled Ghost Arcade shaders
openVJ SHALL ship Ghost Arcade's licence-clean ISF shaders with their AGPL-3.0 licence and credits, so its generators and effects are available on a fresh install. Shaders derived from Shadertoy, glslsandbox or other non-commercial sources SHALL NOT be bundled.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** the Ghost Arcade generators are listed in the Sources tab and its filters in the Effects tab

### Requirement: Shadertoy import
openVJ SHALL import a Shadertoy shader from its link or ID, using the VJ's own Shadertoy API key from Settings, or from pasted code without a key. Settings → Media SHALL hold the key. The import SHALL write an ISF file into `~/Documents/openVJ/Effects/Shadertoy/` with the shader's title, author, link and licence in its header, after which it plays like any folder generator. openVJ SHALL NOT bundle Shadertoy shaders, and Settings SHALL say that the import uses the Shadertoy.com API.

#### Scenario: Import by link
- **GIVEN** a Shadertoy API key in Settings
- **WHEN** the VJ pastes `https://www.shadertoy.com/view/XsXXDn` into Import from Shadertoy
- **THEN** the shader appears in the Sources tab under Shadertoy within about a second and can be placed in a slot

#### Scenario: Shader not public to the API
- **WHEN** the API doesn't return the shader
- **THEN** the dialog says the author hasn't made it available to the API and offers Paste code

#### Scenario: Paste code
- **WHEN** the VJ pastes a shader's Image code and its link without an API key
- **THEN** a generator with that code and credit is written and listed, and its channels read black

#### Scenario: Import again
- **WHEN** the VJ imports a shader that was imported before
- **THEN** its file is replaced with the new version

#### Scenario: Unsupported channels
- **WHEN** an imported shader reads a cubemap channel
- **THEN** the shader is still imported, that channel reads black, and the dialog names it

#### Scenario: Texture channel
- **WHEN** an imported shader reads one of Shadertoy's images, such as its noise textures
- **THEN** openVJ downloads the image into a `textures` folder next to the shader, and the shader reads it the right way up, repeating at the edges when Shadertoy's channel repeats

#### Scenario: Keyboard channel
- **WHEN** an imported shader reads the keyboard
- **THEN** it reads as no keys pressed

#### Scenario: Audio-reactive Shadertoy shader
- **GIVEN** an imported shader that reads a music channel
- **WHEN** it plays with audio input on
- **THEN** it reacts to openVJ's audio input as it does to music on Shadertoy

### Requirement: Open on Shadertoy
A clip or effect from an imported Shadertoy shader SHALL show an "Open on Shadertoy" link in its panel that opens the shader's page in the browser.

#### Scenario: Find the original
- **WHEN** the VJ clicks Open on Shadertoy in the panel of an imported shader's clip
- **THEN** the shader's Shadertoy page opens in the default browser

### Requirement: MilkDrop presets
openVJ SHALL play MilkDrop `.milk` presets as generator clips. A MilkDrop clip SHALL react to the audio input, follow the clip's speed, and have a Sensitivity parameter with modulation. openVJ SHALL NOT bundle MilkDrop presets.

#### Scenario: Audio-reactive preset
- **GIVEN** a MilkDrop clip playing
- **WHEN** audio input is on and music plays
- **THEN** the preset reacts as it does in MilkDrop, more strongly with a higher Sensitivity

#### Scenario: Broken preset
- **WHEN** a preset fails to load
- **THEN** the clip shows black and the clip panel shows the error

### Requirement: MilkDrop folder
openVJ SHALL load MilkDrop presets from `~/Documents/openVJ/MilkDrop` (subfolders included) and `OPENVJ_MILKDROP_DIR`, rescanned about once a second, and list them in the browser's MilkDrop tab with their subfolder and an Open folder button. Clips SHALL save the preset by its path inside the MilkDrop folder, or the full path for a file elsewhere.

#### Scenario: Place a preset
- **GIVEN** a `.milk` file in `~/Documents/openVJ/MilkDrop/Geiss`
- **WHEN** the VJ double-clicks it in the MilkDrop tab
- **THEN** a clip with that preset is placed in the selected slot and plays when launched

#### Scenario: Missing preset
- **WHEN** a composition uses a MilkDrop preset that isn't in the folder
- **THEN** the clip keeps its settings, shows as missing, and plays once the file is added

### Requirement: MilkDrop community pack
openVJ SHALL offer to download projectM's "Cream of the Crop" MilkDrop presets and the MilkDrop texture pack into the MilkDrop folder. It SHALL ask once, on a launch where the MilkDrop folder has no presets, and SHALL NOT ask again after the VJ declines. The Sources tab SHALL open the same offer on request.

#### Scenario: Accept on first launch
- **GIVEN** a fresh install with an empty MilkDrop folder
- **WHEN** openVJ starts and the VJ chooses Add the pack
- **THEN** the presets download into `MilkDrop/Cream of the Crop` with their textures, and appear in the library when unpacked

#### Scenario: Decline
- **WHEN** the VJ chooses No thanks
- **THEN** nothing is downloaded and the offer doesn't open on later launches

#### Scenario: Later
- **WHEN** the VJ clicks MilkDrop… in the Sources tab
- **THEN** the offer opens again, with the folder button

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

### Requirement: Bundled Vidvox and Gnomalab shaders
openVJ SHALL ship the ISF files it can load from Vidvox's ISF-Files collection and from Gnomalab's VDMX ISF Effects Suite, unchanged, each pack in its own folder with its MIT licence and credits, including the files that use a vertex shader, an ISF audio input or an extra image input. Files openVJ cannot load SHALL NOT be bundled.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** the library lists the packs Vidvox and Gnomalab, with Vidvox's generators in the Sources tab and both packs' effects in the Effects tab

#### Scenario: Imported picture
- **WHEN** the VJ adds a bundled effect that imports a picture, such as Vidvox's CRT mask
- **THEN** the effect draws with its picture

#### Scenario: Effect with a vertex shader
- **WHEN** the VJ adds the bundled Vidvox Edges, which comes with a vertex shader file
- **THEN** it draws the layer's edges
