# effects Specification

## Purpose

GPU effects stack in chains on layers, groups and the composition, like Resolume's effect chains.

## Requirements

### Requirement: Effect chains
Every clip, layer, group and the composition SHALL have an effect chain. Each effect SHALL have Bypass, reorder, remove and a dry/wet mix. A clip's chain SHALL run before the clip reaches its layer, and travel with the clip when it is copied or moved.

#### Scenario: Reorder
- **WHEN** the VJ moves Blur above Edges in a layer's chain
- **THEN** the layer is blurred before edge detection

#### Scenario: Clip effect
- **GIVEN** a layer whose clip A has Mirror and clip B has no effects
- **WHEN** the VJ launches A and then B
- **THEN** A plays mirrored and B plays unprocessed, and during the transition each is processed on its own before the crossfade

### Requirement: Built-in effects
openVJ SHALL ship Color, Invert, Transform, Mirror, Kaleido, Pixelate, RGB Split, Wave, Posterize, Blur, Edges, Acuarela, Luma Key, Chroma Key, Trails, Strobe, Threshold, Tile, Slide, Bloom, Vignette and Infinite Zoom, added from the browser's Effects tab.

#### Scenario: Add an effect
- **WHEN** the VJ picks Mirror in the Effects tab and clicks a layer
- **THEN** Mirror is appended to that layer's chain

#### Scenario: Acuarela
- **WHEN** Acuarela is added after Edges on a layer
- **THEN** the edges smear and dissipate like watercolour over the following frames

### Requirement: Mappable parameters
Every effect parameter and the mix SHALL be mappable like any other parameter (see parameter-modulation).

#### Scenario: Audio-mapped mix
- **WHEN** an effect's mix is mapped to Bass
- **THEN** the effect fades in with the bass level

### Requirement: Effects are ISF files
Each effect SHALL be an ISF shader file (a JSON header and GLSL), with openVJ's own header keys for a stable id, display name, the Resolume effect types it replaces, and per-parameter units and wrapping.

#### Scenario: Varda shader
- **WHEN** an ISF file written for Varda, with its own `#version 450` and bindings, is loaded
- **THEN** it compiles and its parameters appear in the effect card

### Requirement: Multi-pass and feedback
Effects SHALL support several passes, sized render targets and persistent buffers that keep the previous frame's result.

#### Scenario: Feedback buffer
- **GIVEN** an effect with a persistent pass
- **WHEN** a frame renders
- **THEN** the pass can read what it wrote on the previous frame

### Requirement: 16-bit mixing
Mixing and effects SHALL run in 16-bit float, while output, preview and thumbnails are 8-bit.

#### Scenario: Smooth feedback
- **WHEN** a feedback effect fades a trail over many frames
- **THEN** it fades smoothly without 8-bit banding

### Requirement: Parameters in real units
Effect parameters SHALL show and save in their real units (degrees, %, px, named choices), saved by name so effect updates don't scramble saved compositions.

#### Scenario: Rotation in degrees
- **WHEN** the VJ sets a Transform rotation
- **THEN** the card shows degrees, and an angle mapped to a tempo shape wraps around instead of jumping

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

### Requirement: Hot reload
openVJ SHALL notice new, changed and deleted effect files while running, within about a second, and update the Effects tab and every chain that uses them without a restart. Parameter values SHALL survive a reload.

#### Scenario: Edit a shader live
- **GIVEN** a folder effect is in a layer's chain
- **WHEN** the VJ saves a change to its `.fs` file
- **THEN** the layer shows the new shader on the next frames and the effect's parameter values are kept

### Requirement: Effect errors
An effect file that fails to parse or compile SHALL be listed in the Effects tab, dimmed, with the error, and SHALL NOT be addable. A chain that already holds it SHALL pass video through until the file is fixed.

#### Scenario: Broken shader
- **WHEN** a file in the effects folder has a GLSL error
- **THEN** the Effects tab shows it dimmed with the compiler message, and the rest of the effects work

