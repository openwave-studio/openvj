## 1. Guides

- [ ] 1.1 Model: Input and Output guide per screen (image file or camera, opacity); old files load
- [ ] 1.2 Import Resolume ScreenGuide (type 0 Input, type 1 Output) image path and Opacity; drop the "not imported" note
- [ ] 1.3 Mapping window: guide menu (None, Image…, cameras), opacity bar, drawn over the canvas of its stage
- [ ] 1.4 Camera guide: open the camera while the mapping window shows the Output stage, close it otherwise
- [ ] 1.5 Tests: guide serde defaults, import of both guide types

## 2. Detect surfaces

- [ ] 2.1 Detection on RGBA pixels: Edges, Brightness, Colour; Sensitivity, Minimum size, Simplify; outlines in screen pixels
- [ ] 2.2 Detect panel with live preview outlines; Create masks adds one inverted mask per surface
- [ ] 2.3 Tests: finds rectangles on a synthetic picture by each method; minimum size drops specks; simplify reduces points

## 3. Snap and weld

- [ ] 3.1 Editor: snap dragged points and moved layers to canvas edges/centre and other layers' points and edges, within reach
- [ ] 3.2 Weld: points at the same spot on other layers move with the dragged point; Ctrl skips snap and weld
- [ ] 3.3 Snap button in the mapping window
- [ ] 3.4 Tests: snap to a corner, an edge, the centre; welded corners move together; Ctrl drag moves one point

## 4. Finish

- [ ] 4.1 README "What works"; archive the change
