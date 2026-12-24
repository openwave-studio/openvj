# Tasks

## 1. Decode and output

- [ ] 1.1 `probe` reports whether a file has a sound track; decode a sound track (or a separate audio file) to 16-bit stereo PCM at the output rate
- [ ] 1.2 Audio output stream (cpal) mixing voices that follow published position, rate and gain, with linear interpolation, jump fades and gain ramps; unit tests on the mixer without a device
- [ ] 1.3 Output device list and choice

## 2. Model

- [ ] 2.1 `audio` (volume dB, pan, optional separate file) on Clip, Volume on Layer, master Volume on Composition, serde defaults
- [ ] 2.2 A pure function listing each clip that should sound now with its position, rate and gain (transition weights, bypass, solo, crossfader); unit tests

## 3. App and UI

- [ ] 3.1 Frame loop publishes voices; decode cache with a memory budget, decoded on a worker when a clip first plays
- [ ] 3.2 Clip tab Volume and Pan rows (clips with sound), Layer and Composition Volume rows
- [ ] 3.3 Settings → Audio → Output: device and Clip sound switch, remembered in prefs

## 4. Import and docs

- [ ] 4.1 Resolume import of Audio Track volumes, pan and separate audio files
- [ ] 4.2 README "What works", archive the change
