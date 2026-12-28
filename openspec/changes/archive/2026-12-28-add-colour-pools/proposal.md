# Proposal

## Why

The HYPE Processing assessment (2026-12-28) ranked colour pools second, and the maintainer approved them. Every openVJ generator picks its colour from a Hue parameter, so a set built from several generators has no shared colour scheme, and changing the mood of a show means touching each clip. HYPE's colorists solve this with a small weighted palette (HColorPool) that every shape draws from, and with colours read from the pixels of a picture (HPixelColorist).

## What Changes

- A composition has **colour pools**: named lists of 2 to 8 colours, each colour with a weight (how often it is picked). A handful of pools ship built in; the VJ can add, edit, duplicate and delete pools on the Composition tab.
- One pool is the **active pool**. Switching it recolours everything that reads the active pool, at once. The active pool can be switched by MIDI, keyboard and OSC, like other composition controls.
- A pool can be **made from an image**: openVJ picks the image's dominant colours and their weights.
- The first reader is the Shapes generator (add-shapes-generator). Its Colours setting chooses the active pool, a fixed pool, or the pixels of an image or of another layer.
- Pools are saved with the composition.

Out of scope: giving the active pool to ISF shaders as uniforms, recolouring video clips through a pool (a "palette map" effect), animated blends between two pools, and importing palettes from Resolume (it has no matching concept).

## Capabilities

### New Capabilities
- `colour-pools`: weighted palettes on the composition, an active pool, pools from images.

## Touches

- crates/openvj-core: new `palette.rs` (pool model, weighted picking, built-in pools, dominant colours of an image), `composition.rs` (pools and the active pool, saved)
- crates/openvj-app: `src/app.rs`, `ui/properties.slint` (pool editor on the Composition tab), MIDI, keyboard and OSC targets for next and previous pool
- Specs: colour-pools (new)
- README.md "What works"
- Shared hot spots: `composition.rs`, `src/app.rs`, README.md

## Conflicts

- add-shapes-generator (proposed alongside) reads pools. Merge this first.
- add-midi-learn and add-opendj-sync edit `src/app.rs` and the MIDI target list. Either order works; the pool target is one new entry.
- No open PR touches these files (PR #43 is blend pickers only).

## Open questions

- Is the Composition tab the right home for the pool editor, or would a swatch strip in the top bar, always visible, suit playing live better? Proposed: Composition tab first, top bar strip later if switching pools turns out to be a live gesture.
- Should the built-in generators (Plasma, Bars, Rings and so on) get a "use active pool" switch in place of Hue? Proposed: not in this change.
