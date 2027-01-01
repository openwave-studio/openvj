# Design

## Reading a `.pfx`

A `.pfx` becomes the same `EffectDef` an ISF file gives (id from the file name, name, description, credit, category, inputs), plus a `fosfora` part: the passes with their WGSL source, the rate list, the finish and the alpha flag. Everything above the renderer (library, Discover, mapping, presets, copy and paste, MIDI, OSC, the Resolution setting) then works without knowing the file isn't ISF. `visual::make` picks `FosforaVisual` when the part is there.

- Inputs: `Float` → float with its min/max, `Bool` → bool, `Color` → colour, `Point2D` → point. They pack into the shader's 16 `param(i)` slots in file order, as fosfora packs them; an input that doesn't fit is an error (fosfora drops it silently).
- A pass that lists `@backdrop` among its inputs makes the file an effect: the def gains an `inputImage` input, which is how openVJ tells effects from generators. Fosfora's `@particles.velocity` input and a `particles` section are refused with "needs GPU particles".
- Shaders are looked for where fosfora keeps them (`../shaders/<name>` from the `.pfx`), then in `shaders/` beside the file, then beside the file. The scanner stamps the `.pfx` together with its shader files, so saving a shader reloads the piece.
- Pack layout in the repo: `shaders/fosfora/*.pfx` and `shaders/fosfora/shaders/*.wgsl`, so the pack is named "Fosfora" like the other pack folders.

## Drawing

One `FosforaVisual` per use. It owns a pair of pictures per feedback pass (one for the others), at `scale` times the size it draws at, 16-bit float like fosfora's.

- Each pass is a fullscreen triangle with fosfora's bind group: the value block, last frame's picture of the pass, three audio pictures, then the pass's inputs. Passes with `iterations` ping-pong within the frame as fosfora's executor does.
- The WGSL handed to wgpu is fosfora's own preamble (the `PhosphorUniforms` block and accessors, copied as is), its six shared libraries, the input bindings, the file's shader. The libraries are compiled into openVJ from the bundled pack, so a user's `.pfx` folder doesn't need them.
- Recorded as custom steps (`Draw::Custom`), since the pipelines and bind groups are fosfora's shape, not the ISF recorder's.
- Finish: bloom extract and two blur passes at quarter size, then fosfora's composite (fringe, bloom, ACES or linear tone map, vignette, grain) into the output. The flash limiter is left out. For an overlay (`alpha: true`) the composite keeps the scene's alpha; other generators come out opaque, as in fosfora.
- An effect (`@backdrop`) reads `io.src` as its backdrop. openVJ's dry/wet mix then blends the result with the input as for any effect.

## The value block

448 bytes, fosfora's layout. From openVJ:

| fosfora | openVJ |
|---|---|
| time, delta_time, frame_index | the Visual's clock (clip time for a generator) |
| sub_bass … brilliance | the seven narrow bands |
| rms | overall level |
| kick, onset, flux | the same |
| centroid, flatness, rolloff, bandwidth | brightness, noisiness, rolloff, bandwidth |
| chroma, dominant_chroma | the 12 pitch classes, the strongest one |
| key_class, key_is_minor, key_confidence | the detected key |
| beat, beat_phase, beat_index | the tempo clock's beat |
| downbeat, bar_phase, bar_index, beat_in_bar | the same clock, four beats to the bar |
| bpm, tempo_confidence, beat_locked | tempo from the clock's speed; locked while it runs |
| beat_strength | the kick level at the last beat |
| loudness_m, loudness_s | overall level (an approximation) |
| pan, stereo_corr, band_pan | centred (0.5) |
| zcr, mfcc, loudness_trend, stereo_width, section_novelty, buildup, drop, percussive/harmonic, pitch, contrast, timbre_flux | zero: not measured |

Audio pictures: the waveform from the frame's samples (min and max per texel, as fosfora), the spectrum from openVJ's spectrum bins, and a scrolling history of the spectrum for `spectrogram()` (Strata). They are shared by every fosfora Visual and written once a frame.

## Choices

- **Host, don't port** (approved in the plan): the files stay byte for byte the author's, so updating the pack is a re-import.
- **Core reads the JSON, render owns the WGSL**: core stays free of GPU types, as with ISF.
- **Checked at load** like ISF: `check_effect` runs every pass's WGSL through naga, so a broken file shows in the effect errors rather than as a black clip.
