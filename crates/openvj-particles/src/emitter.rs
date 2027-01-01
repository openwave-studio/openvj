// Adapted from fosfora (crates/fosfora-app/src/gpu/particle/emitter.rs at 96497a6), © 2025-2026 Kevin Raymond,
// MIT OR Apache-2.0. See the crate documentation for what was changed.

use serde::{Deserialize, Serialize};

/// Emitter shape and position definition for .pfx files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmitterDef {
    #[serde(default = "default_shape")]
    pub shape: String,
    #[serde(default)]
    pub radius: f32,
    #[serde(default)]
    pub position: [f32; 2],
    /// Image file path (relative to assets/images/) for "image" shape emitters.
    #[serde(default)]
    pub image: String,
    /// Video file path (relative to assets/videos/) or "webcam" for live source.
    /// Only used with "image" shape emitters.
    #[serde(default)]
    pub video: String,
    /// 3D model path (`.glb`/`.gltf` mesh or `.ply`/`.splat` cloud) rendered to a
    /// frame and sampled like an image (#1993). Absolute, or relative to
    /// assets/models/. Only used with "image" shape emitters, and takes
    /// precedence over `image` when both are set.
    #[serde(default)]
    pub model: String,
}

impl Default for EmitterDef {
    fn default() -> Self {
        Self {
            shape: "point".to_string(),
            radius: 0.0,
            position: [0.0, 0.0],
            image: String::new(),
            video: String::new(),
            model: String::new(),
        }
    }
}

fn default_shape() -> String {
    "point".to_string()
}

impl EmitterDef {
    /// Convert shape string to GPU enum value.
    pub fn shape_index(&self) -> u32 {
        match self.shape.as_str() {
            "point" => 0,
            "ring" => 1,
            "line" => 2,
            "screen" => 3,
            "image" => 4,
            "disc" => 5,
            "cone" => 6,
            _ => 0,
        }
    }
}
