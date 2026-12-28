## ADDED Requirements

### Requirement: Noise loop shape
The map ▾ menu SHALL offer the tempo shape Noise loop, over ¼ to 64 beats. It SHALL move smoothly and irregularly within a cycle and repeat exactly from one cycle to the next, with no jump where the cycle wraps. Two Noise loop mappings made separately SHALL move differently.

#### Scenario: Loops on the phrase
- **WHEN** a parameter is mapped to Noise loop over 16 beats
- **THEN** it wanders smoothly for 16 beats, and the next 16 beats repeat the same movement

#### Scenario: No jump at the wrap
- **WHEN** a Noise loop cycle ends and the next begins
- **THEN** the parameter carries on without a visible jump

#### Scenario: Two mappings differ
- **WHEN** two parameters are each mapped to Noise loop over 4 beats
- **THEN** they do not move together
