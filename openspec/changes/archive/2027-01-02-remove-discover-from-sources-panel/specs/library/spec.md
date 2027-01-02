## MODIFIED Requirements

### Requirement: Sources grid
The browser's Sources tab SHALL show the library as a grid of thumbnails by default, with a list view as an option and a tile size control. It SHALL show My library by default, with chips for Favorites, Recent, each crate and Unwanted, filters for kind, intensity and audio-reactive, and a search box matching name, description, credit, categories and tags that takes typing without clicking it first. The Effects tab SHALL use the same grid limited to effects. Not reviewed items SHALL appear only in the Discover layout.

#### Scenario: Find a tunnel
- **WHEN** the VJ types "tunnel" with the Sources tab open
- **THEN** the grid shows only My library items matching "tunnel", and the count shows how many matched

#### Scenario: Thousands of new presets
- **WHEN** a pack of 10,000 MilkDrop presets is installed and none is reviewed
- **THEN** the Sources tab shows no chip or count for them, and the Discover layout offers them one at a time

### Requirement: Thumbnails
Each Kept or Unwanted item SHALL get a thumbnail rendered in the background and cached, without dropping output frames. A Not reviewed item's thumbnail SHALL be rendered only once a screen shows the item. The VJ SHALL be able to set the thumbnail to the Preview's current frame.

#### Scenario: First launch with a large pack
- **WHEN** openVJ starts with thousands of items that have no thumbnail yet
- **THEN** tiles show a placeholder, fill in over time, and the output frame rate is unaffected

#### Scenario: Not reviewed pack
- **WHEN** 10,000 Not reviewed presets have no thumbnail
- **THEN** openVJ renders none of them until the Discover layout lists one as up next
