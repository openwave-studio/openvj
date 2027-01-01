## ADDED Requirements

### Requirement: First-launch library
On its first launch openVJ SHALL put in My library the built-in generators and effects, Ghost Arcade's effects and one Ghost Arcade generator per category, and a short list of picks from the other bundled packs. Every other bundled item SHALL start Not reviewed. The choice SHALL be made once and SHALL NOT change a status the VJ has set.

#### Scenario: Fresh install with several packs
- **WHEN** openVJ starts for the first time with the Ghost Arcade, Vidvox and Gnomalab packs bundled
- **THEN** My library holds the built-ins, Ghost Arcade's effects, a generator per category and at most ten items from each of Vidvox and Gnomalab, and the rest of those packs is in Discover

#### Scenario: Updating an existing install
- **WHEN** a VJ who already ran openVJ installs a version with new bundled packs
- **THEN** the new packs' items are Not reviewed and My library is unchanged
