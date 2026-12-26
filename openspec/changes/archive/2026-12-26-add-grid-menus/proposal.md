# Proposal

## Why

Gap 3 of the screen-by-screen comparison with Resolume (2026-12-26): openVJ's clip grid has no right-click menus. Right-click only selects, so columns can't be renamed, layers can't be duplicated or reordered from the grid, clips can't be cut, copied and pasted, and nothing can be coloured to find it at a glance. Resolume offers all of these from a right-click on the clip, layer, column or deck. The maintainer asked (2026-12-26) for the menus after the compact grid.

## What Changes

Right-click still selects, as today, and now also opens a menu for what was clicked:

- **Clip**: Cut, Copy, Paste (replaces the clip), Remove, Show in Finder (file clips), and a colour row. On an **empty slot**: Paste. **Cmd+X / Cmd+C / Cmd+V** (Ctrl on Linux and Windows) do the same on the selected slot when no effect card is selected. A pasted clip keeps its parameters, effects and Transform. MIDI and key mappings that name a slot are not copied.
- **Layer strip**: Rename (edits the name in place), Duplicate (the copy goes above with the same clips, effects and settings, nothing playing), Move up, Move down, New layer above, Clear clips, Remove layer, and a colour row.
- **Group row**: Rename, Ungroup.
- **Column header**: Rename (in place; double-click also renames), Insert column before, Clear column (removes its clips), Remove column, and a colour row.
- **Deck tab**: Rename, Duplicate, Remove.
- **Colours**: eight fixed colours plus none, as Resolume's colour row. A clip's colour tints its name bar, a layer's its strip edge and name, a column's its header. Saved with the composition.

Every action is one undo step. A layer that moves keeps playing; a group's layers stay together (a layer can't be moved out of its group from the menu).

Out of scope: importing colours from .avc files (follows once the format is checked against a sample), multi-select, drag to reorder layers or columns, thumbnail and snapshot items, Resolume's trigger style and clip target items (they are in the Clip tab), group and deck colours, pasting clips between two running copies of openVJ.

## Capabilities

### Modified Capabilities
- `clip-grid`: right-click menus, clip clipboard, renaming and reordering from the grid, colours.
- `decks`: deck tab menu with Duplicate.

## Touches

- crates/openvj-core: `composition.rs` (`color` on clips, layers and columns; duplicate layer, insert column, clear column, duplicate deck)
- crates/openvj-app: new `ui/grid_menu.slint` and `src/grid_menu.rs`; `ui/main.slint` (ClipCell, LayerStrip, GroupStrip, column headers, DeckTabs open the menu; inline rename), `ui/state.slint` (colour fields), `ui/theme.slint` (palette), `src/app.rs` (actions), `src/main.rs` (wiring)
- README.md "What works"
- Specs: clip-grid, decks
- Shared hot spots: `composition.rs` (three serde-default fields, four small methods), `app.rs`, `main.slint`, `theme.slint`, README.md.

## Conflicts

- PR #48 (clip In/Out and cues) and PR #45 (clip sound) add fields to `Clip` and edit `app.rs`; copying a clip clones the whole clip, so their fields come along without changes here. PR #43 edits the BlendPicker only.
- Suggested order: #48, #45 and #43 first (older); this PR rebases after each.
- Changes in openspec/changes/: none touch the grid.

## Open questions

1. Is the palette of eight right, and should they match Resolume's colours so .avc colours can import one to one later?
2. Paste onto a filled slot replaces it (Resolume does the same). OK, or ask first?
