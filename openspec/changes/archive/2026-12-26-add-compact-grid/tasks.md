## 1. Room for more layers
- [x] 1.1 Draggable divider between the grid and the properties dock in Mixer, double-click reset, height saved in preferences
- [x] 1.2 Compact cell sizes in theme.slint and a two-line layer strip
- [x] 1.3 Grid scrolls with a visible scroll bar when layers don't fit

## 2. Fold a layer
- [x] 2.1 `folded` on layers (saved, not an undo step); tests
- [x] 2.2 Fold arrow on the strip, thin row with slim clip bars that launch, select and take drops

## 3. Group row
- [x] 3.1 Core: launch a column within a group, clear a group, `folded` on groups; tests
- [x] 3.2 Group header row: fold, name (selects the group), B, S, X, opacity, blend, column triggers; map ids for the existing group targets

## 4. Finish
- [x] 4.1 README "What works"; screenshots
- [x] 4.2 `openspec archive add-compact-grid -y`; `openspec validate --all --strict`
