## ADDED Requirements

### Requirement: Effect menu
Every effect card SHALL have a menu in its header with Copy, Paste after, Paste settings, Duplicate, Reset to defaults, the presets saved for that effect type and Save preset…, like the menu in a Resolume effect's header. The fixed Transform cards SHALL offer Copy, Paste settings and Reset to defaults. Every action SHALL be one undo step.

#### Scenario: Reset
- **WHEN** the VJ picks Reset to defaults on a Blur whose radius is mapped to Bass
- **THEN** the Blur's values go back to their defaults, the mapping is removed, and Cmd+Z brings them back

### Requirement: Copy and paste effects
Copy SHALL put the effect, with its values, mappings, mix and bypass, on openVJ's clipboard. Paste after SHALL insert a copy after the card it was picked on, in any chain of any clip, layer, group or the composition. Paste settings SHALL replace the values of an effect of the same type and SHALL NOT be offered for a different type. The chain header SHALL offer Copy chain and Paste, which appends the copied effect or chain. A pasted effect SHALL have its own feedback buffers.

#### Scenario: Move a look between clips
- **GIVEN** clip A has Edges then Acuarela, tuned
- **WHEN** the VJ picks Copy chain on clip A's effects and Paste on clip B's effects
- **THEN** clip B gets Edges then Acuarela with the same values, and changing B's Acuarela doesn't change A's

#### Scenario: Paste settings only on the same type
- **GIVEN** a Bloom is on the clipboard
- **WHEN** the VJ opens the menu of a Blur
- **THEN** Paste settings is dimmed and Paste after is available

#### Scenario: Copy a Transform
- **WHEN** the VJ copies clip A's Transform and picks Paste settings on clip B's Transform
- **THEN** clip B gets A's position, scale and rotation

### Requirement: Effect shortcuts
Clicking an effect card's header SHALL select it, shown with an accent border. While an effect is selected, Cmd+C SHALL copy it, Cmd+V SHALL paste after it and Cmd+D SHALL duplicate it (Ctrl on Linux and Windows). With no effect selected these keys SHALL do nothing to effects.

#### Scenario: Duplicate with the keyboard
- **WHEN** the VJ clicks the header of a layer's Mirror and presses Cmd+D
- **THEN** a second Mirror with the same values appears right after it and is selected

### Requirement: Effect presets
Save preset… SHALL save the effect's values, mappings and mix under a name the VJ types, as a preset of that effect type, like Resolume's effect presets. The effect's menu SHALL list the presets of its type by name, and picking one SHALL apply its values to that effect. A preset is a copy: later changes to the effect SHALL NOT change the preset, and saving under an existing name SHALL replace that preset.

#### Scenario: Keep a look
- **GIVEN** the VJ tuned an Acuarela and saved it as "Wet edges"
- **WHEN** the VJ adds Acuarela to another clip and picks "Wet edges" in its menu
- **THEN** the new Acuarela gets the saved values

#### Scenario: Missing parameter
- **GIVEN** a preset saved before the effect gained a new parameter
- **WHEN** the preset is applied
- **THEN** the saved parameters take their saved values and the new one keeps its default

### Requirement: Chain presets
The chain header SHALL offer Save chain as preset… and a list of saved chain presets; picking one SHALL append its effects to the chain.

#### Scenario: Reuse a stack
- **GIVEN** a saved chain preset "Watercolour" with Edges and Acuarela
- **WHEN** the VJ picks it on a layer that has Mirror
- **THEN** the layer's chain becomes Mirror, Edges, Acuarela

### Requirement: Effect preset files
Effect presets SHALL be saved as JSON files with the `.ovjfx` extension, in `~/Documents/openVJ/Presets/Effects/<effect name>/` for one effect and `~/Documents/openVJ/Presets/Effects/Chains/` for chains, with values saved by parameter name. Files added to these folders SHALL be listed the next time a menu opens. A file saved by a newer openVJ or that doesn't parse SHALL be skipped.

#### Scenario: Share a preset
- **WHEN** the VJ copies `Wet edges.ovjfx` into another Mac's `~/Documents/openVJ/Presets/Effects/Acuarela/`
- **THEN** "Wet edges" is listed in Acuarela's menu there
