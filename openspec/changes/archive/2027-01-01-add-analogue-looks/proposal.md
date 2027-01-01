# Proposal

## Why

Step 9 of the effects plan the maintainer approved on 2027-01-01: openVJ has no VHS, CRT or other analogue looks, which VJs reach for all the time. [vhs-productions](https://github.com/dmitrykurash/vhs-productions) by Dmitry Kurash (MIT, demo at vhs.productions) has a careful set of them as WebGL shaders, built as one "machine" (signal, tube, lens). Its looks port to ISF files without engine changes.

## What Changes

Twelve new built-in effects, each an ISF file ported from the vhs-productions shaders (its filter ids in brackets), grouped under a new **Retro** category in the Effects tab:

- **VHS Tape** (A13): a worn tape with leaning top lines, sheared bottom lines, coarse late colour, cold lifted blacks and a torn band where the heads lose the track. Wear and Tracking.
- **CRT** (E01 to E05): a picture tube with scan lines and a phosphor mask. Tube choice: Slot mask, Aperture grille, Portable set, Deep scan lines, Monochrome (with a phosphor colour). Size, Curve, Glow.
- **Weak Signal** (A01, A02, A03, A08, A09, A10): bandwidth smear, colour lag, line jitter, snow, ghost and sway.
- **Static** (A07): the noise of an empty channel mixed over the picture.
- **Vertical Roll** (A05, A06): the picture rolls with the black bar between pictures, with split fields and a hook at the top. Speed, or a position to map to the beat.
- **Sync Tear** (A04, A11): bands of lines pulled sideways and a horizontal-hold slip.
- **Digital Glitch** (A16): slices slide, blocks jump, colours part.
- **Ordered Dither** (A15): few levels with a 4 × 4 Bayer pattern, in colour or one tint.
- **Halftone** (B07): one round dot per cell, sized by brightness.
- **Thermal Camera** (B09): brightness in stepped heat colours.
- **Colourizer** (B13): brightness looked up in a turning wheel of colours, with steps, raised edges and interference rings.
- **Lens Finish** (C03): barrel distortion, colour fringes toward the corners, vignette and grain.

Each keeps the source's defaults, in its units scaled to the composition's size, so a look matches vhs.productions. The source's author and MIT licence are credited in THIRD_PARTY_NOTICES.md, Settings → About and each file's header.

Out of scope: the source's transitions (D01 to D10, which belong with shader transitions, plan step 3), the 3D camera, bokeh, room and wall-of-screens shots, the scan processor (B12), the browser (SVG) filters, and Resolume import mappings for these effects.

## Capabilities

### Modified Capabilities
- `effects`: twelve more built-in effects.

## Touches

- crates/openvj-core: twelve new files in `effects/`, the `BUILTIN` list in `src/effect.rs`
- crates/openvj-app: the credits line in `ui/settings.slint`
- `THIRD_PARTY_NOTICES.md`, `packaging/licenses/`, `README.md`, `CHANGELOG.md`
- Specs: effects
- Shared hot spots: `README.md` (the Effects bullet). No engine, model or `composition.rs` changes.

## Conflicts

- "Find new effects and generators on GitHub" (bundling the Vidvox and Gnomalab ISF packs, plan step 0): also edits `THIRD_PARTY_NOTICES.md`, the About credits line, README's Effects bullet and the `effects` spec. Those packs load from `shaders/`, not `BUILTIN`, so ids don't clash (these use their own ids such as `vhs_tape`), but names can look alike (Vidvox has its own VHS Glitch, CRT and Thermal Camera). Either merge order works; the second rebases the shared text.
- PR #54 (X-Ray effect): adds one line to `BUILTIN` and the README's Effects bullet. Either order.
- The Visual interface refactor (plan step 1, not started): these are plain ISF files and move with the other built-ins.

## Open questions

- Should My library show all twelve at first launch, or only a few (for example VHS Tape, CRT, Thermal Camera and Colourizer) with the rest under Discover? Proposed: all twelve, since built-ins are few next to the packs.
