# Proposal

## Why

The screen-by-screen comparison with Resolume (2026-12-26) found that the Mixer's clip grid is the biggest visible gap. Its area is fixed, so four layers fill it on a 1600×1000 window and a fifth is cut off by the deck tabs; an imported five-layer Resolume show doesn't fit. Layers can't be folded, columns are about half again as wide as Resolume's, and a layer group is only a small tag on each layer: its fader, Bypass and Solo are hidden in the Group tab. The maintainer asked (2026-12-26) to fix these together as a "compact grid".

## What Changes

- **Divider under the grid.** In the Mixer layout the VJ drags the line between the clip grid and the properties dock to give the grid more or less room. Double-click puts it back. The height is remembered between launches. Resolume's panels resize the same way.
- **Compact cells.** Columns go from 132 px to 104 px wide and rows from 96 px to 80 px, keeping the spaced grid and 16:9 thumbnails. The layer strip keeps every control on two lines: name with FX, B, S, X, then the opacity fader beside the blend mode. At 1600×1000 that shows 5 layers by 9 columns before the divider is moved, instead of 4 by 7.
- **Fold a layer.** A fold arrow on the strip collapses the layer to a thin row: name, B, S, X on the strip and its clips as slim name bars that still launch on click and still take drops. As Resolume's fold/unfold. Folded state is saved with the composition and is not an undo step.
- **Group row.** Each layer group gets a header row above its top layer, as in Resolume: fold arrow, name, B (bypass), S (solo), X (eject every layer in the group), opacity fader and blend mode, and one trigger per column that launches that column in the group's layers only (a group layer with an empty slot there is cleared, as a column launch does). Folding the group hides its layers. Clicking the group's name selects the group and opens the Group tab. The group's fader and switches use the existing group MIDI, keyboard and OSC targets, so they can be mapped from the row.
- **A bottom layer is never half hidden.** The grid scrolls to whole rows and shows its scroll bar when layers don't fit.

Out of scope: right-click menus (rename and colour columns, duplicate and reorder layers), which are the next change; crossfader A/B buttons, a playing-clip cell and audio/video faders on the strip; zoom levels; folding in the Player, Synthesis and Discover layouts; importing Resolume's fold state from .avc (can follow once a sample shows where it is stored).

## Capabilities

### Modified Capabilities
- `clip-grid`: resizable grid, compact cells, layer folding, group column triggers.
- `layer-mixing`: group header row with fader, Bypass, Solo, eject and fold.

## Touches

- crates/openvj-core: `composition.rs` (`folded` on layers and groups, launch a column within a group, clear a group), `history.rs` (fold is not an edit)
- crates/openvj-app: `ui/main.slint` (ClipGrid, LayerStrip, new group row, divider), `ui/state.slint` (LayerData), `ui/theme.slint` (cell sizes), `src/app.rs` (rows, group actions), `src/main.rs` (callbacks), `src/prefs.rs` (dock height)
- README.md "What works"
- Specs: clip-grid, layer-mixing
- Shared hot spots: `composition.rs` (two serde-default fields and two small methods), `app.rs`, `main.slint`, `theme.slint`, README.md.

## Conflicts

- Open PRs #44 (clip transitions), #45 (clip sound), #46 (effect presets) and #48 (clip In/Out and cues) edit `app.rs` and mostly `properties.slint`; #48 and #44 add fields to `Clip`. This change edits the grid components in `main.slint` and adds fields to `Layer` and `LayerGroup`, so overlaps should be textual only. PR #43 (blend picker labels) touches the BlendPicker used on the strip.
- Suggested order: #43, #48, #44, #45, #46 first as they are older and green or close to it; this PR rebases after each.
- Changes in openspec/changes/: none touch the grid.

## Open questions

1. Are the compact sizes (104×80 cells, two-line strip) right? A screenshot comes with the PR; the numbers live in theme.slint and are easy to change.
2. Should Solo on a group row also light the S of its layers, or only the group's? (Built: only the group's, as in Resolume.)
