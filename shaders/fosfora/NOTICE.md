# fosfora

These pieces come from [fosfora](https://github.com/kevinraymond/fosfora) (commit `96497a6d95385bd18f767f2b99db4c0711e88ce7`),
© 2025-2026 Kevin Raymond, under the MIT licence or the Apache licence 2.0, at your choice
(see LICENSE-MIT and LICENSE-APACHE in this folder). openVJ loads them at runtime as data
files: each `.pfx` file here with the WGSL shaders it names in `shaders/`. `shaders/lib`
holds fosfora's shared shader libraries and `shaders/builtin` its finish (bloom and the
final composite), which openVJ compiles in.

Imported with `scripts/import-isf-packs.py --only fosfora`. Files are unchanged; the
`.pfx` files sit in `assets/effects` and the shaders in `assets/shaders` upstream.

## Included (25 pieces)

| File | Name | Kind |
| --- | --- | --- |
| astrolabe.pfx | Astrolabe | generator |
| aurora.pfx | Aurora | generator |
| beam.pfx | Beam | generator |
| bezel.pfx | Bezel | generator |
| chromatica.pfx | Chromatica | generator |
| drift.pfx | Drift | generator |
| fenestra.pfx | Fenestra | generator |
| fluvid.pfx | Fluvid | effect |
| frost.pfx | Frost | generator |
| intarsia.pfx | Intarsia | effect |
| iris.pfx | Iris | generator |
| limn.pfx | Limn | effect |
| lumen.pfx | Lumen | generator |
| plateau.pfx | Plateau | generator |
| prism.pfx | Prism | generator |
| protea.pfx | Protea | generator |
| pulse.pfx | Pulse | generator |
| reticle.pfx | Reticle | generator |
| shards.pfx | Shards | generator |
| storm.pfx | Storm | generator |
| strand.pfx | Strand | generator |
| strata.pfx | Strata | generator |
| sumi.pfx | Sumi | generator |
| tessera.pfx | Tessera | generator |
| tunnel.pfx | Tunnel | generator |

## Waiting for GPU particles (33 pieces)

Accretion, Array, Ascend, Cascade, Chaos, Cleave, Cymatics, Etch, Flux, Genesis, Helix, Lattice 445, Lattice Brain, Lattice Builder, Lattice Chunky, Lattice Clouds, Lattice Pulse, Lattice Pyroclastic, Lattice Shells, Morph, Murmur, Mycelium, Panorama, Pegboard, Polycephalum, Raster, Reliquary, Splat, Symbiosis, Tesla, Tide, Turing, Vessel.

## Left out: don't load in openVJ yet (0 files)

