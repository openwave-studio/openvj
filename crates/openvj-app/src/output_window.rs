//! The output windows: plain windows that the show thread presents to.
//!
//! Slint draws its own windows on the interface thread, so a Slint output window can only be
//! as steady as the interface. These are bare winit windows in Slint's event loop instead.
//! The app says what it wants through [`Desk`] (which windows show, their titles, where they
//! go fullscreen); [`Handler`] creates and changes the real windows from inside the event
//! loop and hands each window's surface to the show thread. F or a double-click toggles
//! fullscreen and Esc leaves it, as before.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use openvj_render::wgpu;
use slint::winit_030::winit::dpi::LogicalSize;
use slint::winit_030::winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use slint::winit_030::winit::event_loop::ActiveEventLoop;
use slint::winit_030::winit::keyboard::{Key, NamedKey};
use slint::winit_030::winit::window::{Fullscreen, Window, WindowId};
use slint::winit_030::{CustomApplicationHandler, EventResult};

use crate::show::{Gate, WindowSink, WindowSurface};

/// Two clicks this close together are a double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// Where an output window sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    /// A normal window the VJ can drag to any display.
    #[default]
    Window,
    /// Fullscreen on the display it is on.
    Fullscreen,
    /// Fullscreen on this display, by its position in the system's list.
    Display(usize),
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Wanted {
    visible: bool,
    title: String,
    place: Place,
}

#[derive(Default)]
struct Inner {
    wanted: Vec<Wanted>,
    /// The VJ pressed a window's close button.
    closed: bool,
}

/// What the app wants of the output windows. Window `i` shows screen `i` of the output setup.
#[derive(Clone, Default)]
pub struct Desk(Rc<RefCell<Inner>>);

impl Desk {
    fn with<T>(&self, index: usize, f: impl FnOnce(&mut Wanted) -> T) -> T {
        let mut inner = self.0.borrow_mut();
        if inner.wanted.len() <= index {
            inner.wanted.resize_with(index + 1, Wanted::default);
        }
        f(&mut inner.wanted[index])
    }

    /// Shows or hides window `index`. A hidden window leaves fullscreen.
    pub fn show(&self, index: usize, visible: bool) {
        self.with(index, |w| {
            w.visible = visible;
            if !visible {
                w.place = Place::Window;
            }
        });
    }

    pub fn is_visible(&self, index: usize) -> bool {
        self.0.borrow().wanted.get(index).is_some_and(|w| w.visible)
    }

    pub fn set_title(&self, index: usize, title: &str) {
        self.with(index, |w| {
            if w.title != title {
                w.title = title.to_owned();
            }
        });
    }

    pub fn place(&self, index: usize, place: Place) {
        self.with(index, |w| w.place = place);
    }

    /// How many windows have been asked for so far.
    pub fn len(&self) -> usize {
        self.0.borrow().wanted.len()
    }

    /// Whether the VJ pressed a window's close button since the last call.
    pub fn take_closed(&self) -> bool {
        std::mem::take(&mut self.0.borrow_mut().closed)
    }
}

/// The window title for a screen of the output setup.
pub fn title(screen_name: &str) -> String {
    match screen_name {
        "" => "openVJ Output".to_owned(),
        name => format!("openVJ Output · {name}"),
    }
}

struct Real {
    window: Arc<Window>,
    shown: Wanted,
    last_click: Option<Instant>,
}

/// Creates and changes the real windows from inside the event loop.
pub struct Handler {
    desk: Desk,
    gpu: (wgpu::Instance, wgpu::Adapter),
    sink: WindowSink,
    gate: Gate,
    windows: Vec<Option<Real>>,
}

impl Handler {
    pub fn new(desk: Desk, instance: wgpu::Instance, adapter: wgpu::Adapter, sink: WindowSink, gate: Gate) -> Self {
        Self { desk, gpu: (instance, adapter), sink, gate, windows: Vec::new() }
    }

