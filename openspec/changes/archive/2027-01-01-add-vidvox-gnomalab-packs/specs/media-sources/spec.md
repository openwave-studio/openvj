## ADDED Requirements

### Requirement: Bundled Vidvox and Gnomalab shaders
openVJ SHALL ship the ISF files it can load from Vidvox's ISF-Files collection and from Gnomalab's VDMX ISF Effects Suite, unchanged, each pack in its own folder with its MIT licence and credits. Files openVJ cannot load yet SHALL NOT be bundled.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** the library lists the packs Vidvox and Gnomalab, with Vidvox's generators in the Sources tab and both packs' effects in the Effects tab

#### Scenario: Imported picture
- **WHEN** the VJ adds a bundled effect that imports a picture, such as Vidvox's CRT mask
- **THEN** the effect draws with its picture
