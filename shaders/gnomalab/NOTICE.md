# Gnomalab VDMX ISF Effects Suite

These shaders come from [Gnomalab VDMX ISF Effects Suite](https://github.com/Gnomalab/VDMX-ISF-Effects-Suite)
(commit `518a412f988a64c2a720123f439fe975abd7a6ce`), © 2026 Juan José Fernández Rivero (Gnomalab).
They are under the MIT licence (see LICENSE in this folder). openVJ loads them at
runtime as data files.

Imported with `scripts/import-isf-packs.py`. Files are unchanged.

## Included (18 files)

| File | Credit |
| --- | --- |
| Gn  Pixort.fs | Gnomalab |
| Gn Broke in Bad.fs | Gnomalab |
| Gn Brutalist Crush.fs | Gnomalab |
| Gn Datamosh.fs | Gnomalab |
| Gn Edge Turbulence.fs | Gnomalab |
| Gn Glitch Control.fs | Gnomalab |
| Gn Modulation Synth.fs | Gnomalab |
| Gn Pixel Melt.fs | Gnomalab |
| Gn Pixel Sort Clean.fs | Gnomalab |
| Gn Pixel Sorting.fs | Gnomalab |
| Gn Pixort S3.fs | Gnomalab |
| Gn Q-Smear Noise.fs | Gnomalab |
| Gn Signal Trinity.fs | Gnomalab |
| Gn Topo Scan.fs | Gnomalab |
| Gn Vandalizer.fs | Gnomalab |
| Gn Vasulkas FX.fs | Gnomalab |
| Gn XORmear.fs | Gnomalab |
| Gn XORter.fs | Gnomalab |

## Left out: don't load in openVJ yet (6 files)

- `Gn FlowMap 1.0.0.fs`: image input "flowMapImage" isn't supported yet
- `Gn Glitch FlowMap.fs`: image input "flowMapImage" isn't supported yet
- `Gn Pixel Repeat.fs`: image input "maskImage" isn't supported yet
- `Gn Pixort AE.fs`: image input "maskImage" isn't supported yet
- `Gn Pixort Flow Map.fs`: image input "flowMapImage" isn't supported yet
- `Gn Slit-scan.fs`: image input "mapImage" isn't supported yet
