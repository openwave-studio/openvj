# colour-pools Specification

## Purpose

A composition carries weighted colour palettes, and one active pool, that sources take their colours from, so a whole set can be recoloured at once.

## Requirements

### Requirement: Colour pools
A composition SHALL hold colour pools: named lists of 2 to 8 colours, each with a weight that sets how often it is picked. openVJ SHALL ship built-in pools, and the VJ SHALL be able to add, rename, edit, duplicate and delete pools on the Composition tab. Pools SHALL be saved with the composition.

#### Scenario: Weighted colours
- **GIVEN** a pool with black at weight 6 and cyan at weight 1
- **WHEN** a generator colours 700 shapes from it
- **THEN** about 600 are black and about 100 are cyan

#### Scenario: Saved
- **WHEN** a composition with an edited pool is saved and reopened
- **THEN** the pool has the same name, colours and weights

### Requirement: Active pool
One pool SHALL be the active pool. Sources set to follow the active pool SHALL take their colours from it, and SHALL change at once when another pool is made active. The active pool SHALL be switchable from the Composition tab and with next and previous pool targets for MIDI, keyboard and OSC.

#### Scenario: Recolour the set
- **GIVEN** three playing clips that follow the active pool
- **WHEN** the VJ makes another pool active
- **THEN** all three clips change to the new pool's colours on the next frame

#### Scenario: Stable picks
- **WHEN** a clip following a pool keeps playing and the pool does not change
- **THEN** each shape keeps the colour it was given, without flicker

### Requirement: Pool from an image
The VJ SHALL be able to make a pool from an image file: openVJ picks up to 8 dominant colours and sets each weight by how much of the image it covers.

#### Scenario: From a poster
- **WHEN** the VJ makes a pool from a mostly black poster with red and white type
- **THEN** the new pool holds black with a high weight, and red and white with lower weights