### Requirement: Effect ids from folders
A folder effect's id SHALL be its `OPENVJ.ID` header key, or else its file name without `.fs`. A folder file SHALL NOT replace a built-in effect, and when two folder files share an id the one from the earlier folder wins; the other is listed as an error.

#### Scenario: Missing on another machine
- **WHEN** a composition that uses a folder effect opens on a machine without that file
- **THEN** the effect keeps its saved settings and passes video through, and starts working once the file is added

### Requirement: Ghost Arcade ISF names
openVJ SHALL accept ISF files written for Ghost Arcade: its audio values (`audioLevel`, `audioBass`, `audioMid`, `audioHigh`, `audioBeat`, `audioBeatPhase`, `audioBPM`, `audioSpectralCentroid`), its `sampleFFT` and `sampleWaveform` functions, `renderSize`, and files that redeclare built-in uniforms or set a precision. `audioSpectralCentroid` SHALL read the measured Brightness.

#### Scenario: Ghost Arcade effect
- **WHEN** an ISF filter that reads `audioBass` is added to a layer
- **THEN** it compiles and follows the bass band of the audio input

#### Scenario: Centroid
- **WHEN** a Ghost Arcade generator colours itself by `audioSpectralCentroid` and the music gets brighter
- **THEN** its colour shifts with the brightness of the sound

### Requirement: Clip and layer Transform
Every clip and layer SHALL have a fixed Transform at the top of its card with Position X/Y in pixels, Scale and Scale W/H in %, Rotation X/Y/Z in degrees and Anchor X/Y, applied before that clip's or layer's effects. A Transform left at its defaults SHALL cost no render pass.

#### Scenario: Zoomed clip
- **WHEN** the VJ sets a clip's Scale to 150%
- **THEN** that clip plays zoomed in while other clips on the layer stay full-frame

#### Scenario: Tilt
- **WHEN** the VJ sets a layer's Rotation X to 30°
- **THEN** the layer tilts back in perspective

### Requirement: Synesthesia audio names
openVJ SHALL accept Synesthesia's audio, beat and coordinate uniform names in ISF files (`syn_BassLevel`, `syn_BassHits`, `syn_BassTime`, `syn_OnBeat`, `syn_BPMSin4`, `syn_Spectrum`, `_uvc` and the rest of the family), with Synesthesia's Mid, MidHigh and High bands mapped onto openVJ's Low mid, High mid and Treble. The full list is in the README.

#### Scenario: Shader written for Synesthesia
- **WHEN** an ISF generator scales its rings by `syn_BassHits` and spins with `syn_BassTime`
- **THEN** it compiles in openVJ and the rings jump on kicks and spin faster while the bass is loud

### Requirement: Real spectrum for Ghost Arcade
Ghost Arcade's `sampleFFT` and `sampleWaveform` SHALL read the real spectrum and waveform.

#### Scenario: Waveform shader
- **WHEN** a Ghost Arcade generator that draws `sampleWaveform` plays with AUDIO on
- **THEN** it draws the incoming waveform instead of a flat line

### Requirement: Shadertoy names
openVJ SHALL accept Shadertoy code in ISF files: a `mainImage` function instead of `main`, and Shadertoy's `iTime`, `iTimeDelta`, `iFrame`, `iResolution`, `iDate`, `iMouse`, `iChannelTime`, `iChannelResolution` and `iSampleRate` uniforms. A sound channel SHALL read openVJ's audio as Shadertoy's 512×2 spectrum and waveform texture. Shadertoy buffers SHALL run as persistent passes in Shadertoy's order.

#### Scenario: Hand-copied shader
- **WHEN** the VJ saves a Shadertoy Image tab's code as `Clouds.glsl` in the Effects folder
- **THEN** it is listed as a generator and plays

#### Scenario: Feedback buffer
- **GIVEN** an imported shader whose Buffer A reads itself
- **WHEN** it plays
- **THEN** Buffer A sees its previous frame, as on Shadertoy

