# Design

## Face tracking: MediaPipe models on tract, not Apple Vision

Two ways to follow a face natively were weighed.

- **Apple Vision** (`VNDetectFaceLandmarksRequest`): nothing to bundle and it runs on the Neural Engine, but it is macOS only, gives 76 flat points and angles rather than a 3D fit, and can't be run in the cloud containers where openVJ is developed and on Linux CI.
- **MediaPipe's own models** (chosen): the two TFLite files inside `face_landmarker.task`, the BlazeFace short-range detector (230 KB) and the 478-point face mesh (2.5 MB), both Apache-2.0. They load with `tract-tflite`, a pure-Rust runtime, so there is no TensorFlow, no C++ and no extra dylib to sign. The same landmark ids X-Ray Mirror fits its models to are available, and the tracker runs and is tested on Linux as well as macOS.

The blendshape model is not used. Jaw opening comes from the gap between the inner lips.

Measured in a 4-core cloud container while a build was running: detector 4 ms, landmarks 87 ms. Apple Silicon should be several times faster. If it isn't fast enough on the maintainer's Mac, Vision or Core ML can replace the runtime behind the same tracker interface.

## Threading

The tracker owns one worker thread. The app hands it the newest frame of each clip that has an X-Ray effect on screen, only when the worker is idle (one pending frame, newest wins), and reads back the latest head fit each frame. The render loop never waits: a slow tracker makes the overlay follow the head a little late, it doesn't drop output frames. The worker starts with the first X-Ray effect and sleeps when none is on screen.

Per frame the worker runs the detector only when it has no face. Otherwise it crops around last frame's landmarks, as MediaPipe does.

## Head fit

MediaPipe's JavaScript returns a face transform matrix from its geometry module. That module isn't in the model files, so openVJ fits the head itself: a least-squares similarity transform (rotation, one scale, shift; Horn's quaternion method) from the 13 fit points of the head model to the same 13 landmarks in the picture, depth included. The overlay is drawn with a parallel projection. The fit is smoothed over time as X-Ray Mirror does.

## Drawing

The effect is a built-in with an ISF-style input list, like the Shapes generator, so parameters, mappings, MIDI, OSC and presets work unchanged. The renderer draws it natively in one render pass: the input picture, a dark veil in the shape of the head (which hides the real face as far as Real me says), then each enabled layer with additive blending and a rim-light shader (`xray.wgsl`, after X-Ray Mirror's). There is no depth buffer, as in the original's X-ray look. The picture's alpha is left as it was.

The head fit is kept per clip, in the clip picture's own coordinates. The effect should sit before anything that moves the picture (a layer's Transform); in a clip's chain it runs after the clip's own Transform, so that Transform should be left alone for now.

## Data files

`assets/anatomy/head.bin` and `head.json` (seven meshes with 16-bit positions and indices, the jaw pivot and the fit points, cut from X-Ray Mirror's page without the hand bones) and `assets/face-tracking/*.tflite` are read at start-up from `Contents/Resources/assets` in the app or `assets/` next to the source, as the bundled shaders are.
