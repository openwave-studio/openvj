# Face tracking models

`face_detector.tflite` (BlazeFace short-range) and `face_landmarks_detector.tflite` (Face Mesh
V2, 478 landmarks) are the TensorFlow Lite models inside Google's MediaPipe
[Face Landmarker](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker) bundle
(`face_landmarker.task`, float16, version 1), unchanged. © Google LLC and the MediaPipe authors,
under the Apache License 2.0 (see LICENSE in this folder).

openVJ's X-Ray effect runs them on the [tract](https://github.com/sonos/tract) runtime to follow
a face. They run on this computer only. No picture leaves it.
