# Proposal

## Why

The Resolume 7.29 gap analysis (2026-11-26) listed copy/paste of effects and effect presets as medium gaps, and the maintainer asked for them on 2026-12-24. Today an effect's settings can only be rebuilt by hand: there is no way to move a tuned Bloom from one clip to another, keep a favourite Acuarela look, or reuse a stack such as Edges → Acuarela.

## What Changes

- **Effect menu.** Every effect card gets a `⋯` menu in its header (like Resolume's effect header menu): Copy, Paste after, Paste settings, Duplicate, Reset to defaults, the effect's presets, and Save preset…
- **Copy/paste.** Copy puts one effect (type, values, mappings, mix, bypass) on openVJ's clipboard. Paste after inserts it after the card; Paste settings replaces the values of an effect of the same type. The chain header gets Copy chain and Paste, so a whole stack moves between clips, layers, groups and the composition. The fixed Transform cards offer Copy and Paste settings, so one clip's Transform can be copied onto another.
- **Shortcuts.** Clicking a card's header selects it (accent border). Cmd+C / Cmd+V (Ctrl on Linux and Windows) copy it and paste after it; Cmd+D duplicates it. With no effect selected these keys do nothing here, leaving them to clip copy/paste.
- **Effect presets.** Save preset… names and saves the effect's current values as a preset for that effect type, like Resolume's effect presets. Picking a preset in the menu applies its values to that effect. Presets are copies: editing an effect later doesn't change the preset (Resolume works the same way).
- **Chain presets.** Save chain as preset… in the chain header saves the whole chain; the chain header's Presets menu appends a saved chain. Resolume can't do this; its forum asks for it.
- **Files.** Presets are JSON files (`.ovjfx`) under `~/Documents/openVJ/Presets/Effects/<Effect name>/` for one effect and `…/Effects/Chains/` for chains, so they can be shared and backed up. Values are saved by parameter name, like compositions, so effect updates don't scramble them.
- Every change is one undo step.

Out of scope: importing Resolume's own effect preset files (needs a sample from the maintainer), copying to the system clipboard as text, a default preset applied when an effect is added, and listing effect presets as library items in the browser (a follow-up once this lands).

## Capabilities

### Modified Capabilities
- `effects`: effect menu, copy/paste, effect and chain presets.

## Touches

- crates/openvj-core: `src/effect.rs` (duplicate with fresh GPU state, paste settings), new `src/effect_preset.rs` (preset files, folder listing)
- crates/openvj-app: `src/app.rs` (menu actions, effect clipboard, selected effect), `src/main.rs` (callbacks), `ui/properties.slint` (card and chain menus, selection), `ui/state.slint` (preset names in `EffectData`), `ui/main.slint` (Cmd+C/V/D in the key handler)
- Specs: effects
- Shared hot spots: `src/app.rs`, `ui/main.slint` (a few lines each). `composition.rs` is not touched.

## Conflicts

- Map MIDI Fighter Twister and keyboard (thread started 2026-12-24): adds keyboard shortcuts and mapping of clip effects. Effect addressing (`p:<scope>:<index>:`) is unchanged here; Cmd+C/V only act while an effect card is selected. Either merge order works; whichever lands second rebases the key handler.
- Clip in/out and cue points, video clip sound, per-clip transitions (started 2026-12-24): touch `app.rs` and the clip tab of `properties.slint` but not the effect cards. Either order.
- add-parameter-animation (not started): presets save mappings as they are stored, so they pick up the new animation data when it lands.

## Open questions

- Should a preset also keep the effect's audio/tempo mappings and mix, or only the parameter values? Proposed: keep everything, like clip presets do.
- Should chain presets replace the chain or append to it? Proposed: append, so loading one never loses work (undo covers the rest).