### Requirement: Shadertoy shaders as effects
A Shadertoy shader whose first channel is a video or webcam input SHALL import as an effect, with that channel fed by the clip, layer or group it is applied to.

#### Scenario: Shadertoy filter
- **WHEN** the VJ imports a shader that distorts its webcam channel
- **THEN** it is listed in the Effects tab and distorts the layer it is added to

### Requirement: Imported images
ISF files SHALL be able to read images listed under `IMPORTED`, PNG or JPEG, with paths relative to the file. An image that can't be read SHALL read transparent and be reported once.

#### Scenario: Noise texture
- **GIVEN** an ISF file whose header imports `textures/noise.png`
- **WHEN** it plays
- **THEN** it samples that image, and starts using it as soon as the file appears if it was missing

### Requirement: Keying effects
Luma Key SHALL make pixels below a brightness threshold transparent, with softness and invert. Chroma Key SHALL make pixels near a key colour transparent, with tolerance, softness and spill suppression. Both SHALL keep the alpha they produce, so the layer's blend mode shows what is below.

#### Scenario: Green screen
- **GIVEN** a clip of a dancer on green with Chroma Key set to green
- **WHEN** it plays on a layer above a generator
- **THEN** the dancer shows over the generator, without a green fringe

### Requirement: Time effects
Trails SHALL blend each frame over the previous result with a feedback amount, using a persistent buffer. Strobe SHALL flash the image to a colour at a rate set in beats (following the tempo) or in Hz.

#### Scenario: Strobe on the beat
- **GIVEN** Strobe with a rate of 1/4 beat at 128 BPM
- **THEN** it flashes four times per beat, in phase with the beat indicator

### Requirement: Effect menu
Every effect card SHALL have a menu in its header with Copy, Paste after, Paste settings, Duplicate, Reset to defaults, the presets saved for that effect type and Save preset…, like the menu in a Resolume effect's header. The fixed Transform cards SHALL offer Copy, Paste settings and Reset to defaults. Every action SHALL be one undo step.

#### Scenario: Reset
- **WHEN** the VJ picks Reset to defaults on a Blur whose radius is mapped to Bass
- **THEN** the Blur's values go back to their defaults, the mapping is removed, and Cmd+Z brings them back

### Requirement: Copy and paste effects
Copy SHALL put the effect, with its values, mappings, mix and bypass, on openVJ's clipboard. Paste after SHALL insert a copy after the card it was picked on, in any chain of any clip, layer, group or the composition. Paste settings SHALL replace the values of an effect of the same type and SHALL NOT be offered for a different type. The chain header SHALL offer Copy chain and Paste, which appends the copied effect or chain. A pasted effect SHALL have its own feedback buffers.

#### Scenario: Move a look between clips
- **GIVEN** clip A has Edges then Acuarela, tuned
- **WHEN** the VJ picks Copy chain on clip A's effects and Paste on clip B's effects
- **THEN** clip B gets Edges then Acuarela with the same values, and changing B's Acuarela doesn't change A's

#### Scenario: Paste settings only on the same type
- **GIVEN** a Bloom is on the clipboard
- **WHEN** the VJ opens the menu of a Blur
- **THEN** Paste settings is dimmed and Paste after is available

#### Scenario: Copy a Transform
- **WHEN** the VJ copies clip A's Transform and picks Paste settings on clip B's Transform
- **THEN** clip B gets A's position, scale and rotation

### Requirement: Effect shortcuts
Clicking an effect card's header SHALL select it, shown with an accent border. While an effect is selected, Cmd+C SHALL copy it, Cmd+V SHALL paste after it and Cmd+D SHALL duplicate it (Ctrl on Linux and Windows). With no effect selected these keys SHALL do nothing to effects.

