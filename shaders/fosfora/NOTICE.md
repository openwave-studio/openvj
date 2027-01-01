# fosfora

These pieces come from [fosfora](https://github.com/kevinraymond/fosfora) (commit `96497a6d95385bd18f767f2b99db4c0711e88ce7`),
© 2025-2026 Kevin Raymond, under the MIT licence or the Apache licence 2.0, at your choice
(see LICENSE-MIT and LICENSE-APACHE in this folder). openVJ loads them at runtime as data
files: each `.pfx` file here with the WGSL shaders it names in `shaders/`. `shaders/lib`
holds fosfora's shared shader libraries and `shaders/builtin` its finish (bloom and the
final composite) and the shaders of its particle system, which openVJ compiles in.
`images` holds the pictures some particle pieces are made of.

Imported with `scripts/import-isf-packs.py --only fosfora`. Files are unchanged, except
the pictures, which are scaled down to 1024 pixels a side; the `.pfx` files sit in
`assets/effects`, the shaders in `assets/shaders` and the pictures in `assets/images` upstream.

The Rust code that runs the particle pieces, `crates/openvj-particles` in openVJ's
source, is adapted from fosfora's own particle system under the same licence.

## Included (57 pieces)

| File | Name | Kind |
| --- | --- | --- |
| accretion.pfx | Accretion | particles |
| array.pfx | Array | particles |
| ascend.pfx | Ascend | particles |
| astrolabe.pfx | Astrolabe | generator |
| aurora.pfx | Aurora | generator |
| beam.pfx | Beam | generator |
| bezel.pfx | Bezel | generator |
| cascade.pfx | Cascade | particles |
| chaos.pfx | Chaos | particles |
| chromatica.pfx | Chromatica | generator |
| cleave.pfx | Cleave | particles |
| cymatics.pfx | Cymatics | particles |
| drift.pfx | Drift | generator |
| etch.pfx | Etch | particles |
| fenestra.pfx | Fenestra | generator |
| fluvid.pfx | Fluvid | effect |
| flux.pfx | Flux | particles |
| frost.pfx | Frost | generator |
| genesis.pfx | Genesis | particles |
| helix.pfx | Helix | particles |
| intarsia.pfx | Intarsia | effect |
| iris.pfx | Iris | generator |
| lattice_445.pfx | Lattice 445 | particles |
| lattice_brain.pfx | Lattice Brain | particles |
| lattice_builder.pfx | Lattice Builder | particles |
| lattice_chunky.pfx | Lattice Chunky | particles |
| lattice_clouds.pfx | Lattice Clouds | particles |
| lattice_pulse.pfx | Lattice Pulse | particles |
| lattice_pyroclastic.pfx | Lattice Pyroclastic | particles |
| lattice_shells.pfx | Lattice Shells | particles |
| limn.pfx | Limn | effect |
| lumen.pfx | Lumen | generator |
| morph.pfx | Morph | particles |
| murmur.pfx | Murmur | particles |
| mycelium.pfx | Mycelium | particles |
| panorama.pfx | Panorama | particles |
| pegboard.pfx | Pegboard | particles |
| plateau.pfx | Plateau | generator |
| polycephalum.pfx | Polycephalum | particles |
| prism.pfx | Prism | generator |
| protea.pfx | Protea | generator |
| pulse.pfx | Pulse | generator |
| raster.pfx | Raster | particles |
| reliquary.pfx | Reliquary | particles |
| reticle.pfx | Reticle | generator |
| shards.pfx | Shards | generator |
| storm.pfx | Storm | generator |
| strand.pfx | Strand | generator |
| strata.pfx | Strata | generator |
| sumi.pfx | Sumi | generator |
| symbiosis.pfx | Symbiosis | particles |
| tesla.pfx | Tesla | particles |
| tessera.pfx | Tessera | generator |
| tide.pfx | Tide | particles |
| tunnel.pfx | Tunnel | generator |
| turing.pfx | Turing | particles |
| vessel.pfx | Vessel | particles |

## Not included (1 pieces)

Splat (plays a Gaussian-splat scene that it downloads).

## Left out: don't load in openVJ yet (0 files)

