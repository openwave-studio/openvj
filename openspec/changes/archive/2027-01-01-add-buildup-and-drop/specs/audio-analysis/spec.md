## ADDED Requirements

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