#### Scenario: Duplicate with the keyboard
- **WHEN** the VJ clicks the header of a layer's Mirror and presses Cmd+D
- **THEN** a second Mirror with the same values appears right after it and is selected

### Requirement: Effect presets
Save preset… SHALL save the effect's values, mappings and mix under a name the VJ types, as a preset of that effect type, like Resolume's effect presets. The effect's menu SHALL list the presets of its type by name, and picking one SHALL apply its values to that effect. A preset is a copy: later changes to the effect SHALL NOT change the preset, and saving under an existing name SHALL replace that preset.

#### Scenario: Keep a look
- **GIVEN** the VJ tuned an Acuarela and saved it as "Wet edges"
- **WHEN** the VJ adds Acuarela to another clip and picks "Wet edges" in its menu
- **THEN** the new Acuarela gets the saved values

#### Scenario: Missing parameter
- **GIVEN** a preset saved before the effect gained a new parameter
- **WHEN** the preset is applied
- **THEN** the saved parameters take their saved values and the new one keeps its default

### Requirement: Chain presets
The chain header SHALL offer Save chain as preset… and a list of saved chain presets; picking one SHALL append its effects to the chain.

#### Scenario: Reuse a stack
- **GIVEN** a saved chain preset "Watercolour" with Edges and Acuarela
- **WHEN** the VJ picks it on a layer that has Mirror
- **THEN** the layer's chain becomes Mirror, Edges, Acuarela

### Requirement: Effect preset files
Effect presets SHALL be saved as JSON files with the `.ovjfx` extension, in `~/Documents/openVJ/Presets/Effects/<effect name>/` for one effect and `~/Documents/openVJ/Presets/Effects/Chains/` for chains, with values saved by parameter name. Files added to these folders SHALL be listed the next time a menu opens. A file saved by a newer openVJ or that doesn't parse SHALL be skipped.

#### Scenario: Share a preset
- **WHEN** the VJ copies `Wet edges.ovjfx` into another Mac's `~/Documents/openVJ/Presets/Effects/Acuarela/`
- **THEN** "Wet edges" is listed in Acuarela's menu there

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

### Requirement: X-Ray effect
openVJ SHALL ship an X-Ray effect that finds one face in its clip's picture, follows the head, and draws glowing anatomy layers over it (after the X-Ray Mirror web page): Skull, Brain, Muscles, Eyes and a Head outline, each with its own switch. With no face in the picture the effect SHALL pass the picture through unchanged.

#### Scenario: Skull over a camera
- **GIVEN** a camera clip showing the VJ's face, with X-Ray in its effect chain
- **WHEN** the VJ turns their head
- **THEN** a glowing skull and brain stay over the head and turn with it, and the jaw opens when the VJ opens their mouth

#### Scenario: No face
- **WHEN** nobody is in front of the camera
- **THEN** the clip plays as it would without the effect

#### Scenario: Layers
- **WHEN** the VJ switches Skull off and Muscles on
- **THEN** the skull disappears and the face muscles are drawn

### Requirement: X-Ray settings
The X-Ray effect SHALL have Brightness, Real me (how much of the real face shows through the layers), Feather and Size, mappable like any effect parameter.

#### Scenario: Real me
- **WHEN** the VJ turns Real me down to zero
- **THEN** the real face is hidden behind a dark head shape and only the layers show

### Requirement: X-Ray follows the beat
The X-Ray effect SHALL have Beat glow and Bass glow, which brighten the layers on each beat and with the bass level, and Throb, which makes the layers swell on each beat.

#### Scenario: Beat glow
- **GIVEN** X-Ray on a camera clip with Beat glow up, at 120 BPM
- **THEN** the skull flashes twice a second and fades between beats

### Requirement: Built-in face tracking
Face tracking for X-Ray SHALL run inside openVJ from model files that ship with it, without a network connection and without sending video anywhere. It SHALL run off the render thread, so the output frame rate does not depend on tracking speed, and only while an X-Ray effect is on screen. It SHALL work on pictures that reach openVJ as frames in memory: cameras, Syphon inputs, images and FFmpeg-decoded videos.

