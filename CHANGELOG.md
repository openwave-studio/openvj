# Changelog

All notable changes to openVJ are listed here. Versions follow [Semantic Versioning](https://semver.org); until 1.0, a minor version may change file formats.

Each version's section is also its GitHub release notes: `scripts/release-notes.sh <version>` prints them, and the release workflow sets them, with the title "openVJ v<version>", when a release is published. Add a section here before tagging a version.

## [Unreleased]

### Under the hood

- The render engine was rebuilt around one interface for everything that makes or changes a picture. It can now run on its own thread, draw 3D and compute steps, and take new kinds of visuals (shader transitions, particle systems, other effect formats) without changes to the mixer.

### Audio

- A finer audio analysis beside the four bands: seven narrow bands, **Kick** (kick drums, not bass notes, using fosfora's trained kick model), **Onset**, **Brightness**, noisiness, the 12 pitch classes and the **musical key**. It runs about 90 times a second whatever the frame rate.
- New **AUDIO DETAIL** sources in every map ▾ menu: Kick, Onset, Sub bass, Air, Brightness, Note and Key. Note and Key follow the circle of fifths, so mapped to a hue, keys that mix well give neighbouring colours.
- The Composition tab shows Kick and Onset lamps and the detected key with its Camelot code.
- ISF shaders can read the new values (`AUDIO_BANDS_LO`, `AUDIO_BANDS_HI`, `AUDIO_EVENTS`, `AUDIO_SHAPE`, `AUDIO_KEY`, `AUDIO_CHROMA0`–`2`), and Ghost Arcade's `audioSpectralCentroid` now reads the measured brightness.

### Fosfora

- openVJ now reads **fosfora effect files** (`.pfx` with their WGSL shaders) as they are: the format of [fosfora](https://github.com/kevinraymond/fosfora) by Kevin Raymond, an audio-reactive visual engine. A file's settings map like any parameter, and its passes, feedback, bloom and tone mapping run as its author wrote them, fed by openVJ's audio analysis and tempo clock.
- A new bundled pack, **Fosfora**: 22 generators (Aurora, Tunnel, Storm, Chromatica, Lumen's glowing lights, the Sumi ink fluid, Protea's growing cells, Frost, Shards, Strata's sound landscape, the Beam oscilloscope, seven beat-locked overlays that keep their transparency, and more) and 3 effects that read the layer under them (Fluvid, a fluid stirred by motion in the picture; Limn, a living outline; Intarsia). Seven start in My library, the rest are in Discover.
- Fosfora's pieces now feel the music's **build-up and drop**. openVJ follows the tension of a riser and marks the drop when the beat comes back, with fosfora's own detector: Astrolabe, Bezel, Fenestra, Reticle and Tessera tighten and speed up through a build-up and slam on the drop, and Intarsia and Limn flash on it. Beam and Frost now follow how hissy the sound is (the zero-crossing rate). It works at any input level.
- **Build-up** and **Drop** are also sources in every map ▾ menu, under AUDIO DETAIL: map a zoom to Build-up to push in through a riser, or a flash to Drop.
- Drop your own `.pfx` files into an effects folder, in fosfora's layout or with the shaders next to them; saving a shader reloads the piece.
- **GPU particles**: openVJ now runs the `particles` section of a fosfora file, on a particle system adapted from fosfora's own code. That brings 32 more pieces into the Fosfora pack: 24 particle simulations (Murmur's flock, Flux, Cymatics, Symbiosis, Tesla, Turing, Polycephalum's slime mould, Raster, Pegboard, Etch and Morph's pictures made of particles, and more) and the eight Lattice 3D cellular automata, with Helix, drawn as lit volumes. Murmur, Flux, Cymatics, Tesla, Symbiosis and Lattice Clouds start in My library.
- **Settings › Output › Particles** (Low, Medium, High, Ultra) sets how many particles the pieces use. High is what each piece was made for, up to two million; go lower if the frame rate drops.
- Splat, fosfora's Gaussian-splat piece, isn't included yet.

### Transitions

- **Shader transitions** between clips: the Clip tab's Transition picker now lists 560 of them after Layer, Cut, Crossfade and Fade out, then in, with 24 picks first and a search box. Wipes, pushes, cube turns, page curls, zooms, ripples, glitches and many more, from the [gl-transitions](https://gl-transitions.com) collection (495) and the Vidvox pack (65).
- A transition's settings (direction, colours, counts) show under Length, are saved with the clip and can be mapped to audio or tempo.
- Add your own: a gl-transitions `.glsl` file, or an ISF file with `startImage`, `endImage` and `progress` inputs, in an effects folder shows up in the picker, with hot reload.
- A clip whose transition file is missing comes in with a crossfade of the same length.

### Effects

- **Picture inputs on effects**: an ISF effect that takes a second picture (a mask, a displacement or flow map, a colour lookup) shows a picker for it on its card: None, an image file, or the picture of any layer, group or the composition. That brings in the rest of the Gnomalab pack (flow map, masked pixel sort, slit-scan) and Vidvox's Layer Mask, Displace, Color Relookup, Trail Mask, Light Leak and more.
- ISF files can come with a **vertex shader** (a `.vs` file beside the `.fs`) and can read the sound through ISF's own `audio` and `audioFFT` inputs. That brings in 45 more Vidvox shaders: Soft Blur, Fast Blur, Bloom, Glow, Gloom, Edges, Neon, Sketch, Emboss, Sharpen, Unsharp Mask, Lens Flare, 3d Rotate, Thermal Camera, Life, FFT Spectrogram, Radial Spectrogram, Waveform Displace and more.
- Two more bundled shader packs: **Vidvox** (254 ISF effects and generators from the collection VDMX ships, such as ASCII Art, Bad TV, VHS Glitch, halftones, Slit Scan and CRT masks) and **Gnomalab** (24 glitch effects: pixel sorting, datamosh, pixel melt, XOR corruption). They show up in Discover as not reviewed.
- Copy and paste effects and their settings: a **⋯** menu on every effect card (Copy, Paste after, Paste settings, Duplicate, Reset to defaults) and on each chain (Copy chain, Paste), plus Cmd+C, Cmd+V and Cmd+D on a selected card. A clip's Transform can be copied onto another clip's.
- **Effect presets** and **chain presets**, saved as `.ovjfx` files in `~/Documents/openVJ/Presets/Effects`.
- **X-Ray**: follows a face in a camera, Syphon, video or image clip and draws a glowing skull, brain, muscles, eyes and head outline over it, flashing and swelling with the beat. Face tracking is built in and runs on your computer only. After X-Ray Mirror by Hashem Al-Ghaili.
- Twelve analogue looks in a new **Retro** category, ported from Dmitry Kurash's [vhs-productions](https://github.com/dmitrykurash/vhs-productions) (MIT): **VHS Tape**, **CRT** (slot mask, aperture grille, portable set, deep scan lines or a monochrome monitor), **Weak Signal**, **Static**, **Vertical Roll**, **Sync Tear**, **Digital Glitch**, **Ordered Dither**, **Halftone**, **Thermal Camera**, **Colourizer** and **Lens Finish**.

### Generators

- **Resolution** on generator clips (Clip tab): Full, Half or Quarter of the composition size. A heavy shader or MilkDrop preset is drawn smaller and scaled up smoothly to fill its layer, while everything else stays at full size.
- **Shapes**: up to 4,096 copies of a shape in a Grid, Hex, Circle, Polar, Spiral or Sphere layout, coloured from the active colour pool, with a tempo wave that travels through the copies and moves their scale, spin, opacity and distance from the centre. A PNG logo can be the shape, and colours can come from a chosen pool, an image or another layer's picture.

### Colour pools

- A composition holds **colour pools**: weighted palettes of 2 to 8 colours, with one active pool, edited on the Composition tab, made from an image, and stepped through from MIDI, a key or OSC.

### Parameters

- A **Noise loop** tempo shape in the map menu: a smooth, irregular movement that repeats exactly every cycle, so it loops on the phrase.

### Output

- **Syphon outputs for layers and groups**: right-click a layer or group and choose **Send to Syphon**, and other apps can pick "openVJ - Layer 2" next to the mix. The picture is the layer with its effects and transparency, before its fader, so a hidden layer can feed another app. Nothing is sent until an app connects.

### Performance

- Copying many files into the MilkDrop or effects folder, or installing the MilkDrop pack, no longer freezes the picture about once a second: the browser now updates once, when the folder has stopped changing.
- Click the fps readout in the status bar to record frame times, and click it again to save a report in `~/Documents/openVJ/Performance`: how evenly frames come out, how much of each frame goes to the visuals and how much to the interface, and the longest stalls.

## [0.2.0] - 2026-11-27

Four layouts to perform with, a library to sort hundreds of visuals, MilkDrop and Shadertoy, MIDI learn, OSC, undo, and more of Resolume's blend modes, effects and mapping.

### Layouts

- A layout menu at the top left (Cmd+1 to 4) switches between **Mixer**, **Player**, **Synthesis** and **Discover**, as in openDJ. Switching never interrupts the output.
- **Player**: an automix player that plays named playlists of presets (a generator with its values, mappings, Transform and effects), each for some bars, seconds or until the song changes, with openDJ's LENGTH and STYLE transitions, Previous, Next, Shuffle, thumbnails with hover previews and an Edit mode.
- **Synthesis**: perform one visual laid out like a synth, with knobs for the source, each clip effect and the output, 8 macros per visual, META controls on the layer (colour, mirror, limit colours, alpha), lock, undo, default and random per section, and a media overlay with its own browser.
- **Discover**: sort new sources before a show without touching the output. Randomize the unlocked parameters, set intensity, crates and tags, then keep, save as a preset, skip or mark unwanted, all from the keyboard.

### Library and sources

- Built-in effects and generators added by a newer openVJ (X-Ray, the Retro effects) show in **My library** right away instead of waiting in Discover.
- The Sources and Effects tabs no longer have a **Discover** chip listing every source you haven't reviewed (over 10,000 with the MilkDrop pack), and the expanded library drops its Discover and Everything rows. Those sources are sorted in the **Discover** layout (Cmd+4), and their thumbnails now render only when Discover shows them instead of all in the background.
- The **INPUTS** row (Layer Router, cameras, Syphon servers, **Refresh**) is now at the top of the Sources tab, so it can't fall off the bottom of the window on a small screen.
- One library for generators, effects, MilkDrop presets, Shadertoy imports and presets, with kept, not reviewed and unwanted, favorites, intensity, tags and crates.
- The Sources and Effects tabs show it as a thumbnail grid (thumbnails render in the background and are cached), with search, filters and click to preview. **Tab** opens an expanded library over the grid.
- Drag and drop: sources onto slots and layers, effects onto clips, layers and chains, clips between slots (Ctrl copies), and files straight from the Finder.
- **MilkDrop presets** play as generator clips, and on first launch openVJ offers to download projectM's Cream of the Crop pack.
- **Import from Shadertoy**: paste a link or code and it becomes an ISF generator or effect, with its buffers, sound and textures.
- **Layer Router**: a source that shows another layer, a group or the composition, as in Resolume.
- Saved presets (`.ovjpreset`) and playlists (`.ovjplaylist`).

### Mixing and effects

- 10 more blend modes, as in Resolume: Soft Light, Hard Light, Dodge, Burn, Exclusion, Luma Key, Mask, Mask Inverted, Stencil and Silhouette, imported from `.avc` by name.
- 10 more effects: Luma Key, Chroma Key, Trails, Strobe, Threshold, Tile, Slide, Bloom, Vignette and Infinite Zoom.
- Clip **Autopilot** (next, previous, random, first or last clip when a clip ends) and **trigger styles** Normal, Toggle and Piano, with MIDI velocity.
- **Undo and redo** (Cmd+Z, Cmd+Shift+Z) for every edit to the composition, without restarting what is playing.

### Control and sync

- **MIDI learn**: Cmd+M or MAP, click a control, move a knob. Min, max and Fader, Toggle, Press or Hold behaviour.
- **OSC control** with Resolume's addresses (input on port 7000, output on 7001), so TouchOSC layouts made for Resolume work. OSC addresses can be learned too.
- **openDJ link**: follows openDJ's beat, phrases, tracks and key over OSC, shown in the toolbar.
- **MIDI clock**: CLOCK next to LINK follows the tempo and Start/Stop of a groovebox, drum machine or DAW.
- Synesthesia-style audio reactivity: hits, presence and audio clocks per band, a spectrum, Synesthesia's `syn_*` names in ISF files, and a Reactivity control.
- More tempo shapes (Triangle, Ramp down, Random, Smooth random), with phase and restart on launch.

### Output

- One output window per screen, each sent to its own display.
- Edit warp grids in the mapping window (linear or bezier), with outlines on the output while editing.
- Soft edge between overlapping slices for blended projectors, and brightness, contrast and colour per screen and slice, imported from Resolume presets.

### Mac app

- The window has no title bar: the top bar moves it.

### Known limits

- Video clips still play without their audio track, and there are no image sequences yet.
- Learned MIDI mappings can't be exported as a Resolume preset, and there's no controller LED feedback. Clip parameters, clip effects and group controls can't be mapped to MIDI or OSC yet.
- Only DXV and HAP decode on the GPU.

## [0.1.0] - 2026-11-09

The first release of openVJ: an open-source, layer-based VJ mixer for macOS, modelled on Resolume.

### Mixing

- Clip grid with decks (tabs, like Resolume's), columns and layers. Launch clips and whole columns by click or with the `1`–`9` keys.
- Layers with opacity, 9 blend modes, bypass, solo, clear and a crossfade transition time.
- Layer groups with their own opacity, blend mode, bypass, solo and effect chain.
- A crossfader with A and B sides, linear or full-in-the-middle curve.
- Clip playback modes (Loop, Bounce, Random, Play once & clear, Play once & hold) and beat sync from ¼ to 256 beats.
- GPU mixing in 16-bit float, with live thumbnails in the grid, a Preview and an Output monitor.

### Sources

- 9 built-in GPU generators, and 345 ISF generators from the [Ghost Arcade](https://github.com/riskcapital/ghost-arcade) pack, bundled.
- Images, and video through a bundled, decode-only FFmpeg. Resolume DXV and HAP (all variants) decode on the GPU as compressed textures.
- Cameras, capture cards and virtual cameras, picked at the best format automatically.
- Syphon input from Synesthesia, TouchDesigner, VDMX and any other Syphon server.

### Effects

- 12 built-in GPU effects, including Acuarela (watercolour smoke, rebuilt from Resolume's Wire patch), stacked in chains on clips, layers, groups and the composition, each with bypass and a dry/wet mix.
- A fixed Transform on every clip and layer, like Resolume's: position, scale, 3D rotation and anchor.
- Effects are ISF shader files with multi-pass and feedback support. Drop your own into `~/Documents/openVJ/Effects` (the standard ISF folders are read too) and they reload live while in use.

### Control and sync

- Map any parameter to an audio band or a tempo-synced shape, with depth.
- Audio input analysis with four auto-gained bands.
- BPM, tap tempo and Ableton Link.
- MIDI controllers mapped by importing Resolume MIDI shortcut presets.

### Output

- An output window that goes fullscreen on a projector.
- Output mapping modelled on Resolume's Advanced Output: corner-pinned slices, input selection, masks and a test card. Resolume Advanced Output presets import, with their grid warps.
- Syphon output named "openVJ", on by default, sending only while an app receives it.

### Files

- Save and open compositions as JSON.
- Import Resolume Arena and Avenue `.avc` compositions: decks, clips, playback settings, layers, groups, crossfader, Transforms, effects and their settings, with a media finder for moved files.

### Mac app

- A notarized openVJ.app for Apple Silicon with FFmpeg, Syphon and the Ghost Arcade shaders inside, and its own camera and microphone permissions.
- Settings → About shows the version, credits and Syphon's licence; the full third-party notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

### Known limits

- Video clips play without their audio track.
- No image sequences yet.
- Only DXV and HAP decode on the GPU; other codecs, NotchLC included, decode on the CPU.
- No MIDI learn or controller LED feedback yet.

[0.1.0]: https://github.com/openwave-studio/openvj/releases/tag/v0.1.0
