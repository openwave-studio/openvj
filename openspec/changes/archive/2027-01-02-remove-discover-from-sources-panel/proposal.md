# Remove Discover from the Sources panel

## Why
With the MilkDrop community pack installed the library holds over 10,000 not reviewed sources. The Sources tab's Discover chip listed them all in one grid ("10,024 new"), the expanded library had Discover and Everything rows doing the same, and openVJ rendered a thumbnail for every one of them in the background. Seba asked for this to stop (2027-01-02) and chose to remove Discover from the panel: not reviewed sources belong in the Discover layout.

## What changes
- The Sources and Effects tabs have no Discover chip, and the expanded library's sidebar has no Discover or Everything row. They show what the VJ kept, favorites, recents, crates and Unwanted.
- Thumbnails of not reviewed items render only when something shows them (the Discover layout's Up next), not all in the background.
- Nothing is deleted and no status changes. The Discover layout is unchanged.

## Touches
- crates/openvj-app/src/library.rs (chips, sidebar rows, thumbnail queue), crates/openvj-app/src/app.rs (chip counts, hints, thumbnail requests)
- openspec/specs/library (Sources grid, Thumbnails), README.md, CHANGELOG.md

## Conflicts
- None known. PRs 72 and 73 (INPUTS row, built-ins in My library) touched the same files and are already on main.

## Open questions for Seba
- None.
