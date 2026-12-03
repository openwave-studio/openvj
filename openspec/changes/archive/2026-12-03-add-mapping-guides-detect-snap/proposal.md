# Proposal

## Why

Lining slices and masks up with a real wall is the slow part of mapping. The [vmapper comparison](https://github.com/FabioPavanetto/vmapper) (2026-12-03) showed three aids worth having; the maintainer picked all three ("do 1-3"). vmapper has no license, so nothing is copied: these are built from scratch on openVJ's Resolume model.

## What Changes

- **Guides (Resolume's Screen Guides).** Each screen gets an Input Selection guide and an Output Transformation guide, as Resolume stores them: an image file and an opacity (default 25%), drawn over the canvas of that stage in the mapping window, never on the projector. openVJ adds one thing Resolume lacks: the Output guide can be a live camera instead of a still image, so a camera pointed at the set shows the real surfaces while you place points. Guide images in Resolume presets import (file path and opacity).
- **Detect surfaces.** With an Output guide set, *Detect surfaces* finds the main surfaces in the guide picture (the current camera frame for a camera) by **Edges**, **Brightness** or **Colour**, with Sensitivity, Minimum size and Simplify controls and a live preview of the outlines on the canvas. *Create masks* adds one screen mask per surface (Invert on, Resolume's default, so content shows only on the surfaces). Detection maps the guide picture stretched over the screen, so it assumes the camera sees roughly what the projector covers.
- **Snap and weld points.** While dragging a point or a whole slice or mask, it snaps to the canvas edges and centre and to other slices' and masks' points and edges, as Resolume's Input Selection snaps slices "to the stage edges, the center and to each other", now on both stages and for single points. Points that sit on the same spot (snapped together, or imported that way) stay welded: dragging one moves the others. Holding Ctrl drags without snapping or welding, as in Resolume. A *Snap* button turns it off.

Out of scope: projecting the guide, camera-to-projector calibration (detection assumes the camera roughly matches the projector), polygon slices from detection (openVJ doesn't draw Resolume Polygon slices yet), merge/split masks, bezier handle modes.

## Capabilities

### Modified Capabilities
- `output-mapping`: guides, surface detection, snapping and welding.

## Impact

`output-mapping.json` gains guides per screen; old files load unchanged. No composition format change. No new crates: detection is plain Rust on the RGBA picture (blur, Sobel edges, Otsu threshold, k-means, connected regions, contour tracing, Douglas-Peucker simplify), using the `image` crate the app already has for loading guide files.

## Touches

- crates/openvj-core: `output.rs` (Screen guides, serde default)
- crates/openvj-resolume: `advanced_output.rs` (import ScreenGuide type 0/1 image path and Opacity), tests
- crates/openvj-app: `mapping.rs` (snap/weld in the editor), new `mapping_detect.rs`, `mapping_ui.rs` (guides, camera frames, detection panel), `ui/mapping.slint`
- Specs: output-mapping
- README.md "What works" (shared hot spot)

## Conflicts

None known: no open PRs, and no change in openspec/changes/ touches mapping files. `README.md` is the only shared hot spot.

## Open questions

- Detection creates screen masks. Would slices (one corner-pinned slice per surface) be more useful to you? Masks keep the composition's layout intact, which is why they're the default.
- Guides only show in the mapping window, as in Resolume. Should there also be a switch to show the Output guide on the projector?
