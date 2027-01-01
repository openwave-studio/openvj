# Proposal

## Why

openVJ hears four wide bands, their hits and a spectrum. That is enough for "flash on the bass", but it can't tell a kick from a bass note, doesn't know how bright or noisy the music is, and knows nothing about notes or key. The effects plan (2027-01-01, step 4) brings in [fosfora](https://github.com/kevinraymond/fosfora)'s 58 audio-reactive pieces in step 5, and their shaders read seven narrow bands, kick, onset, spectral brightness, the 12 pitch classes and the musical key. The same values make better mapping sources for every parameter in openVJ today.

## What Changes

- **Finer analysis**, next to the four bands (which stay as they are, so saved compositions, the meters and the Player's song detection don't change):
  - Seven narrow bands with fosfora's edges: Sub bass (20–60 Hz), Bass (60–250), Low mid (250–500), Mid (500–2k), Upper mid (2–4k), Presence (4–6k), Brilliance (6–20k), auto-gained like the four bands.
  - **Kick**: a spike on kick drums that stays quiet on bass notes and basslines, using fosfora's trained kick model.
  - **Onset**: a spike whenever anything new starts (a drum, a note, a chord change), at any pitch and independent of loudness.
  - **Spectral shape**: Brightness (spectral centroid on a musical scale), Noisiness (flatness), and flux, rolloff and bandwidth for shaders.
  - **Notes and key**: the strength of each of the 12 pitch classes, the strongest one (Note), and the detected musical key (tonic, major or minor, confidence), held steady so it doesn't flicker between related keys.
- **Mapping sources**: a new AUDIO DETAIL group in every map ▾ menu with Kick, Onset, Sub bass, Air (the Brilliance band), Brightness, Note and Key. Note and Key place the pitch on the circle of fifths (Camelot order), so harmonically close keys give close values; mapped to a hue, a key change turns the colour a little, not at random. This is the same scale as add-opendj-sync's "Track key" driver.
- **Shader inputs**: ISF shaders get new built-in values (`AUDIO_BANDS_LO`, `AUDIO_BANDS_HI`, `AUDIO_EVENTS`, `AUDIO_SHAPE`, `AUDIO_KEY`, `AUDIO_CHROMA0..2`). Ghost Arcade's `audioSpectralCentroid` becomes the real centroid instead of a four-band estimate. Step 5's fosfora host fills fosfora's uniform names from the same values.
- **Key read-out**: the Composition tab's audio section shows the detected key (for example "A minor · 8A").
- The analysis runs at a fixed rate of its own (about 90 times a second), so kicks and onsets don't depend on the frame rate.

Out of scope: tempo and beat detection from audio (openVJ's beat comes from its tempo clock, Link and MIDI clock; fosfora's beat values will be filled from that clock in step 5), stereo values (the input is mono), loudness, song structure (build-up, drop), harmonic/percussive split, pitch tracking, and MFCCs. Replacing or renaming the four existing bands.

## Capabilities

### Modified Capabilities
- `audio-analysis`: narrow bands, kick, onset, spectral shape, pitch classes and key.
- `parameter-modulation`: the AUDIO DETAIL mapping sources.
- `effects`: the new built-in audio values for ISF shaders; `audioSpectralCentroid` reads the real centroid.

## Touches

- crates/openvj-audio: new `detail.rs` (hop-based analyser, key detector), `kick.rs` and `kick_model.json` (fosfora's kick model, 800 KB, with its training credits in `KICK_MODEL.md`), `lib.rs` (the Analyzer owns it); new dependencies serde and serde_json (already in the workspace)
- crates/openvj-core: `modulation.rs` (`ModInputs.detail`, new `ModSource` entries, `FIRST_DETAIL`), `library.rs` (names that mark a shader audio-reactive)
- crates/openvj-render: `isf.rs` (globals block, Ghost Arcade centroid), `lib.rs` (about ten lines that set the new values)
- crates/openvj-app: `src/app.rs` (copy the values, key read-out), `ui/controls.slint` (menu group), `ui/properties.slint`, `ui/state.slint`
- THIRD_PARTY_NOTICES.md and packaging/licenses (fosfora credit and licence), README.md, CHANGELOG.md
- Specs: audio-analysis, parameter-modulation, effects
- Shared hot spots: `crates/openvj-render/src/lib.rs` (small), `crates/openvj-app/src/app.rs`, README.md. Shared type: `ModInputs` gains one field; every `..Default::default()` user keeps compiling.

## Conflicts

- PR #54 (X-Ray effect) edits `openvj-render/src/lib.rs`, `app.rs`, README and THIRD_PARTY_NOTICES in other places. Merge #54 first; this rebases.
- The Visual interface refactor (effects plan step 1, proposal being written) moves the code in `openvj-render/src/lib.rs` that sets ISF globals. Whichever lands second re-applies about ten lines. Suggested: this change first, since it is small and the refactor then carries `ModInputs.detail` through as "signals".
- "Move output to its own thread": `ModInputs` stays plain `Copy` data, as that work asks.
- add-gated-envelopes (not started): its "Audio hits" trigger list can add Kick and Onset. No file overlap yet.
- add-opendj-sync: its Track key driver uses the same Camelot scale; when openDJ is connected its key should win over the detected one. No code overlap yet.
- add-parameter-animation (not started): rewrites `modulation.rs`; the new sources become more "Audio" drivers there.

## Open questions

- **Kick detector (changed while building).** The first draft proposed a small hand-made detector. This change ports fosfora's trained model instead (an 800 KB file, trained on Creative Commons electronic music), because fosfora's shaders are tuned to it and it can be checked hop for hop against fosfora. On four hand-labelled acoustic drum recordings it finds 81 to 100% of the kicks but also fires on many snares and hi-hats (see design.md). How it does on the maintainer's music is the thing to listen for in the test build.
- **Which sources in the menu.** Proposed seven (Kick, Onset, Sub bass, Air, Brightness, Note, Key) to keep the menu short; the other narrow bands and shape values stay shader-only. Say if more (or all seven bands) should be mappable.
- **Key scale.** Proposed Camelot / circle of fifths order for Note and Key. The alternative is chromatic order (C, C♯, D…), which fosfora's shaders use internally and which step 5 gets either way.
