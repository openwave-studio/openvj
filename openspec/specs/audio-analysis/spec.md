# audio-analysis Specification

## Purpose

Audio input is analysed into frequency bands that drive audio-reactive parameters.

## Requirements

### Requirement: Audio bands
When AUDIO is on, openVJ SHALL analyse the default or chosen input device into four auto-gained bands (Bass, Low mid, High mid, Treble) with adjustable release, shown in the toolbar and the Composition tab.

#### Scenario: Choose input
- **WHEN** the VJ picks another input device and turns AUDIO on
- **THEN** the band meters follow that device

### Requirement: Hits, presence and audio clocks
For each band and for the whole signal, openVJ SHALL derive a level, hits (a 0–1 spike on transients such as kicks and snares that falls back quickly), presence (a slow 0–1 value that stays high while the band is strong in the song) and an audio clock (seconds that run faster while the band is loud), as Synesthesia does.

#### Scenario: Kick drum
- **WHEN** a bass hit follows a quiet passage
- **THEN** Bass hits jumps near 1 and falls back within a fraction of a second, while a steady bass tone leaves it near 0

### Requirement: Spectrum
openVJ SHALL keep a 256-bin, log-spaced, auto-gained spectrum and the latest waveform for shaders.

#### Scenario: Spectrum shader
- **WHEN** a Ghost Arcade generator that calls `sampleFFT` plays with AUDIO on
- **THEN** it reads the frequency at the position it asks for, not one of four bands

### Requirement: Reactivity
The Composition tab SHALL have a Reactivity control, in place of the former Gain, (0–200%, default 100%), saved with the composition, that scales every audio-driven value (audio mappings, audio values and spectrum in shaders, and the speed of the audio clocks), like Synesthesia's Reactivity. Values stay capped at full scale.

#### Scenario: Calm everything
- **WHEN** the VJ turns Reactivity down to 50%
- **THEN** every audio-mapped parameter and audio-reactive shader moves half as much

### Requirement: Narrow bands
Next to the four bands, openVJ SHALL analyse the input into seven narrow, auto-gained bands: Sub bass (20–60 Hz), Bass (60–250 Hz), Low mid (250–500 Hz), Mid (500 Hz–2 kHz), Upper mid (2–4 kHz), Presence (4–6 kHz) and Brilliance (6–20 kHz), the bands fosfora uses. They follow Release and Reactivity like the four bands.

#### Scenario: Sub bass alone
- **WHEN** a 40 Hz tone plays
- **THEN** Sub bass reads near full and the other six narrow bands stay low

### Requirement: Kick
openVJ SHALL derive Kick, a 0–1 value that reads 0.5 or more on a kick drum and falls back within a fraction of a second, and stays below 0.5 on sustained bass notes and on a bassline moving from note to note. It uses fosfora's trained kick model.

#### Scenario: Four on the floor over a bassline
- **WHEN** a track plays a kick on every beat over a bassline that changes notes between the kicks
- **THEN** Kick jumps on each kick and stays low on the bass notes

#### Scenario: Silence
- **WHEN** the input is silent
- **THEN** Kick reads 0

### Requirement: Onset
openVJ SHALL derive Onset, a 0–1 value that jumps whenever a new sound starts at any pitch (a drum, a note, a chord change) and falls back quickly. It SHALL measure change, not level: a steady sound reads 0 however loud it is.

#### Scenario: Hi-hat
- **WHEN** a hi-hat plays over a steady pad
- **THEN** Onset jumps on each hi-hat hit

#### Scenario: Steady tone
- **WHEN** a loud tone holds
- **THEN** Onset stays near 0

### Requirement: Spectral shape
openVJ SHALL derive Brightness (the spectral centroid on a logarithmic scale from 40 Hz to 18 kHz, 0–1), Noisiness (spectral flatness: low for tones and pads, high for noise and cymbal washes), and spectral flux, rolloff and bandwidth. These describe the sound's colour and SHALL NOT be scaled by Reactivity.

#### Scenario: Filter sweep
- **WHEN** a DJ opens a low-pass filter on a track
- **THEN** Brightness rises as the highs come back

#### Scenario: Tone against noise
- **WHEN** a sine tone is replaced by white noise at the same level
- **THEN** Noisiness goes from near 0 to high

### Requirement: Notes and key
openVJ SHALL measure the strength of each of the 12 pitch classes (C to B), name the strongest as the Note, and detect the musical key (tonic, major or minor, and a confidence) from about the last 20 seconds of music. The detected key SHALL only change after another key has clearly led for a few seconds, and SHALL hold through silence.

#### Scenario: A minor
- **WHEN** music in A minor has played for half a minute
- **THEN** the detected key is A minor

#### Scenario: No flicker
- **WHEN** one chord from a related key passes by
- **THEN** the detected key does not change

### Requirement: Key read-out
The Composition tab's audio section SHALL show the detected key with its Camelot code (for example "A minor · 8A") while AUDIO is on, and a dash while no key is known.

#### Scenario: Read the key
- **WHEN** AUDIO is on and a key has been detected
- **THEN** the Composition tab shows its name and Camelot code

### Requirement: Frame-rate independence
Kick, Onset and the other detail values SHALL be analysed at a fixed rate of their own (about 90 times a second), so they read the same at any frame rate and a slow frame misses no kick.

#### Scenario: Slow frame
- **WHEN** a kick lands during a frame that takes 50 ms
- **THEN** Kick is still raised on the next frame

### Requirement: Build-up and drop
openVJ SHALL derive Build-up, a 0–1 value that rises while the music builds tension (getting louder, brighter and busier while the sub bass is withdrawn) and falls back afterwards, and Drop, a pulse lasting one video frame when a sustained build-up is followed by a jump in loudness with the sub bass returning. After a drop, no other SHALL follow for 16 seconds. Both use fosfora's structure detector and SHALL NOT depend on the input's level. Both SHALL read zero in silence.

#### Scenario: Riser into a drop
- **WHEN** a steady beat gives way to eight seconds of a rising, brightening noise sweep without bass, and the beat then returns at full level
- **THEN** Build-up rises above 0.4 during the sweep and Drop pulses once as the beat returns

#### Scenario: Steady groove
- **WHEN** a steady beat plays for a minute
- **THEN** Build-up stays low and Drop never pulses

#### Scenario: Quiet input
- **WHEN** the same riser and drop arrive 30 dB quieter
- **THEN** Build-up and Drop read the same

### Requirement: Zero-crossing rate
openVJ SHALL measure the zero-crossing rate of the input as the frequency of the tone that would cross zero as often, on the Brightness scale (40 Hz to 18 kHz, 0–1), smoothed.

#### Scenario: Tone against hiss
- **WHEN** a 200 Hz tone is followed by white noise
- **THEN** the zero-crossing rate reads low for the tone and high for the noise
