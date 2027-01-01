## ADDED Requirements

### Requirement: Fosfora particle pieces
openVJ SHALL run the `particles` section of a fosfora effect file as written: the simulation shader it names, its emitter, lifetime curves, colours, trails and way of drawing, at the particle count the file asks for times the Particles quality. The particles SHALL be drawn over the file's passes and under its finish. The simulation SHALL read the same audio values as the file's other shaders.

#### Scenario: Particle piece as a clip
- **WHEN** the VJ drops Fosfora's Murmur on a clip slot and triggers it
- **THEN** its flock moves over its background, and reacts to the music with AUDIO on

#### Scenario: Picture made of particles
- **WHEN** the VJ plays Fosfora's Raster
- **THEN** its picture appears built from particles, which scatter and return with the music

#### Scenario: Lattice
- **WHEN** the VJ plays one of Fosfora's Lattice pieces
- **THEN** a 3D cellular automaton grows and is shown as a lit volume

#### Scenario: Simulation shader edited
- **WHEN** the VJ saves a change to the simulation shader of a playing particle piece
- **THEN** the clip picks the change up without being relaunched

### Requirement: Particles quality
Settings SHALL offer a Particles quality (Low, Medium, High, Ultra) that scales every particle piece's count, defaulting to High, which is the count each file asks for. Thumbnails and previews SHALL use a small fixed count.

#### Scenario: Slower machine
- **WHEN** the VJ sets Particles to Low
- **THEN** particle pieces restart with fewer particles and the frame rate recovers

## MODIFIED Requirements

### Requirement: Bundled Fosfora pack
openVJ SHALL ship fosfora's pieces as the pack folder `fosfora`, with fosfora's licence and author credited in THIRD_PARTY_NOTICES.md and Settings → About: the shader pieces, the particle simulations and the Lattice pieces, unchanged except that the pictures some particle pieces are made of MAY be scaled down. A hand-picked few SHALL start in My library; the rest SHALL be in Discover.

#### Scenario: Fresh install
- **WHEN** openVJ starts for the first time
- **THEN** Discover lists the Fosfora pack and My library holds the picks

### Requirement: Fosfora effect files
openVJ SHALL load fosfora effect files (`.pfx`, with the `.wgsl` shaders they name) from the bundled shaders and the effect folders, unchanged, with hot reload and error reporting as for ISF files. A file that draws on its own SHALL be listed as a generator and one that reads the picture under it (`@backdrop`) as an effect. Its Float, Bool, Color and Point2D inputs SHALL be settings that map, save and copy like any effect's.

#### Scenario: Dropped in fosfora file
- **WHEN** a `.pfx` file and its shader are saved into the user's effects folder
- **THEN** it appears in Sources or Effects within about a second, under its name, with its inputs as settings

#### Scenario: Shader edited
- **WHEN** the VJ saves a change to a `.wgsl` file a playing fosfora clip uses
- **THEN** the clip picks the change up without being relaunched

#### Scenario: Needs something openVJ lacks
- **WHEN** a `.pfx` file's particle section asks for a Gaussian-splat scene, a video, a camera or a 3D model
- **THEN** it is reported with the other effect errors, saying what it needs, and is not offered
