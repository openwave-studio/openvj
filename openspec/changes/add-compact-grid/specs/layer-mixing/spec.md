## ADDED Requirements

### Requirement: Group row in the grid
Each layer group SHALL have a header row in the clip grid above its top layer, as in Resolume, with the group's name, opacity fader, blend mode, Bypass, Solo, a clear button that stops every layer in the group, and a fold arrow that hides the group's layers. Clicking the name SHALL select the group and show the Group tab. The row's fader and switches SHALL be mappable with the existing group targets.

#### Scenario: Fade a group from the grid
- **GIVEN** layers 1 and 2 are in Group 1
- **WHEN** the VJ drags the opacity fader on the Group 1 row to 50%
- **THEN** the group's mix is blended at half strength, as when set in the Group tab

#### Scenario: Fold a group
- **WHEN** the VJ clicks the fold arrow on a group's row
- **THEN** the group's layers are hidden, the group row stays, and the layers keep playing

#### Scenario: Clear a group
- **GIVEN** both layers of a group are playing and a layer outside it is playing
- **WHEN** the VJ clicks the group row's clear button
- **THEN** the group's layers stop and the other layer keeps playing
