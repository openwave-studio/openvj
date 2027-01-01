## ADDED Requirements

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
