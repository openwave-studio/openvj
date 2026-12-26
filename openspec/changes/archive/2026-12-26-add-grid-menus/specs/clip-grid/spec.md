## MODIFIED Requirements

### Requirement: Select without launching
Right-clicking a clip or empty slot SHALL select it without launching it, and SHALL open that slot's menu.

#### Scenario: Right-click a clip
- **WHEN** the VJ right-clicks a clip that is not playing
- **THEN** it becomes selected and shows in Preview and Properties, its menu opens, and the output does not change

## ADDED Requirements

### Requirement: Clip menu and clipboard
The menu of a clip SHALL offer Cut, Copy, Paste, Remove and, for a clip that plays a file, Show in Finder; the menu of an empty slot SHALL offer Paste. Cmd+X, Cmd+C and Cmd+V (Ctrl on Linux and Windows) SHALL do the same on the selected slot when no effect card is selected. A pasted clip SHALL carry its parameters, effects and Transform, and pasting onto a clip SHALL replace it, as in Resolume.

#### Scenario: Copy to another layer
- **WHEN** the VJ copies Rings on layer 1 and pastes into an empty slot on layer 3
- **THEN** both slots hold Rings with the same settings and layer 1 keeps playing

#### Scenario: Cut
- **WHEN** the VJ cuts a clip and pastes it in another slot
- **THEN** the first slot is empty and the second holds the clip

### Requirement: Layer menu
Right-clicking a layer strip SHALL offer Rename, Duplicate, Move up, Move down, New layer above, Clear clips and Remove layer, as Resolume's layer menu does. Rename SHALL edit the name in place. Duplicate SHALL add a copy above the layer with the same clips, effects and settings and nothing playing. A layer that moves SHALL keep playing, and a layer in a group SHALL stay inside its group.

#### Scenario: Duplicate
- **WHEN** the VJ duplicates layer 2
- **THEN** a new layer above it has the same clips, blend mode, opacity and effects, and layer 2 keeps playing

#### Scenario: Move up
- **GIVEN** layer 1 is playing
- **WHEN** the VJ picks Move up on layer 1
- **THEN** it is drawn above the layer that was over it and it keeps playing

### Requirement: Group menu
Right-clicking a group's row SHALL offer Rename and Ungroup.

#### Scenario: Ungroup
- **WHEN** the VJ picks Ungroup on Group 1
- **THEN** its layers stay where they are without a group and the group row is gone

### Requirement: Column menu
Right-clicking a column header SHALL offer Rename, Insert column before, Clear column and Remove column, as in Resolume. Rename SHALL edit the name in place, and double-clicking the name SHALL do the same. Clear column SHALL remove the column's clips from every layer and keep the column.

#### Scenario: Rename a column
- **WHEN** the VJ renames column 3 to Drop
- **THEN** its header reads Drop and pressing 3 still launches it

#### Scenario: Insert a column
- **WHEN** the VJ picks Insert column before on column 2
- **THEN** an empty column takes its place and the old column 2 and those after it move one to the right with their clips

### Requirement: Colours
The menus of clips, layers and columns SHALL offer a row of eight colours and none, as Resolume's colour row. A clip's colour SHALL tint its name bar, a layer's its strip, and a column's its header. Colours SHALL be saved with the composition.

#### Scenario: Colour a column
- **WHEN** the VJ picks red on column 4
- **THEN** its header is tinted red, also after saving and reopening
