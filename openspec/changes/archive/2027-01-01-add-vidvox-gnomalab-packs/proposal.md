# Proposal

## Why

The maintainer asked (2027-01-01) to bring in the shader packs from the GitHub shortlist, starting with the ones that load in openVJ as it is. Two are MIT-licensed ISF packs: Vidvox's [ISF-Files](https://github.com/Vidvox/ISF-Files) (the collection VDMX ships) and Gnomalab's [VDMX ISF Effects Suite](https://github.com/Gnomalab/VDMX-ISF-Effects-Suite). openVJ bundles only 19 ISF effects today.

## What Changes

- Bundle the files of both packs that openVJ loads today: 196 of Vidvox's 327 (155 effects, 41 generators) and 18 of Gnomalab's 24 effects, each pack in its own folder with its MIT licence and a NOTICE crediting every file. The pictures four Vidvox files import come with them.
- They appear in the library as the packs **Vidvox** and **Gnomalab**, not reviewed, so they are sorted in Discover. On a fresh install only a short list of picks from them starts in My library (the maintainer chose "bundle everything, a hand-picked few in My library").
- `scripts/import-isf-packs.py` re-imports both packs from pinned commits and drops what doesn't load.
- Credits in THIRD_PARTY_NOTICES.md, README.md and Settings → About.

Out of scope: the 137 files that need a second picture input, a vertex shader file or an ISF audio input. They come with the ISF work that follows the render refactor. No engine changes here.

## Capabilities

### Modified Capabilities
- `media-sources`: two more bundled packs.
- `library`: what starts in My library on a fresh install.

## Touches

- `shaders/vidvox/`, `shaders/gnomalab/` (new data files, about 1.4 MB), `scripts/import-isf-packs.py` (new)
- crates/openvj-core: `library.rs` (starter set), `effect_folders.rs` (a comment)
- crates/openvj-app: `ui/settings.slint` (About credits)
- `scripts/bundle-macos.sh` (a comment), `THIRD_PARTY_NOTICES.md`, `README.md`, `CHANGELOG.md`
- Specs: media-sources, library
- Shared hot spots: `README.md` (additions only)

## Conflicts

- PR #56 (per-layer Syphon outputs), PR #55 (frame-time recorder), PR #43 (blend labels), the X-ray mirror and richer-audio branches: none touch these files except README.md and CHANGELOG.md, where each adds its own lines. Any order works.

## Open questions

None. The maintainer approved bundling both packs and the first-launch rule on 2027-01-01.
