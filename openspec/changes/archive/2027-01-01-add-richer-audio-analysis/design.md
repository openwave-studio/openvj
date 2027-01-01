# Design

## Analysis runs per hop, not per frame

Today `Analyzer::analyze(dt)` runs one 2048-point FFT per UI frame. Kick and onset detection compare one spectrum with the previous one, so their result would change with the frame rate (a 30 fps frame spans three times as much audio as a 90 fps one), and a stalled frame would miss events.

The new `Detail` analyser consumes samples as they are pushed and runs once per **hop** of 512 samples (fosfora's hop: 94 a second at 48 kHz, 86 at 44.1 kHz). Each hop takes a 4096-point Hann-windowed FFT (11.7 Hz per bin at 48 kHz, enough for the 20–60 Hz band; used for bands, shape and pitch) and a 1024-point one (21 ms, used where timing matters: onset and noisiness). The kick model reads both. Kick, onset and flux are held at their highest value since the last video frame, so a spike that rose and fell between two frames is still seen. `Analyzer::analyze` keeps its signature and returns the detail values with the frame's levels. Measured cost: 25 seconds of music analyse in 75 ms on one core of the build machine, about 0.3% of real time. It stays on the thread that calls `push`, so the output-thread work can move the whole `Analyzer` without new locking.

## What comes from fosfora, and what doesn't

fosfora is MIT or Apache-2.0; openVJ (GPL-3.0-or-later) may include it with credit in THIRD_PARTY_NOTICES.md.

- Ported with credit: the band edges, the centroid's log-frequency scale (40 Hz–18 kHz), the kick model and the code that runs it, and the key detector (a 20-second energy-weighted pitch-class average correlated against 24 major/minor profiles, with a margin and hold time before the key switches). One change to the key detector: silence neither votes nor erodes the average, so the key holds through a pause.
- Written fresh, simpler: pitch classes (spectral peaks from 65 Hz to 4 kHz folded onto 12 classes, instead of fosfora's constant-Q transform with tuning tracking) and onset (rise of 48 log-spaced bands against their recent average, with the neighbour-band reference of SuperFlux).
- Not taken: fosfora's adaptive percentile normaliser. openVJ's existing auto-gain (recent peak per band, 30 dB window, Reactivity on top) is applied to the narrow bands, so they behave like the four bands the VJ already knows.

## Kick

The first draft used a hand-made rule (the low end jumps fast, above where the bassline sits, with a click above it). fosfora reports that rules like it call about 6 in 10 detections wrongly, and its shaders are tuned to its own kick value, so the kick is fosfora's model: a gradient-boosted tree ensemble that scores each hop from band flux and relative levels in eleven bands plus the flatness and peakiness of 30–250 Hz, over three hops, with no lookahead. It fires one to three hops (11 to 32 ms) after a kick starts.

- **Checked against fosfora.** The ported code gives identical scores to fosfora's on 40,000 random spectra. On four MDB Drums recordings (44.1 kHz, hand-labelled kicks), with the level correction below switched off, the whole chain agrees with fosfora's Python reference hop for hop: the same 880, 64 and 233 kick hops on three, 133 against 132 on the fourth.
- **How good it is.** fosfora reports F1 .71 over the 23 MDB Drums recordings (precision .62, recall .82). On the four tried here, scored fosfora's way, it finds 92 to 100% of the kicks with precision .40 to .86 (mean .55, F1 .70): on acoustic drum kits it also fires on many snares and hi-hats. It was trained on electronic music, which is what openVJ mostly hears; that is not measured here.
- **Input level.** The model measures change above a fixed floor (−54 dB), so it goes deaf on a quiet input (1 kick hop of 880 with the input 30 dB down). openVJ doesn't know the input's gain and auto-gains everything else, so the model is shown every input scaled so that its loudest recent partial sits at −14 dB. Turning the input up or down then changes nothing. This departs a little from fosfora at normal levels; on the four recordings it scored the same or slightly better (F1 .70 against .67 without it).
- `kick_model.json` is included in the binary (800 KB) and parsed on first use. Its training tracks (CC BY and CC0, Free Music Archive) are credited in `crates/openvj-audio/KICK_MODEL.md`.
- Output keeps fosfora's scale: 0.5 and above means a kick; it falls back over 60 ms.

## Values and Reactivity

Bands, kick and onset are scaled by Reactivity, like every audio-driven value. Brightness, noisiness, notes and key describe the sound, not its strength, so Reactivity does not scale them. In silence they glide to 0 (shape) or hold (key).

## Note and Key as numbers

Mapping sources use Camelot order: value = (Camelot number − 1) / 12, relative major and minor share a number (8B C major and 8A A minor both read 7/12). Shaders get both: `AUDIO_KEY` = (tonic pitch class / 12, minor 0 or 1, confidence, Camelot value) and the strongest pitch class in `AUDIO_EVENTS.w`.
