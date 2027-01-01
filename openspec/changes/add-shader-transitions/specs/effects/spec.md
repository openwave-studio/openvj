## ADDED Requirements

### Requirement: Transition files
openVJ SHALL load two kinds of file as transitions, from the bundled shaders and the effect folders, with hot reload and error reporting as for effects: an ISF file with image inputs `startImage` and `endImage` and a float input `progress` (the ISF convention), and a gl-transitions `.glsl` file, used as written. Transitions SHALL be listed only in the Transition picker, never with effects or sources.

#### Scenario: ISF transition
- **WHEN** an ISF file with `startImage`, `endImage` and `progress` inputs is in an effect folder
- **THEN** it is offered as a transition, not as an effect, and `progress` is driven by the transition rather than shown as a setting

#### Scenario: Needs a third picture
- **WHEN** a transition file reads a displacement or luma map that openVJ can't supply
- **THEN** it is reported with the other effect errors and not offered

### Requirement: gl-transitions settings
A gl-transitions file's `uniform` lines SHALL become its settings, with the default from the `// = value` comment and the range, colour picker and label from its `@range`, `@color` and `@param` comments.

#### Scenario: Dropped in gl-transitions file
- **WHEN** a gl-transitions `.glsl` file is saved into the user's effects folder
- **THEN** it appears in the Transition picker within about a second, under its file name, with its uniforms as settings

### Requirement: Extra image inputs by name
Every image input of an ISF file SHALL be readable in the shader under its own name with the same `IMG_*` helpers as `inputImage`. An image input nobody supplies a picture for SHALL read as transparent.

#### Scenario: Two pictures
- **WHEN** a transition file samples `startImage` and `endImage`
- **THEN** it reads the outgoing and the incoming clip

### Requirement: Bundled transition packs
openVJ SHALL ship the gl-transitions collection (MIT, with the two BSD-licensed files keeping their notices) as the pack folder `gl-transitions`, every file that compiles and needs no extra picture, unchanged, and the Vidvox pack's wipes and dissolves. Their licences and authors SHALL be credited in THIRD_PARTY_NOTICES.md and Settings → About.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** the Transition picker lists the picks first and the rest of the bundled transitions under them
