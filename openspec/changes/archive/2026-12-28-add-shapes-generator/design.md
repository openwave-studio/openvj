# Design

## Instancing, not a fragment shader

A grid of shapes can be drawn by a full-screen fragment shader that works out which cell each pixel is in. That needs no new pipeline and could ship as an ISF file, but it breaks down for what makes this generator worth having: copies that overlap when they scale past their cell, layouts with no cell structure (spiral, sphere), and stamped images. So Shapes draws with a dedicated instanced pipeline: one quad per copy, a signed distance function (or a texture sample) in the fragment shader for the shape, alpha blended back to front.

## Where the per-copy work happens

Position, wave phase and colour are computed per copy in the vertex shader from the instance index and a small uniform block (layout, count, spacing, wave, spread, depths, beat). The CPU uploads no per-copy buffer each frame, so 4,096 copies cost the same CPU as one. The colour pool goes up as a 256×1 lookup texture built from the weights; a copy picks its colour with a hash of its index. Colours from an image or layer sample that texture at the copy's resting position.

The same layout and wave maths lives in `openvj-core/src/shapes.rs` for tests and thumbnails' sanity checks; the WGSL mirrors it.

## Parameters

Shapes is described by an ISF-style input list (the existing `EffectDef` and `Effect` types), with a native renderer in place of a fragment shader file. Menus are `long` inputs, depths are floats. This gives the Clip tab, mappings, MIDI, OSC, macros, copy and paste and presets for free, and saves values by name so settings can be added later without breaking files.

## Borrowed from HYPE

Ideas only (layout, colorist and behaviour split; per-index start step). If the fibonacci sphere spacing is ported from HSphereLayout, its BSD 3-clause notice goes in THIRD_PARTY_NOTICES.md.

## Settings that aren't numbers

An effect's settings are normalised numbers, which can't name a file, a layer or a pool. `Effect` gains `links`: a map from a setting's name to a `Link`, which is a file, a router input (the same inputs a Layer Router clip offers) or a colour pool by name. It is saved only when used, so no existing file changes. Shapes uses three: `image` (the picture the Image shape draws), `picture` (where colours come from; without it, a pool) and `pool` (without it, the active pool). Links can't be mapped or modulated. A pool is linked by name, so renaming the pool drops the link back to the active pool.

The field is on every effect, not on Shapes alone, so ISF files with extra image inputs can use it later.
