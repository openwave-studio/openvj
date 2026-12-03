# Spec Delta

## ADDED Requirements

### Requirement: Guides
Each screen SHALL have an Input Selection guide and an Output Transformation guide, like Resolume's Screen Guides: a picture drawn over that stage's canvas in the mapping window at an adjustable opacity (25% by default), never on the output. A guide SHALL be an image file or, for openVJ only, a live camera. Guide images and opacities in Resolume Advanced Output presets SHALL import.

#### Scenario: Photo of the venue
- **GIVEN** a photo of the stage taken from the projector's position
- **WHEN** the VJ picks it as Screen 1's Output guide
- **THEN** the Output transformation canvas shows the photo over the content at 25%, and the projector shows only the content

#### Scenario: Camera guide
- **GIVEN** a camera pointed at the set
- **WHEN** the VJ picks the camera as the Output guide
- **THEN** the canvas shows the live camera picture while the mapping window is open on Output transformation

#### Scenario: Imported guide
- **GIVEN** a Resolume preset whose screen has an Output guide image at 40%
- **WHEN** it is imported
- **THEN** the screen's Output guide is that image file at 40%

### Requirement: Detect surfaces
With an Output guide set, the mapping window SHALL offer Detect surfaces: it finds the main surfaces in the guide picture by Edges, Brightness or Colour, with Sensitivity, Minimum size and Simplify controls and a live preview of the outlines, and Create masks SHALL add one screen mask per surface with Invert on, so content shows only on the surfaces.

#### Scenario: Boxes on a stage
- **GIVEN** an Output guide photo of three white boxes on a dark stage
- **WHEN** the VJ opens Detect surfaces with Brightness and clicks Create masks
- **THEN** three masks outline the boxes, and the output shows content only on them

#### Scenario: Specks ignored
- **WHEN** the picture has small bright spots below the Minimum size
- **THEN** no masks are made for them

### Requirement: Snap and weld points
While the VJ drags a point, a slice or a mask, it SHALL snap to the canvas edges and centre and to the points and edges of the other slices and masks on that stage, within a few pixels, as Resolume's Input Selection snaps slices to the stage edges, the centre and each other. Points of different slices or masks at the same spot SHALL stay welded: dragging one moves the others. Holding Ctrl SHALL drag without snapping or welding, and a Snap button SHALL turn both off.

#### Scenario: Two slices meet
- **GIVEN** two slices side by side with a small gap
- **WHEN** the VJ drags the left slice's top-right corner near the right slice's top-left corner
- **THEN** the corner lands exactly on it

#### Scenario: Shared corner
- **GIVEN** two slices sharing a corner
- **WHEN** the VJ drags that corner
- **THEN** both slices follow it

#### Scenario: Pull apart
- **WHEN** the VJ holds Ctrl and drags the shared corner
- **THEN** only the slice under the pointer changes
