## MODIFIED Requirements

### Requirement: Clip transitions
Each clip SHALL have a transition setting: Layer (the default, which uses the layer's transition), Cut, Crossfade, Fade out, then in, or a shader transition, with a length in seconds or bars. Launching a clip whose setting is not Layer SHALL bring it in with its own transition instead of the layer's. Clearing a layer and launching a clip set to Layer SHALL use the layer's transition. This follows Resolume 7.25's individual clip transitions (the clip panel's Transition tab).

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

## ADDED Requirements

### Requirement: Shader transitions
While a clip's shader transition runs, both clips SHALL keep playing, each through its own effects, and the transition's shader SHALL mix them from the outgoing clip at the start to the incoming clip at the end. The layer's effects, opacity and blend SHALL apply to the result, and clip sound SHALL crossfade over the same time. A clip launched on an empty layer SHALL transition from a transparent picture. This covers what Resolume does with its transition mixers (wipes, pushes, zooms).

#### Scenario: Wipe between two clips
- **GIVEN** clip A playing, and clip B set to a left-to-right wipe over 2 s
- **WHEN** clip B is launched
- **THEN** after 1 s the left half of the layer shows B and the right half A, and after 2 s only B is drawn

#### Scenario: Missing transition
- **GIVEN** a composition whose clip uses a transition file that is no longer there, or that doesn't compile
- **WHEN** the clip is launched
- **THEN** it comes in with a crossfade of the same length, and the picker shows the missing transition's name

### Requirement: Transition picker and settings
A clip's Transition picker SHALL offer the loaded shader transitions after the fixed choices: a short list of picks first, then all of them by name, with a search box. The picked transition's settings SHALL show in the Clip tab under Length. The transition and its settings SHALL be saved with the clip, move with it and be undoable.

#### Scenario: Search
- **WHEN** the VJ opens the Transition picker and types "cube"
- **THEN** only the transitions with "cube" in their name are listed

#### Scenario: Settings
- **GIVEN** clip B set to a directional wipe
- **WHEN** the VJ changes its Direction setting
- **THEN** the next launch of B wipes in that direction, and the setting is saved with the composition
