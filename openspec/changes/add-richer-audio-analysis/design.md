# Design

## Analysis runs per hop, not per frame

Today `Analyzer::analyze(dt)` runs one 2048-point FFT per UI frame. Kick and onset detection compare one spectrum with the previous one, so their result would change with the frame rate (a 30 fps frame spans three times as much audio as a 90 fps one), and a stalled frame would miss events.

The new `Detail` analyser consumes samples as they are pushed and runs once per **hop** of `sample_rate / 93.75` samples (512 at 48 kHz, fosfora's rate), on a 4096-point Hann window (11.7 Hz per bin at 48 kHz, enough for the 20–60 Hz band). Envelopes (kick, onset) decay per hop, so a spike between two frames is still visible on the next one. `Analyzer::analyze` keeps its signature and returns the latest detail values with the frame's levels. Cost: about 94 FFTs of 4096 points per second, well under a millisecond per frame in total. It stays on the thread that calls `push`, so the output-thread work can move the whole `Analyzer` without new locking.

## What comes from fosfora, and what doesn't

fosfora is MIT or Apache-2.0; openVJ (GPL-3.0-or-later) may include it with credit in THIRD_PARTY_NOTICES.md.

- Ported with credit: the band edges, the centroid's log-frequency scale (40 Hz–18 kHz), the level-independent log-flux, and the key detector (a 20-second energy-weighted pitch-class average correlated against 24 major/minor profiles, with a margin and hold time before the key switches).
- Written fresh, simpler: pitch classes (spectral peaks from 65 Hz to 4 kHz folded onto 12 classes, instead of fosfora's constant-Q transform with tuning tracking), the kick detector, onset ranging.
- Not taken: fosfora's adaptive percentile normaliser. openVJ's existing auto-gain (recent peak per band, 30 dB window, Reactivity on top) is applied to the narrow bands, so they behave like the four bands the VJ already knows.

## Kick

A hop counts as a kick when the 30–150 Hz band rises sharply (log-flux above its recent average) **and** the rise is spread across that band. A bass note puts its energy in one or two bins (high peakiness); a kick's pitch sweep and click fill the band. Output is a 0..1 envelope with a fast decay, zero in silence.

## Values and Reactivity

Bands, kick and onset are scaled by Reactivity, like every audio-driven value. Brightness, noisiness, notes and key describe the sound, not its strength, so Reactivity does not scale them. In silence they glide to 0 (shape) or hold (key).

## Note and Key as numbers

Mapping sources use Camelot order: value = (Camelot number − 1) / 12, relative major and minor share a number (8B C major and 8A A minor both read 7/12). Shaders get both: `AUDIO_KEY` = (tonic pitch class / 12, minor 0 or 1, confidence, Camelot value) and the strongest pitch class in `AUDIO_EVENTS.w`.