    fn create(&self, event_loop: &ActiveEventLoop, index: usize, wanted: &Wanted) -> Option<Real> {
        let attributes = Window::default_attributes()
            .with_title(wanted.title.clone())
            .with_inner_size(LogicalSize::new(960.0, 540.0));
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                eprintln!("openVJ: could not open an output window: {e}");
                return None;
            }
        };
        let surface = match self.gpu.0.create_surface(window.clone()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("openVJ: could not draw to an output window: {e}");
                return None;
            }
        };
        let caps = surface.get_capabilities(&self.gpu.1);
        // The same formats the interface draws to, so the picture looks the same in both.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .or_else(|| caps.formats.first().copied())?;
        let alpha = match caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            true => wgpu::CompositeAlphaMode::Opaque,
            false => caps.alpha_modes.first().copied().unwrap_or(wgpu::CompositeAlphaMode::Auto),
        };
        let size = window.inner_size();
        let Some(mut config) = surface.get_default_config(&self.gpu.1, size.width, size.height) else {
            eprintln!("openVJ: this GPU can't draw to an output window");
            return None;
        };
        config.format = format;
        config.alpha_mode = alpha;
        // In step with the display the window is on.
        config.present_mode = wgpu::PresentMode::AutoVsync;
        self.sink.surface(index, WindowSurface { surface, config });
        let shown = Wanted { visible: true, title: wanted.title.clone(), place: Place::Window };
        Some(Real { window, shown, last_click: None })
    }

    /// Makes the real windows match what the app wants.
    fn reconcile(&mut self, event_loop: &ActiveEventLoop) {
        let wanted = self.desk.0.borrow().wanted.clone();
        if self.windows.len() < wanted.len() {
            self.windows.resize_with(wanted.len(), || None);
        }
        for (i, want) in wanted.iter().enumerate() {
            if self.windows[i].is_none() {
                if !want.visible {
                    continue;
                }
                self.windows[i] = self.create(event_loop, i, want);
            }
            let Some(real) = &mut self.windows[i] else { continue };
            if real.shown.visible != want.visible {
                if !want.visible {
                    real.window.set_fullscreen(None);
                    real.shown.place = Place::Window;
                }
                real.window.set_visible(want.visible);
                self.sink.visible(i, want.visible);
                real.shown.visible = want.visible;
            }
            if real.shown.title != want.title {
                real.window.set_title(&want.title);
                real.shown.title.clone_from(&want.title);
            }
            if want.visible && real.shown.place != want.place {
                match want.place {
                    Place::Window => real.window.set_fullscreen(None),
                    Place::Fullscreen => real.window.set_fullscreen(Some(Fullscreen::Borderless(None))),
                    Place::Display(m) => {
                        // A display that has gone leaves the window where it is.
                        if let Some(monitor) = real.window.available_monitors().nth(m) {
                            real.window.set_fullscreen(Some(Fullscreen::Borderless(Some(monitor))));
                        }
                    }
                }
                real.shown.place = want.place;
            }
        }
    }

    fn index_of(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|w| w.as_ref().is_some_and(|r| r.window.id() == id))
    }

    /// F and a double-click: fullscreen on the display the window is on, or back to a window.
    fn toggle_fullscreen(&self, index: usize) {
        let fullscreen = self.windows[index].as_ref().is_some_and(|r| r.window.fullscreen().is_some());
        self.desk.place(index, if fullscreen { Place::Window } else { Place::Fullscreen });
    }
}

impl CustomApplicationHandler for Handler {
    /// Slint makes its windows, and configures their surfaces, in the turn the event loop
    /// starts with.
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) -> EventResult {
        self.gate.hold();
        EventResult::Propagate
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, _cause: StartCause) -> EventResult {
        // Holds last for one turn: whatever Slint had to configure, it has done by now.
        self.gate.release();
        self.reconcile(event_loop);
        EventResult::Propagate
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        _winit_window: Option<&Window>,
        _slint_window: Option<&slint::Window>,
        event: &WindowEvent,
    ) -> EventResult {
        let Some(index) = self.index_of(window_id) else {
            // One of Slint's windows: it configures its surface when its size changes.
            if matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
                self.gate.hold();
            }
            return EventResult::Propagate;
        };
        match event {
            WindowEvent::Resized(size) => self.sink.resized(index, (size.width, size.height)),
            WindowEvent::CloseRequested => self.desk.0.borrow_mut().closed = true,
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !event.repeat => {
                match &event.logical_key {
                    Key::Named(NamedKey::Escape) => self.desk.place(index, Place::Window),
                    Key::Character(c) if c.eq_ignore_ascii_case("f") => self.toggle_fullscreen(index),
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let now = Instant::now();
                let Some(real) = &mut self.windows[index] else { return EventResult::PreventDefault };
                let double = real.last_click.is_some_and(|t| now.duration_since(t) <= DOUBLE_CLICK);
                real.last_click = (!double).then_some(now);
                if double {
                    self.toggle_fullscreen(index);
                }
            }
            _ => {}
        }
        self.reconcile(event_loop);
        EventResult::PreventDefault
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_a_window_takes_it_out_of_fullscreen() {
        let desk = Desk::default();
        desk.show(1, true);
        desk.place(1, Place::Display(2));
        desk.set_title(1, &title("Left"));
        assert!(desk.is_visible(1) && !desk.is_visible(0) && !desk.is_visible(7));
        assert_eq!(desk.len(), 2);
        assert_eq!(desk.0.borrow().wanted[1].title, "openVJ Output · Left");
        desk.show(1, false);
        assert_eq!(desk.0.borrow().wanted[1].place, Place::Window);
        assert_eq!(title(""), "openVJ Output");
    }
}
