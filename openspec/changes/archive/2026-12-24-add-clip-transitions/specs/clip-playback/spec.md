# Spec Delta

## ADDED Requirements

### Requirement: Clip transitions
Each clip SHALL have a transition setting: Layer (the default, which uses the layer's transition), Cut, Crossfade or Fade out, then in, with a length in seconds or bars. Launching a clip whose setting is not Layer SHALL bring it in with its own transition instead of the layer's. Clearing a layer and launching a clip set to Layer SHALL use the layer's transition. This follows Resolume 7.25's individual clip transitions (the clip panel's Transition tab).

#### Scenario: Clip overrides the layer
- **GIVEN** a layer with a 1 s transition playing clip A, and clip B set to Crossfade over 4 s
- **WHEN** clip B is launched
- **THEN** A crossfades into B over 4 s

#### Scenario: Cut on a fading layer
- **GIVEN** a layer with a 2 s transition playing clip A, and clip B set to Cut
- **WHEN** clip B is launched
- **THEN** B replaces A at once

#### Scenario: Length in bars
- **GIVEN** clip B set to Crossfade over 1 bar at 120 BPM
- **WHEN** clip B is launched
- **THEN** the crossfade takes 2 s, and it takes longer if the tempo slows during it

#### Scenario: Fade out, then in
- **GIVEN** clip A playing on a layer above other layers, and clip B set to Fade out, then in over 2 s
- **WHEN** clip B is launched
- **THEN** A fades out over the first second, the layers below show, and B fades in over the next second

#### Scenario: Old composition
- **WHEN** a composition saved before clip transitions is opened
- **THEN** every clip uses its layer's transition
