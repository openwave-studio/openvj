## ADDED Requirements

### Requirement: Resize the grid
In the Mixer layout the VJ SHALL be able to drag the divider between the clip grid and the properties dock to change how much room each gets, as Resolume's panels resize. Double-clicking the divider SHALL restore the default, and the chosen height SHALL be remembered for the next launch. When the layers don't fit, the grid SHALL scroll and show a scroll bar.

#### Scenario: Make room for a fifth layer
- **GIVEN** a composition with five layers of which four fit
- **WHEN** the VJ drags the divider down
- **THEN** the fifth layer's whole row shows and the properties dock is shorter

#### Scenario: Remembered
- **WHEN** the VJ moves the divider and restarts openVJ
- **THEN** the divider is where they left it

### Requirement: Fold a layer
Each layer strip SHALL have a fold arrow that collapses the layer to a thin row, as Resolume's fold does: the strip keeps the name, Bypass, Solo and clear, and each clip shows as a slim bar with its name. A folded clip SHALL still launch on click, select on right-click and accept drops. Folded state SHALL be saved with the composition and SHALL NOT be an undo step.

#### Scenario: Fold and launch
- **GIVEN** layer 3 is folded
- **WHEN** the VJ clicks the slim bar of its column-2 clip
- **THEN** that clip plays on layer 3

#### Scenario: Saved
- **WHEN** the VJ folds a layer, saves and reopens the composition
- **THEN** the layer is still folded

### Requirement: Launch a column in a group
The row of a layer group SHALL show one trigger per column. Clicking it SHALL launch that column's clips on the group's layers only and clear the group's layers whose slot in that column is empty, as Resolume's group column triggers do. Layers outside the group SHALL NOT change.

#### Scenario: Group column
- **GIVEN** layers 2 and 3 are in a group and layer 1 plays a clip
- **WHEN** the VJ clicks the group's trigger for column 4
- **THEN** layers 2 and 3 play their column-4 clips and layer 1 keeps playing its clip
