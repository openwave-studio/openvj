## ADDED Requirements

### Requirement: Cue jump target
A MIDI note or button SHALL be mappable to "Jump to cue N" on a layer (N from 1 to 8), which triggers that cue point on the clip the layer plays. It can be learned in MIDI map mode like other layer buttons.

#### Scenario: Pads jump to cues
- **GIVEN** pads mapped to cues 1 to 8 on layer 1, and layer 1 playing a video clip with cues set
- **WHEN** pad 5 is pressed
- **THEN** that clip jumps to its cue 5
