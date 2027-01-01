## MODIFIED Requirements

### Requirement: Bundled Vidvox and Gnomalab shaders
openVJ SHALL ship the ISF files it can load from Vidvox's ISF-Files collection and from Gnomalab's VDMX ISF Effects Suite, unchanged, each pack in its own folder with its MIT licence and credits, including the files that use a vertex shader, an ISF audio input or an extra image input. Files openVJ cannot load SHALL NOT be bundled.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** the library lists the packs Vidvox and Gnomalab, with Vidvox's generators in the Sources tab and both packs' effects in the Effects tab

#### Scenario: Imported picture
- **WHEN** the VJ adds a bundled effect that imports a picture, such as Vidvox's CRT mask
- **THEN** the effect draws with its picture

#### Scenario: Effect with a vertex shader
- **WHEN** the VJ adds the bundled Vidvox Edges, which comes with a vertex shader file
- **THEN** it draws the layer's edges