#### Scenario: Slow tracker
- **WHEN** tracking a frame takes longer than rendering one
- **THEN** the output keeps its frame rate and the layers follow the head slightly late

#### Scenario: No X-Ray in use
- **WHEN** no X-Ray effect is on screen
- **THEN** no face tracking runs

### Requirement: Render resolution per clip
A generator clip (built-in, ISF, MilkDrop or Shapes) SHALL have a Resolution setting: Full, Half or Quarter of the composition size, Full by default. The clip SHALL be drawn at that size and scaled up smoothly to fill its layer, so its effects, blend and position are unchanged. The setting SHALL be saved with the composition and travel with the clip when it is copied or added to a playlist.

#### Scenario: Heavy generator at half size
- **WHEN** the VJ sets a generator clip's Resolution to Half on a 1920×1080 composition
- **THEN** the generator is drawn at 960×540, fills the layer as before, and the layers above and below stay at full size

#### Scenario: Default
- **WHEN** a composition saved before this setting existed is opened
- **THEN** every clip plays at Full resolution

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

### Requirement: Transition files
openVJ SHALL load two kinds of file as transitions, from the bundled shaders and the effect folders, with hot reload and error reporting as for effects: an ISF file with image inputs `startImage` and `endImage` and a float input `progress` (the ISF convention), and a gl-transitions `.glsl` file, used as written. Transitions SHALL be listed only in the Transition picker, never with effects or sources.

#### Scenario: ISF transition
- **WHEN** an ISF file with `startImage`, `endImage` and `progress` inputs is in an effect folder
- **THEN** it is offered as a transition, not as an effect, and `progress` is driven by the transition rather than shown as a setting

#### Scenario: Needs a third picture
- **WHEN** a transition file reads a displacement or luma map that openVJ can't supply
- **THEN** it is reported with the other effect errors and not offered

### Requirement: gl-transitions settings
A gl-transitions file's `uniform` lines SHALL become its settings, with the default from the `// = value` comment and the range, colour picker and label from its `@range`, `@color` and `@param` comments.

#### Scenario: Dropped in gl-transitions file
- **WHEN** a gl-transitions `.glsl` file is saved into the user's effects folder
- **THEN** it appears in the Transition picker within about a second, under its file name, with its uniforms as settings

### Requirement: Extra image inputs by name
Every image input of an ISF file SHALL be readable in the shader under its own name with the same `IMG_*` helpers as `inputImage`. An image input nobody supplies a picture for SHALL read as transparent.

#### Scenario: Two pictures
- **WHEN** a transition file samples `startImage` and `endImage`
- **THEN** it reads the outgoing and the incoming clip

### Requirement: Bundled transition packs
openVJ SHALL ship the gl-transitions collection (MIT, with the two BSD-licensed files keeping their notices) as the pack folder `gl-transitions`, every file that compiles and needs no extra picture, unchanged, and the Vidvox pack's wipes and dissolves. Their licences and authors SHALL be credited in THIRD_PARTY_NOTICES.md and Settings → About.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** the Transition picker lists the picks first and the rest of the bundled transitions under them

### Requirement: Fosfora effect files
openVJ SHALL load fosfora effect files (`.pfx`, with the `.wgsl` shaders they name) from the bundled shaders and the effect folders, unchanged, with hot reload and error reporting as for ISF files. A file that draws on its own SHALL be listed as a generator and one that reads the picture under it (`@backdrop`) as an effect. Its Float, Bool, Color and Point2D inputs SHALL be settings that map, save and copy like any effect's.

#### Scenario: Dropped in fosfora file
- **WHEN** a `.pfx` file and its shader are saved into the user's effects folder
- **THEN** it appears in Sources or Effects within about a second, under its name, with its inputs as settings

