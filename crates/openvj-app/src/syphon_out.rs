//! Syphon outputs: publishes the composition to other apps on macOS, as Resolume publishes
//! "Arena - Composition", plus any layer or group the VJ marks with Send to Syphon.
//!
//! Frames never leave the GPU. The engine keeps a BGRA copy of its output while a client is
//! connected (see `Engine::set_shared_output`), and Syphon's Metal server blits it into its
//! shared IOSurface on a command buffer from wgpu's own Metal queue. Metal runs command
//! buffers on one queue in commit order and tracks the texture, so the blit sees the
//! finished frame without any CPU wait.

use openvj_core::Composition;
use openvj_render::{Engine, Shared};

/// True when this build can send Syphon (macOS with the `syphon` feature).
pub const AVAILABLE: bool = cfg!(all(feature = "syphon", target_os = "macos"));

/// One Syphon output: what it shows, its server name and whether an app receives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub what: Shared,
    /// The server name. Empty for the mix, so other apps list it by the app's name alone
    /// ("openVJ"); a layer or group shows as "openVJ - Layer 2".
    pub name: String,
    /// Whether an app was receiving it at the last frame.
    pub receiving: bool,
}

impl Output {
    /// The name other apps list this output under.
    pub fn listed_as(&self) -> String {
        if self.name.is_empty() { "openVJ".into() } else { format!("openVJ - {}", self.name) }
    }
}

/// The outputs a composition asks for: the mix, then sent groups, then sent layers from the
/// top down (as the grid shows them). Outputs that would share a name get " 2", " 3" added.
pub fn wanted(comp: &Composition) -> Vec<(Shared, String)> {
    let groups = comp.groups.iter().enumerate().filter(|(_, g)| g.syphon);
    let layers = comp.layers.iter().enumerate().rev().filter(|(_, l)| l.syphon);
    let named = groups
        .map(|(i, g)| (Shared::Group(i), g.name.trim(), format!("Group {}", i + 1)))
        .chain(layers.map(|(i, l)| (Shared::Layer(i), l.name.trim(), format!("Layer {}", i + 1))));
    let mut all = vec![(Shared::Output, String::new())];
    for (what, name, fallback) in named {
        let base = if name.is_empty() { fallback } else { name.to_owned() };
        let mut unique = base.clone();
        let mut n = 2;
        while all.iter().any(|(_, taken)| *taken == unique) {
            unique = format!("{base} {n}");
            n += 1;
        }
        all.push((what, unique));
    }
    all
}

/// openVJ's Syphon servers: the mix and every layer or group marked to be sent. Does
/// nothing where Syphon isn't available. It holds no UI state, and `before_render` and
/// `after_render` are its only per-frame entry points, called where the engine renders.
pub struct SyphonOutput {
    #[cfg(all(feature = "syphon", target_os = "macos"))]
    gpu: (wgpu::Device, wgpu::Queue),
    #[cfg(all(feature = "syphon", target_os = "macos"))]
    servers: Vec<(Shared, imp::Server)>,
    /// The Settings switch. On by default; even then frames are only sent while an app receives.
    enabled: bool,
    /// The outputs as of the last frame. Empty while switched off.
    outputs: Vec<Output>,
    /// Why there are no servers, once creating one failed; it isn't retried.
    error: Option<String>,
}

impl SyphonOutput {
    #[cfg_attr(not(all(feature = "syphon", target_os = "macos")), allow(unused_variables))]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            #[cfg(all(feature = "syphon", target_os = "macos"))]
            gpu: (device.clone(), queue.clone()),
            #[cfg(all(feature = "syphon", target_os = "macos"))]
            servers: Vec::new(),
            enabled: AVAILABLE,
            outputs: Vec::new(),
            error: None,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Turns every server on or off. Off removes them, so other apps no longer list openVJ.
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on && AVAILABLE;
        if !self.enabled {
            #[cfg(all(feature = "syphon", target_os = "macos"))]
            self.servers.clear();
            self.outputs.clear();
        }
    }

    /// The outputs as of the last frame: the mix first.
    pub fn outputs(&self) -> &[Output] {
        &self.outputs
    }

    /// True while an app receives `what`.
    pub fn is_receiving(&self, what: Shared) -> bool {
        self.outputs.iter().any(|o| o.what == what && o.receiving)
    }

    /// Why Syphon output couldn't start, if it couldn't.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Call before rendering `comp`. Keeps one server per output, at the composition size
    /// and under its current name, and has the engine share only what some app receives.
    pub fn before_render(&mut self, engine: &mut Engine, comp: &Composition) {
        if !self.enabled {
            engine.share([]);
            return;
        }
        #[cfg_attr(not(all(feature = "syphon", target_os = "macos")), allow(unused_mut))]
        let mut outputs: Vec<Output> =
            wanted(comp).into_iter().map(|(what, name)| Output { what, name, receiving: false }).collect();
        #[cfg(all(feature = "syphon", target_os = "macos"))]
        {
            let size = engine.size();
            // Drop servers that are no longer wanted, renamed or the wrong size first, so a
            // new one can take a freed name.
            self.servers
                .retain(|(what, s)| s.size == size && outputs.iter().any(|o| o.what == *what && o.name == s.name));
            for o in &mut outputs {
                if self.error.is_none() && !self.servers.iter().any(|(what, _)| *what == o.what) {
                    match imp::Server::new(&self.gpu.0, &o.name, size) {
                        Ok(s) => self.servers.push((o.what, s)),
                        Err(e) => {
                            eprintln!("Syphon output unavailable: {e}");
                            self.error = Some(e);
                        }
                    }
                }
                o.receiving = self.servers.iter().any(|(what, s)| *what == o.what && s.has_clients());
            }
        }
        engine.share(outputs.iter().filter(|o| o.receiving).map(|o| o.what));
        self.outputs = outputs;
    }

    /// Call after rendering a frame: hands each received picture to its Syphon server.
    #[cfg_attr(not(all(feature = "syphon", target_os = "macos")), allow(unused_variables))]
    pub fn after_render(&self, engine: &Engine) {
        #[cfg(all(feature = "syphon", target_os = "macos"))]
        for (what, server) in &self.servers {
            if let Some(target) = engine.shared(*what) {
                server.publish(&self.gpu.1, &target.texture);
            }
        }
    }
}

