## ADDED Requirements

### Requirement: Steady output
The output windows and the Syphon output SHALL keep their frame rate whatever the main window is doing. Each output window SHALL show new frames in step with its display's refresh rate. Clip triggers from MIDI, OSC and mapped keys SHALL take effect on the output while the main window is busy.

#### Scenario: File dialog
- **GIVEN** a show running on a projector
- **WHEN** the VJ opens a file dialog in the main window and browses for a while
- **THEN** the projector keeps showing the moving mix without a freeze

#### Scenario: Busy interface
- **GIVEN** a show running on a projector
- **WHEN** the main window is slow for a moment, for example while a large library reloads
- **THEN** the projector does not drop frames because of it

#### Scenario: Trigger during a stall
- **GIVEN** a clip mapped to a MIDI pad
- **WHEN** the VJ hits the pad while the main window is busy
- **THEN** the clip starts on the output at once

#### Scenario: Fast display
- **GIVEN** an output window on a display that refreshes 120 times a second
- **WHEN** the show is running
- **THEN** the output window shows up to 120 frames a second, even if the main window draws fewer
