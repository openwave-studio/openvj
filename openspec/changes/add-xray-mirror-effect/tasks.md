# Tasks

## 1. Face tracker

- [ ] 1.1 `openvj-track` crate: load the detector and landmark models with tract, detector decoding, crop, landmarks, region tracking between frames
- [ ] 1.2 Head fit (similarity transform from the fit points, jaw opening, smoothing) in `openvj-core/src/xray.rs`, unit tests
- [ ] 1.3 Worker thread with a one-frame mailbox
- [ ] 1.4 Test on a real portrait (kept out of the repo)

## 2. Effect

- [ ] 2.1 X-Ray as a built-in effect with an ISF-style input list
- [ ] 2.2 Anatomy data files and loader, `xray.wgsl`, the draw in effect chains
- [ ] 2.3 Beat glow, Bass glow, Throb
- [ ] 2.4 Render tests with a made-up head fit

## 3. App

- [ ] 3.1 Feed frames of clips with X-Ray on screen to the tracker, hand the fit to the renderer
- [ ] 3.2 Bundle the data files in the macOS app, notices, About
- [ ] 3.3 Screenshot for the maintainer

## 4. Docs

- [ ] 4.1 README "What works"
- [ ] 4.2 Archive the change
