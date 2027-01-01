## 1. Analysis (openvj-audio)
- [x] 1.1 Hop-based `Detail` analyser: 4096-point FFT per hop, seven auto-gained bands
- [x] 1.2 Onset (log-flux, ranged) and kick (fosfora's model, checked against fosfora's code)
- [x] 1.3 Spectral shape: brightness, noisiness, flux, rolloff, bandwidth
- [x] 1.4 Pitch classes, strongest note, key detector with hold
- [x] 1.5 Tests: tones land in their narrow band; kicks over a bassline; onset ignores level; brightness rises with pitch; noise against tone; A minor and C major detected; same result at 30 and 120 fps

## 2. Modulation (openvj-core)
- [x] 2.1 `ModInputs.detail`, Camelot scale helpers
- [x] 2.2 `ModSource` Kick, Onset, Sub bass, Air, Brightness, Note, Key; `FIRST_DETAIL`; saved names; tests

## 3. Shaders (openvj-render)
- [x] 3.1 New globals in the ISF block, set per frame; `audioSpectralCentroid` reads Brightness
- [x] 3.2 Shaders that read the new names count as audio-reactive
- [x] 3.3 GPU test: a shader reading the new globals compiles and sees the values

## 4. App
- [x] 4.1 Copy detail values into `ModInputs`; AUDIO DETAIL group in map ▾
- [x] 4.2 Key read-out in the Composition tab

## 5. Wrap up
- [x] 5.1 fosfora credit in THIRD_PARTY_NOTICES.md; README "What works" and the shader value list; CHANGELOG
- [x] 5.2 Archive the change, `openspec validate --all --strict`