#[cfg(all(feature = "syphon", target_os = "macos"))]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_metal::{MTLCommandBuffer, MTLCommandQueue};
    use wgpu::hal::api::Metal;

    pub struct Server {
        server: syphon_core::SyphonServer,
        pub name: String,
        pub size: (u32, u32),
    }

    impl Server {
        /// A Syphon Metal server on wgpu's own Metal device, so textures can be shared directly.
        pub fn new(device: &wgpu::Device, name: &str, size: (u32, u32)) -> Result<Self, String> {
            if !syphon_core::is_available() {
                return Err("Syphon.framework could not be loaded".into());
            }
            // SAFETY: the raw device is only passed to Syphon, which retains it.
            let hal = unsafe { device.as_hal::<Metal>() }.ok_or("the GPU isn't running on Metal")?;
            let raw: *mut AnyObject = Retained::as_ptr(hal.raw_device()).cast_mut().cast();
            let server = syphon_core::SyphonServer::new_with_name_and_device(name, raw, size.0, size.1)
                .map_err(|e| e.to_string())?;
            Ok(Self { server, name: name.to_owned(), size })
        }

        pub fn has_clients(&self) -> bool {
            self.server.has_clients()
        }

        /// Publishes `texture` (Bgra8Unorm, `size`, from the server's device). Syphon encodes
        /// a GPU copy on a new command buffer from wgpu's queue, committed after everything
        /// wgpu has submitted so far.
        pub fn publish(&self, queue: &wgpu::Queue, texture: &wgpu::Texture) {
            // SAFETY: the raw handles are used only within this call, on the thread that
            // owns the wgpu queue, and the command buffer is committed before returning.
            unsafe {
                let (Some(queue), Some(texture)) = (queue.as_hal::<Metal>(), texture.as_hal::<Metal>()) else {
                    return;
                };
                let Some(commands) = queue.as_raw().commandBuffer() else { return };
                let tex: *mut AnyObject = std::ptr::from_ref(texture.raw_handle()).cast_mut().cast();
                let cmd: *mut AnyObject = Retained::as_ptr(&commands).cast_mut().cast();
                self.server.publish_metal_texture(tex, cmd);
                commands.commit();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_follow_the_sent_layers_and_groups_with_unique_names() {
        let mut comp = Composition::new(64, 36, 4, 1);
        assert_eq!(wanted(&comp), [(Shared::Output, String::new())], "only the mix by default");

        comp.layers[0].name = "Cam".into();
        comp.layers[2].name = " Cam ".into();
        comp.layers[3].name = String::new();
        for l in [0, 2, 3] {
            comp.layers[l].syphon = true;
        }
        let g = comp.group_layers(&[0, 1]).unwrap();
        comp.groups[g].name = "Cam".into();
        comp.groups[g].syphon = true;
        let names: Vec<(Shared, String)> = wanted(&comp);
        assert_eq!(
            names,
            [
                (Shared::Output, String::new()),
                (Shared::Group(0), "Cam".into()),
                (Shared::Layer(3), "Layer 4".into()),
                (Shared::Layer(2), "Cam 2".into()),
                (Shared::Layer(0), "Cam 3".into()),
            ]
        );
        let out = Output { what: Shared::Layer(2), name: "Cam 2".into(), receiving: false };
        assert_eq!(out.listed_as(), "openVJ - Cam 2");
        assert_eq!(Output { what: Shared::Output, name: String::new(), receiving: true }.listed_as(), "openVJ");
    }
}