#### Scenario: Shader edited
- **WHEN** the VJ saves a change to a `.wgsl` file a playing fosfora clip uses
- **THEN** the clip picks the change up without being relaunched

#### Scenario: Needs particles
- **WHEN** a `.pfx` file's particle section asks for a Gaussian-splat scene, a video, a camera or a 3D model
- **THEN** it is reported with the other effect errors, saying what it needs, and is not offered

### Requirement: Fosfora passes and finish
A fosfora file's passes, speed settings and finish (bloom, colour fringe, vignette, grain, tone mapping) SHALL run as the file describes. A file made as an overlay SHALL keep its transparency.

#### Scenario: Overlay over a video
- **WHEN** the VJ plays Fosfora's Reticle on a layer above a video clip
- **THEN** the video shows through everywhere the overlay draws nothing

#### Scenario: Fluid with feedback
- **WHEN** the VJ plays Fosfora's Sumi
- **THEN** its ink keeps flowing from frame to frame, as its pressure and velocity passes describe

### Requirement: Fosfora audio values
A fosfora file's shaders SHALL read openVJ's audio analysis and tempo clock through fosfora's own names: the seven narrow bands, level, kick, onset, flux, spectral shape, zero-crossing rate, build-up, drop, pitch classes, key, the beat and bar clocks, and the three audio pictures. Bands, kick, onset and flux SHALL follow Reactivity. Values openVJ does not measure SHALL read zero (stereo position: centred), and all SHALL read silence with no audio input.

#### Scenario: Bands drive Aurora
- **WHEN** the VJ plays Fosfora's Aurora with AUDIO on and a bass-heavy track
- **THEN** its lower curtains brighten with the bass and its upper ones with the highs

#### Scenario: No audio
- **WHEN** a fosfora generator plays with AUDIO off
- **THEN** it still animates from its own clock and the tempo

#### Scenario: Drop slams Reticle
- **WHEN** the VJ plays Fosfora's Reticle and a drop lands after a riser
- **THEN** its brackets lock faster as the riser builds and flash on the frame of the drop

### Requirement: Bundled Fosfora pack
openVJ SHALL ship fosfora's pieces as the pack folder `fosfora`, with fosfora's licence and author credited in THIRD_PARTY_NOTICES.md and Settings → About: the shader pieces, the particle simulations and the Lattice pieces, unchanged except that the pictures some particle pieces are made of MAY be scaled down. A hand-picked few SHALL start in My library; the rest SHALL be in Discover.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** Discover lists the Fosfora pack and My library holds the picks

### Requirement: Fosfora particle pieces
openVJ SHALL run the `particles` section of a fosfora effect file as written: the simulation shader it names, its emitter, lifetime curves, colours, trails and way of drawing, at the particle count the file asks for times the Particles quality. The particles SHALL be drawn over the file's passes and under its finish. The simulation SHALL read the same audio values as the file's other shaders.

#### Scenario: Particle piece as a clip
- **WHEN** the VJ drops Fosfora's Murmur on a clip slot and triggers it
- **THEN** its flock moves over its background, and reacts to the music with AUDIO on

#### Scenario: Picture made of particles
- **WHEN** the VJ plays Fosfora's Raster
- **THEN** its picture appears built from particles, which scatter and return with the music

#### Scenario: Lattice
- **WHEN** the VJ plays one of Fosfora's Lattice pieces
- **THEN** a 3D cellular automaton grows and is shown as a lit volume

#### Scenario: Simulation shader edited
- **WHEN** the VJ saves a change to the simulation shader of a playing particle piece
- **THEN** the clip picks the change up without being relaunched

### Requirement: Particles quality
Settings SHALL offer a Particles quality (Low, Medium, High, Ultra) that scales every particle piece's count, defaulting to High, which is the count each file asks for. Thumbnails and previews SHALL use a small fixed count.

#### Scenario: Slower machine
- **WHEN** the VJ sets Particles to Low
- **THEN** particle pieces restart with fewer particles and the frame rate recovers
