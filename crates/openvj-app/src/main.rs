//! openVJ: an open-source, layer-based VJ mixer.

mod app;
mod browser;
mod clip_sound;
mod discover;
mod finder_drop;
mod library;
mod link;
mod mapping;
mod mapping_detect;
mod media_browser;
mod midi;
mod milk_pack;
mod osc;
mod output_window;
mod perf;
mod player;
mod prefs;
mod shadertoy_import;
mod show;
mod synth_controls;
mod syphon_out;
mod transitions;
mod xray;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Context, Result};
use openvj_core::Composition;
use openvj_render::{Engine, wgpu};
use slint::{ComponentHandle, Timer, TimerMode};

use app::App;

slint::include_modules!();

/// Creates the GPU device shared by the engine and the UI renderer.
fn init_gpu() -> Result<(wgpu::Instance, wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .context("no GPU adapter found")?;
    let info = adapter.get_info();
    eprintln!("openVJ: GPU {} ({:?})", info.name, info.backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("openVJ"),
        // DXV and HAP frames are uploaded block-compressed when the GPU can sample BC.
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        required_limits: openvj_render::device_limits(&adapter.limits()),
        ..Default::default()
    }))
    .context("could not open the GPU device")?;
    // wgpu stops the app on any GPU error nobody caught. One of them is expected now and then:
    // configuring a window while the other thread uses the GPU fails, and is tried again (see
    // `show::Gate`). And in a release build no GPU error is worth ending a show for: the frame
    // it hit is lost and the next one goes on.
    device.on_uncaptured_error(std::sync::Arc::new(|error: wgpu::Error| {
        static LOGGED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let text = error.to_string();
        if cfg!(debug_assertions) && !text.contains("Surface::configure") {
            panic!("wgpu error: {text}");
        }
        if LOGGED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 20 {
            eprintln!("openVJ: GPU error, carrying on: {text}");
        }
    }));
    Ok((instance, adapter, device, queue))
}

/// Runs `f` with mutable app state, then pushes UI changes. An edit `f` makes to the
/// composition becomes an undo step. Skips silently if the state is already borrowed
/// (e.g. a modal dialog is open).
fn with_app(
    app: &Rc<RefCell<App>>,
    ui: &slint::Weak<MainWindow>,
    out: &slint::Weak<OutputWindow>,
    f: impl FnOnce(&mut App),
) {
    let (Some(ui), Some(out)) = (ui.upgrade(), out.upgrade()) else { return };
    let Ok(mut app) = app.try_borrow_mut() else { return };
    let app = &mut *app;
    app.history.begin(&app.comp);
    f(app);
    app.history.end(&app.comp);
    app.sync(&ui, &out);
}

fn comp_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("openVJ composition", &["json"]).set_title("openVJ composition")
}

fn playlist_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("openVJ playlist", &[openvj_core::PLAYLIST_EXTENSION])
}

/// Opens openVJ compositions and imports Resolume ones.
fn open_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new()
        .add_filter("Compositions", &["json", "avc"])
        .add_filter("openVJ composition", &["json"])
        .add_filter("Resolume composition", &["avc"])
        .set_title("Open composition")
}

/// macOS: windows created while this is set get no system title bar. Their content fills the
/// whole window and the close/minimise/zoom buttons sit over the app's own top bar, as in openDJ.
/// Only the main window uses it; the output and mapping windows keep their normal frame.
#[cfg(target_os = "macos")]
mod titlebar {
    use std::cell::Cell;

    use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
    use slint::winit_030::winit::window::WindowAttributes;

    /// Width the window buttons take on the left of the top bar.
    pub const INSET: f32 = 70.0;

    thread_local! {
        static HIDE: Cell<bool> = const { Cell::new(false) };
    }

    pub fn hook(attrs: WindowAttributes) -> WindowAttributes {
        if !HIDE.get() {
            return attrs;
        }
        attrs.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
    }

    /// Runs `create` with the title bar hidden for the windows it makes.
    pub fn hidden<T>(create: impl FnOnce() -> T) -> T {
        HIDE.set(true);
        let made = create();
        HIDE.set(false);
        made
    }
}

/// The preference that remembers the Mixer's properties dock height, in pixels.
const DOCK_HEIGHT: &str = "mixer_dock_height";

fn main() -> Result<()> {
    let (instance, adapter, device, queue) = init_gpu()?;
    let gpu = adapter.get_info();
    let gpu = format!("{} ({:?})", gpu.name, gpu.backend);
    // The show thread renders and presents the output; the interface shares the engine with it.
    let comp = Composition::demo();
    let clock = std::time::Instant::now();
    let engine = show::SharedEngine::new(Engine::new(device.clone(), queue.clone(), comp.width, comp.height));
    let show = show::Show::start(engine.clone(), clock);
    let desk = output_window::Desk::default();
    let output_windows =
        output_window::Handler::new(desk.clone(), instance.clone(), adapter.clone(), show.windows(), show.gate());
    let gate = show.gate();

    let selector = slint::BackendSelector::new().with_winit_custom_application_handler(output_windows);
    #[cfg(target_os = "macos")]
    let selector = selector.with_winit_window_attributes_hook(titlebar::hook);
    selector
        .require_wgpu_30(slint::wgpu_30::WGPUConfiguration::Manual { instance, adapter, device, queue })
        .select()
        .context("could not start the UI on this GPU")?;

    // ISF effects from ~/Documents/openVJ/Effects and the standard ISF folders, reloaded on change.
    openvj_core::effect_folders::watch(openvj_core::effect_folders::default_dirs(), openvj_render::check_effect);
    openvj_core::milkdrop::watch(openvj_core::milkdrop::default_dirs());

    // `openvj [composition.json | composition.avc | media folder]`
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    let app = Rc::new(RefCell::new(App::new(engine, show, desk.clone(), clock, comp)));

    #[cfg(target_os = "macos")]
    let ui = titlebar::hidden(MainWindow::new)?;
    #[cfg(not(target_os = "macos"))]
    let ui = MainWindow::new()?;
    #[cfg(target_os = "macos")]
    ui.set_titlebar_inset(titlebar::INSET);
    {
        let w = ui.as_weak();
        ui.on_toggle_maximized(move || {
            if let Some(ui) = w.upgrade() {
                let window = ui.window();
                window.set_maximized(!window.is_maximized());
            }
        });
    }
    // Not shown: the output windows are plain windows (output_window.rs). This one only keeps
    // the signatures that pass it around, until they are cleaned up.
    let out = OutputWindow::new()?;
    {
        let mut a = app.borrow_mut();
        a.perf.gpu = gpu;
        a.perf.main.attach(ui.window());
    }
    // Open in the layout used last time (Mixer the first time).
    // OPENVJ_LAYOUT=n opens layout n (0 Mixer, 1 Player, 2 Synthesis, 3 Discover), for screenshots.
    ui.set_layout(std::env::var("OPENVJ_LAYOUT").ok().and_then(|v| v.parse().ok()).unwrap_or_else(prefs::layout));
    {
        let mut a = app.borrow_mut();
        a.attach(&ui);
        match &arg {
            Some(p) if p.is_dir() => a.set_browser_dir(p.clone()),
            Some(p) => a.open(p),
            None => {}
        }
        if !arg.as_ref().is_some_and(|p| p.is_file()) {
            // Start the demo with its first column playing and its first clip selected.
            a.column_clicked(0);
            a.cell_right_clicked(0, 0);
            a.status_message("Demo loaded. Click a clip to launch it, or a column header to launch the whole column.");
        }
        a.layout_changed(ui.get_layout());
        a.sync(&ui, &out);
    }

    let (w, o) = (ui.as_weak(), out.as_weak());
    macro_rules! on {
        ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
            let (app, w, o) = (app.clone(), w.clone(), o.clone());
            ui.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
        }};
    }

    on!(on_cell_clicked, |a, l: i32, c: i32| a.cell_clicked(l as usize, c as usize));
    on!(on_cell_pressed, |a, l: i32, c: i32| a.cell_pressed(l as usize, c as usize));
    on!(on_cell_released, |a, l: i32, c: i32| a.cell_released(l as usize, c as usize));
    on!(on_cell_right_clicked, |a, l: i32, c: i32| a.cell_right_clicked(l as usize, c as usize));
    on!(on_column_clicked, |a, c: i32| a.column_clicked(c as usize));
    on!(on_layer_selected, |a, l: i32| a.select_layer(l));
    on!(on_layer_opacity, |a, l: i32, v: f32| a.layer_opacity(l, v));
    on!(on_layer_blend, |a, l: i32, m: i32| a.layer_blend(l, m));
    on!(on_layer_bypass, |a, l: i32| a.layer_bypass(l));
    on!(on_layer_solo, |a, l: i32| a.layer_solo(l));
    on!(on_layer_clear, |a, l: i32| a.layer_clear(l));
    on!(on_layer_fold, |a, l: i32| a.layer_fold(l));
    on!(on_grid_group_selected, |a, g: i32| a.grid_group_selected(g));
    on!(on_grid_group_opacity, |a, g: i32, v: f32| a.grid_group(g, |g| g.opacity = v.clamp(0.0, 1.0)));
    on!(on_grid_group_blend, |a, g: i32, m: i32| a
        .grid_group(g, |g| g.blend = openvj_core::BlendMode::from_index(m.max(0) as usize)));
    on!(on_grid_group_bypass, |a, g: i32| a.grid_group(g, |g| g.bypass ^= true));
    on!(on_grid_group_solo, |a, g: i32| a.grid_group(g, |g| g.solo ^= true));
    on!(on_grid_group_fold, |a, g: i32| a.grid_group(g, |g| g.folded ^= true));
    on!(on_grid_group_clear, |a, g: i32| a.grid_group_clear(g));
    on!(on_grid_group_column, |a, g: i32, c: i32| a.grid_group_column(g, c));
    // The Mixer's dock height, set by dragging the divider under the grid.
    if let Some(h) = prefs::number(DOCK_HEIGHT) {
        ui.set_dock_h(h.clamp(200.0, 2000.0) as f32);
    }
    ui.on_dock_resized(|h| prefs::set_number(DOCK_HEIGHT, f64::from(h)));
    on!(on_clear_all, |a| a.clear_all());
    on!(on_undo, |a| a.undo());
    on!(on_redo, |a| a.redo());
    on!(on_add_layer, |a| a.add_layer());
    on!(on_add_column, |a| a.add_column());
    on!(on_deck_clicked, |a, i: i32| a.deck_clicked(i.max(0) as usize));
    on!(on_deck_add, |a| a.deck_add());
    on!(on_deck_renamed, |a, i: i32, t: slint::SharedString| a.deck_renamed(i.max(0) as usize, &t));
    on!(on_deck_remove, |a, i: i32| a.deck_remove(i.max(0) as usize));
    on!(on_remove_layer, |a| a.remove_layer());
    on!(on_tap, |a| a.tap());
    on!(on_nudge_bpm, |a, d: f32| a.nudge_bpm(d));
    on!(on_master_changed, |a, v: f32| a.master(v));
    on!(on_new_comp, |a| a.new_composition());
    on!(on_clear_mapping, |a| a.clear_mapping());
    on!(on_toggle_test_card, |a| a.toggle_test_card());
    on!(on_input_clicked, |a, i: i32| a.input_clicked(i as usize));
    on!(on_input_double_clicked, |a, i: i32| a.input_double_clicked(i as usize));
    on!(on_refresh_inputs, |a| a.refresh_inputs());
    on!(on_file_clicked, |a, i: i32| a.file_clicked(i as usize));
    on!(on_file_double_clicked, |a, i: i32| a.file_double_clicked(i as usize));
    on!(on_browser_up, |a| a.browser_up());
    on!(on_param_set, |a, s: i32, o: i32, i: i32, v: f32| a.param_set(s, o, i as usize, v));
    on!(on_param_mod, |a, s: i32, o: i32, i: i32, m: i32| a.param_mod(s, o, i as usize, m.max(0) as usize));
    on!(on_param_mod_amount, |a, s: i32, o: i32, i: i32, v: f32| a.param_mod_amount(s, o, i as usize, v));
    on!(on_param_mod_tempo, |a, s: i32, o: i32, i: i32, r: i32| a.param_mod_tempo(s, o, i as usize, r));
    on!(on_open_effects_folder, |a| a.open_effects_folder());

    // Drag and drop from the browser and library (ui/drag.slint).
    {
        let g = ui.global::<Drag>();
        g.on_payload(slint::DataTransfer::from);
        macro_rules! dropped {
            ($setter:ident, |$app:ident, $item:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$item: slint::SharedString $(, $arg: $ty)*| {
                    // The drag source may be rebuilt by the sync below and miss its
                    // drag-finished, so the drag ends here too.
                    if let Some(ui) = w.upgrade() {
                        ui.global::<Drag>().invoke_end();
                    }
                    with_app(&app, &w, &o, |$app| $body)
                });
            }};
        }
        dropped!(on_dropped_on_slot, |a, item, l: i32, c: i32, copy: bool| a.drop_on_slot(
            &item,
            l.max(0) as usize,
            c.max(0) as usize,
            copy
        ));
        dropped!(on_dropped_on_layer, |a, item, l: i32, copy: bool| a.drop_on_layer(&item, l.max(0) as usize, copy));
        dropped!(on_dropped_on_chain, |a, item, scope: i32| a.drop_on_chain(&item, scope));
    }

    // Effect card and chain menus: copy/paste and presets (ui/fx_menu.slint).
    {
        let g = ui.global::<FxMenu>();
        macro_rules! fx {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        fx!(on_action, |a, s: i32, i: i32, what: slint::SharedString| a.fx_action(s, i, &what));
        fx!(on_apply_preset, |a, s: i32, i: i32, name: slint::SharedString| a.fx_apply_preset(s, i, &name));
        fx!(on_save_preset, |a, s: i32, i: i32, name: slint::SharedString| a.fx_save_preset(s, i, &name));
        g.on_presets(|kind| app::fx_preset_names(&kind));
    }

    // Colour pools on the Composition tab (ui/pools.slint).
    {
        let g = ui.global::<Pools>();
        macro_rules! pool {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        pool!(on_picked, |a, i: i32| a.pool_pick(i.max(0) as usize));
        pool!(on_renamed, |a, name: slint::SharedString| a.pool_renamed(&name));
        pool!(on_set, |a, swatch: i32, row: i32, v: f32| a.pool_set(swatch.max(0) as usize, row.max(0) as usize, v));
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        g.on_action(move |action, swatch| {
            if action == "image" {
                let dialog = rfd::FileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg"])
                    .set_title("Make a colour pool from an image");
                if let Some(path) = dialog.pick_file() {
                    with_app(&app, &w, &o, |a| a.pool_from_image(&path));
                }
            } else {
                with_app(&app, &w, &o, |a| a.pool_action(&action, swatch.max(0) as usize));
            }
        });
    }

    // The Clip tab's pickers for a generator's image, picture and pool (ui/links.slint).
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.global::<ClipLinks>().on_picked(move |key, index| {
            let index = index.max(0) as usize;
            let choice = app.try_borrow().ok().and_then(|a| a.link_choice(&key, index));
            if choice == Some(app::LinkChoice::ChooseFile) {
                let dialog =
                    rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).set_title("Choose an image");
                if let Some(path) = dialog.pick_file() {
                    with_app(&app, &w, &o, |a| a.link_file(&key, &path));
                }
            } else {
                with_app(&app, &w, &o, |a| a.link_pick(&key, index));
            }
        });
    }

    // The same pickers on effect cards, for an effect's image inputs.
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.global::<ClipLinks>().on_effect_picked(move |scope, effect, key, index| {
            let (effect, index) = (effect.max(0) as usize, index.max(0) as usize);
            let choice = app.try_borrow_mut().ok().and_then(|mut a| a.effect_link_choice(scope, effect, &key, index));
            if choice == Some(app::LinkChoice::ChooseFile) {
                let dialog =
                    rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).set_title("Choose an image");
                if let Some(path) = dialog.pick_file() {
                    with_app(&app, &w, &o, |a| a.effect_link_file(scope, effect, &key, &path));
                }
            } else {
                with_app(&app, &w, &o, |a| a.effect_link_pick(scope, effect, &key, index));
            }
        });
    }

    // The clip grid's right-click menus (ui/grid_menu.slint).
    {
        let g = ui.global::<GridMenu>();
        macro_rules! menu {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        menu!(on_action, |a, k: slint::SharedString, x: i32, y: i32, what: slint::SharedString| a
            .grid_menu_action(&k, x, y, &what));
        menu!(on_renamed, |a, k: slint::SharedString, i: i32, name: slint::SharedString| a
            .grid_menu_renamed(&k, i, &name));
        menu!(on_set_color, |a, k: slint::SharedString, x: i32, y: i32, c: i32| a.grid_menu_color(&k, x, y, c));
        // Opening a menu changes nothing: it only reads what the entries may do.
        let (app, w) = (app.clone(), w.clone());
        g.on_opened(move |k, x, y| {
            let (Some(ui), Ok(app)) = (w.upgrade(), app.try_borrow()) else { return };
            let state = app.grid_menu_state(&k, x, y);
            let g = ui.global::<GridMenu>();
            g.set_filled(state.filled);
            g.set_can_paste(state.can_paste);
            g.set_is_file(state.is_file);
            g.set_can_up(state.can_up);
            g.set_can_down(state.can_down);
            g.set_can_remove(state.can_remove);
            g.set_color(state.color);
            g.set_syphon(state.syphon);
            g.set_syphon_available(syphon_out::AVAILABLE);
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_clip_key(move |key| {
            let mut handled = false;
            with_app(&app, &w, &o, |a| handled = a.clip_key(&key));
            handled
        });
    }

    // Files dragged in from the Finder.
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        finder_drop::install(&ui, move |files| with_app(&app, &w, &o, |a| a.set_finder_files(files)));
    }

    // The library grid (ui/library.slint).
    {
        let g = ui.global::<Lib>();
        macro_rules! lib {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        lib!(on_tile_clicked, |a, i: i32| a.lib_tile_clicked(i));
        lib!(on_tile_double_clicked, |a, i: i32| a.lib_tile_double_clicked(i));
        lib!(on_chip_clicked, |a, i: i32| a.lib_chip_clicked(i));
        lib!(on_rows_shown, |a, first: i32, last: i32| a.lib_rows_shown(first, last));
        lib!(on_set_intensity, |a, n: i32| a.lib_set_intensity(n));
        lib!(on_toggle_favorite, |a| a.lib_toggle_favorite());
        lib!(on_set_kept, |a, kept: bool| a.lib_set_kept(kept));
        lib!(on_set_unwanted, |a, unwanted: bool| a.lib_set_unwanted(unwanted));
        lib!(on_place, |a| a.lib_place());
        lib!(on_effect_add, |a, to: i32| a.lib_effect_add(to));
        lib!(on_use_preview_thumbnail, |a| a.lib_use_preview_thumbnail());
        lib!(on_done, |a| a.library_done());
        lib!(on_toggle_expanded, |a| a.lib_toggle_expanded());
        lib!(on_side_clicked, |a, i: i32| a.lib_side_clicked(i));
        lib!(on_add_tag, |a, t: slint::SharedString| a.lib_add_tag(&t));
        lib!(on_remove_tag, |a, i: i32| a.lib_remove_tag(i));
        lib!(on_add_to_crate, |a, t: slint::SharedString| a.lib_add_to_crate(&t));
        lib!(on_remove_from_crate, |a, i: i32| a.lib_remove_from_crate(i));
        lib!(on_add_to_playlist, |a| a.lib_add_to_playlist());
        let (app2, w2, o2) = (app.clone(), w.clone(), o.clone());
        g.on_key(move |text| {
            let mut handled = false;
            with_app(&app2, &w2, &o2, |a| handled = a.lib_key(&text));
            handled
        });
        let (app2, w2, o2) = (app.clone(), w.clone(), o.clone());
        g.on_filters_changed(move || {
            let Some(ui) = w2.upgrade() else { return };
            let g = ui.global::<Lib>();
            let (search, kind, intensity, reactive) =
                (g.get_search(), g.get_kind(), g.get_intensity(), g.get_reactive());
            let tab = ui.get_browser_tab();
            with_app(&app2, &w2, &o2, |a| a.lib_filters_changed(&search, kind, intensity, reactive, tab));
        });
    }

    on!(on_layout_changed, |a, i: i32| {
        prefs::set_layout(i);
        a.layout_changed(i);
    });

    // The Discover layout (ui/discover.slint).
    {
        let g = ui.global::<Disc>();
        macro_rules! disc {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        disc!(on_pack_clicked, |a, i: i32| a.disc_pack_clicked(i));
        disc!(on_order_picked, |a, i: i32| a.disc_order_picked(i));
        disc!(on_param_set, |a, i: i32, v: f32| a.disc_param_set(i, v));
        disc!(on_lock_toggled, |a, i: i32| a.disc_lock_toggled(i));
        disc!(on_randomize, |a| a.disc_randomize());
        disc!(on_undo, |a| a.disc_undo());
        disc!(on_reset, |a| a.disc_reset());
        disc!(on_set_intensity, |a, n: i32| a.disc_set_intensity(n));
        disc!(on_add_tag, |a, t: slint::SharedString| a.disc_add_tag(&t));
        disc!(on_remove_tag, |a, i: i32| a.disc_remove_tag(i));
        disc!(on_crate_clicked, |a, i: i32| a.disc_crate_clicked(i));
        disc!(on_add_crate, |a, t: slint::SharedString| a.disc_add_crate(&t));
        disc!(on_decide, |a, i: i32| a.disc_decide(i));
        disc!(on_add_to_playlist, |a| a.disc_add_to_playlist());
        disc!(on_jump, |a, i: i32| a.disc_jump(i));
        let (app2, w2, o2) = (app.clone(), w.clone(), o.clone());
        g.on_key(move |text| {
            let mut handled = false;
            with_app(&app2, &w2, &o2, |a| handled = a.disc_key(&text));
            handled
        });
    }

    // MIDI map mode (MidiLearn in ui/state.slint).
    {
        let g = ui.global::<MidiLearn>();
        macro_rules! learn {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        learn!(on_toggle, |a| a.learn_toggle());
        learn!(on_toggle_keys, |a| a.learn_toggle_keys());
        learn!(on_key_up, |a, key: slint::SharedString| a.key_up(&key));
        {
            let (app, w, o) = (app.clone(), w.clone(), o.clone());
            g.on_key_down(move |key, repeat| {
                let mut used = false;
                with_app(&app, &w, &o, |a| used = a.key_down(&key, repeat));
                used
            });
        }
        learn!(on_pick, |a, id: slint::SharedString| a.learn_pick(&id));
        learn!(on_forget, |a| a.learn_forget());
        learn!(on_behaviour_picked, |a, i: i32| a.learn_behaviour(i));
        learn!(on_range, |a, min: f32, max: f32| a.learn_range(min, max));
        // Evaluated while drawing, so never while the app is borrowed for an update.
        let app2 = app.clone();
        g.on_mappable(move |id, _| app2.try_borrow().is_ok_and(|a| a.learn_target(&id).is_some()));
        let app2 = app.clone();
        g.on_label(move |id, _| app2.try_borrow().map(|a| a.learn_label(&id).into()).unwrap_or_default());
    }

    // The MilkDrop community pack (ui/milkpack.slint): asked once on first launch.
    {
        let g = ui.global::<MilkPack>();
        let folder = openvj_core::milkdrop::user_dir().map(|d| browser::short_path(&d, 60)).unwrap_or_default();
        g.set_folder(folder.into());
        g.set_installed(milk_pack::installed());
        let w2 = w.clone();
        g.on_download(move || {
            let Some(ui) = w2.upgrade() else { return };
            prefs::set_flag(milk_pack::ASKED_FLAG, true);
            ui.global::<MilkPack>().set_busy(true);
            milk_pack::start(|| {});
        });
        g.on_declined(|| prefs::set_flag(milk_pack::ASKED_FLAG, true));
        let app2 = app.clone();
        g.on_open_folder(move || {
            if let Ok(mut a) = app2.try_borrow_mut() {
                a.open_milk_folder();
            }
        });
        if milk_pack::should_ask() {
            g.set_open(true);
        }
    }

    // Import from Shadertoy (ui/shadertoy.slint).
    {
        let g = ui.global::<Shadertoy>();
        g.set_api_key(shadertoy_import::api_key().into());
        let w2 = w.clone();
        g.on_key_edited(move |key| {
            let Some(ui) = w2.upgrade() else { return };
            ui.global::<Shadertoy>().set_api_key(key.clone());
            if let Err(e) = shadertoy_import::set_api_key(&key) {
                eprintln!("openVJ: {e}");
            }
        });
        g.on_open_link(|url| {
            if let Err(e) = shadertoy_import::open_url(&url) {
                eprintln!("openVJ: couldn't open {url}: {e}");
            }
        });
        let w2 = w.clone();
        g.on_import(move || {
            let Some(ui) = w2.upgrade() else { return };
            let g = ui.global::<Shadertoy>();
            if g.get_busy() {
                return;
            }
            g.set_busy(true);
            g.set_message("".into());
            let request = shadertoy_import::Request { link: g.get_link().into(), code: g.get_code().into() };
            let w3 = w2.clone();
            shadertoy_import::start(request, move || {
                let _ = w3.upgrade_in_event_loop(|ui| ui.global::<Shadertoy>().invoke_finished());
            });
        });
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        g.on_finished(move || {
            let (Some(ui), Some(out)) = (w.upgrade(), o.upgrade()) else { return };
            let Ok(mut a) = app.try_borrow_mut() else { return };
            a.shadertoy_finished(&ui);
            a.sync(&ui, &out);
        });
    }

    on!(on_open_milk_folder, |a| a.open_milk_folder());
    on!(on_effect_toggle, |a, s: i32, i: i32| a.effect_toggle(s, i.max(0) as usize));
    on!(on_effect_remove, |a, s: i32, i: i32| a.effect_remove(s, i.max(0) as usize));
    on!(on_effect_move, |a, s: i32, i: i32, d: i32| a.effect_move(s, i.max(0) as usize, d));
    on!(on_audio_toggle, |a| a.audio_toggle());
    on!(on_audio_pick, |a, i: i32| a.audio_pick(i.max(0) as usize));
    on!(on_sound_toggle, |a| a.sound_toggle());
    on!(on_sound_pick, |a, i: i32| a.sound_pick(i.max(0) as usize));
    on!(on_link_toggle, |a| a.link_toggle());
    on!(on_opendj_toggle, |a| a.opendj_toggle());
    on!(on_osc_in_toggle, |a| a.osc_in_toggle());
    on!(on_osc_out_toggle, |a| a.osc_out_toggle());
    on!(on_osc_in_port_edited, |a, t: slint::SharedString| a.osc_in_port_edited(&t));
    on!(on_osc_out_edited, |a, t: slint::SharedString| a.osc_out_edited(&t));
    on!(on_clock_toggle, |a| a.clock_toggle());
    on!(on_syphon_toggle, |a| a.syphon_toggle());
    on!(on_particle_quality_picked, |a, i: i32| a.particle_quality_picked(i.max(0) as usize));
    on!(on_midi_toggle, |a| a.midi_toggle());
    on!(on_midi_clear, |a| a.midi_clear());
    on!(on_midi_twister, |a| a.midi_twister());
    on!(on_clip_renamed, |a, t: slint::SharedString| a.clip_renamed(&t));
    on!(on_clip_remove, |a| a.clip_remove());
    on!(on_clip_restart, |a| a.clip_restart());
    on!(on_layer_renamed, |a, t: slint::SharedString| a.layer_renamed(&t));
    on!(on_clip_play_mode_picked, |a, i: i32| a.clip_play_mode(i.max(0) as usize));
    {
        let g = ui.global::<Transitions>();
        let (a, w2, o2) = (app.clone(), w.clone(), o.clone());
        g.on_picked(move |key| with_app(&a, &w2, &o2, |a| a.clip_transition(&key)));
        let (a, w2, o2) = (app.clone(), w.clone(), o.clone());
        g.on_search(move |text| with_app(&a, &w2, &o2, |a| a.transition_search(&text)));
    }
    on!(on_clip_transition_length_picked, |a, i: i32| a.clip_transition_length(i.max(0) as usize));
    on!(on_clip_autopilot_picked, |a, i: i32| a.clip_autopilot(i.max(0) as usize));
    on!(on_clip_router_input_picked, |a, i: i32| a.clip_router_input(i.max(0) as usize));
    on!(on_clip_trigger_picked, |a, i: i32| a.clip_trigger(i.max(0) as usize));
    on!(on_clip_resolution_picked, |a, i: i32| a.clip_resolution(i.max(0) as usize));
    on!(on_clip_synced_picked, |a, b: bool| a.clip_synced(b));
    on!(on_layer_side_picked, |a, i: i32| a.layer_side(i.max(0) as usize));
    on!(on_layer_group_picked, |a, i: i32| a.layer_group(i.max(0) as usize));
    on!(on_group_renamed, |a, t: slint::SharedString| a.group_renamed(&t));
    on!(on_group_blend, |a, i: i32| a.group_blend(i));
    on!(on_group_bypass_toggled, |a| a.group_bypass());
    on!(on_group_solo_toggled, |a| a.group_solo());
    on!(on_group_ungroup, |a| a.group_ungroup());
    on!(on_crossfade_curve_picked, |a, i: i32| a.crossfade_curve(i.max(0) as usize));

    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_key(move |text| {
            let mut handled = false;
            with_app(&app, &w, &o, |a| handled = a.key(&text));
            handled
        });
    }

    // File dialogs run their own modal loop, so never hold the app borrow across them.
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_import_mapping(move || {
            let dialog = rfd::FileDialog::new()
                .add_filter("Resolume Advanced Output preset", &["xml"])
                .set_title("Import a Resolume Advanced Output preset");
            if let Some(path) = dialog.pick_file() {
                with_app(&app, &w, &o, |a| a.import_mapping(&path));
            }
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_open_comp(move || {
            if let Some(path) = open_dialog().pick_file() {
                with_app(&app, &w, &o, |a| a.open(&path));
            }
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_save_comp(move || {
            let current = app.try_borrow().ok().and_then(|a| a.file());
            let path = current.or_else(|| comp_dialog().set_file_name("composition.json").save_file());
            if let Some(path) = path {
                with_app(&app, &w, &o, |a| a.save(&path));
            }
        });
    }
    // Synthesis layout.
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_synth_focus(move |l| with_app(&app, &w, &o, |a| a.synth_focus(l as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_synth_group(move |scope, owner, op| with_app(&app, &w, &o, |a| a.synth_group(scope, owner, op)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_synth_row(move |row, op| with_app(&app, &w, &o, |a| a.synth_row(row, op)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_synth_touch(move |scope, owner| with_app(&app, &w, &o, |a| a.synth_touch(scope, owner)));
    }
    // Synthesis media overlay and browser.
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_overlay_pick(move |i| with_app(&app, &w, &o, |a| a.overlay_pick(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_overlay_clear(move || with_app(&app, &w, &o, |a| a.overlay_clear()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_overlay_transport(move |op| with_app(&app, &w, &o, |a| a.overlay_transport(op)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_overlay_scrub(move |at| with_app(&app, &w, &o, |a| a.overlay_scrub(at)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_overlay_play_mode_picked(move |i| with_app(&app, &w, &o, |a| a.overlay_play_mode(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_overlay_blend_picked(move |i| with_app(&app, &w, &o, |a| a.overlay_blend(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_media_chip_picked(move |i| with_app(&app, &w, &o, |a| a.media_chip(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_media_lock(move || with_app(&app, &w, &o, |a| a.media_lock()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_media_refresh(move || with_app(&app, &w, &o, |a| a.media_refresh()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_media_remove_folder(move |i| with_app(&app, &w, &o, |a| a.media_remove_folder(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_media_add_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Add a media folder").pick_folder() {
                with_app(&app, &w, &o, |a| a.media_add_folder(dir));
            }
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_macro_toggle(move |m, scope, owner, index| {
            with_app(&app, &w, &o, |a| a.macro_toggle(m as usize, scope, owner, index as usize))
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_macro_clear(move |m| with_app(&app, &w, &o, |a| a.macro_clear(m as usize)));
    }
    // Player layout.
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_automix_toggle(move || with_app(&app, &w, &o, |a| a.automix_toggle()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_automix_next(move || with_app(&app, &w, &o, |a| a.automix_next()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_add_selected(move || with_app(&app, &w, &o, |a| a.playlist_add_selected()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_clip_to_playlist(move || with_app(&app, &w, &o, |a| a.playlist_add_selected()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_remove(move |i| with_app(&app, &w, &o, |a| a.playlist_remove(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_move(move |from, to| with_app(&app, &w, &o, |a| a.playlist_move(from as usize, to)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_play_for(move |i, k| with_app(&app, &w, &o, |a| a.playlist_play_for(i as usize, k as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_length_picked(move |i| with_app(&app, &w, &o, |a| a.playlist_length(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_style_picked(move |i| with_app(&app, &w, &o, |a| a.playlist_style(i as usize)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_shuffle_toggled(move || with_app(&app, &w, &o, |a| a.playlist_shuffle()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_repeat_toggled(move || with_app(&app, &w, &o, |a| a.playlist_repeat()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_new(move || with_app(&app, &w, &o, |a| a.playlist_new()));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_open(move || {
            if let Some(path) = playlist_dialog().set_title("Open playlist").pick_file() {
                with_app(&app, &w, &o, |a| a.playlist_open(&path));
            }
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_playlist_save(move || {
            let name = app.try_borrow().map(|a| a.playlist_name()).unwrap_or_default();
            let path = playlist_dialog()
                .set_title("Save playlist as")
                .set_file_name(format!("{name}.{}", openvj_core::PLAYLIST_EXTENSION))
                .save_file();
            if let Some(path) = path {
                with_app(&app, &w, &o, |a| a.playlist_save(&path));
            }
        });
    }
    {
        // The Clip tab's timeline: In/Out, scrubbing and cue points.
        let g = ui.global::<Timeline>();
        macro_rules! tl {
            ($setter:ident, |$a:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                g.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$a| $body));
            }};
        }
        tl!(on_range, |a, from: f32, to: f32| a.timeline_range(from, to));
        tl!(on_scrub, |a, at: f32| a.timeline_scrub(at));
        tl!(on_cue_set, |a, i: i32| a.cue_set(i.max(0) as usize));
        tl!(on_cue_jump, |a, i: i32| a.cue_jump(i.max(0) as usize));
        tl!(on_cue_clear, |a, i: i32| a.cue_clear(i.max(0) as usize));
    }
    {
        let g = ui.global::<Pl>();
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        let (app2, w2, o2) = (app.clone(), w.clone(), o.clone());
        let (app3, w3, o3) = (app.clone(), w.clone(), o.clone());
        let (app4, w4, o4) = (app.clone(), w.clone(), o.clone());
        g.on_pick(move |i| with_app(&app, &w, &o, |a| a.playlist_pick(i.max(0) as usize)));
        g.on_prev(move || with_app(&app2, &w2, &o2, |a| a.automix_prev()));
        g.on_jump(move |i| with_app(&app3, &w3, &o3, |a| a.automix_jump(i.max(0) as usize)));
        g.on_hovered(move |i| with_app(&app4, &w4, &o4, |a| a.playlist_hover(i)));
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_relink_media(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Folder with the missing media").pick_folder() {
                with_app(&app, &w, &o, |a| a.relink_media(&dir));
            }
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_midi_import(move || {
            let mut dialog = rfd::FileDialog::new()
                .add_filter("Resolume MIDI preset", &["xml"])
                .set_title("Import Resolume MIDI preset");
            if let Some(dir) = openvj_resolume::midi_preset_dirs().into_iter().find(|d| d.is_dir()) {
                dialog = dialog.set_directory(dir);
            }
            if let Some(path) = dialog.pick_file() {
                with_app(&app, &w, &o, |a| a.midi_import(&path));
            }
        });
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_browser_choose_folder(move || {
            if let Some(dir) = rfd::FileDialog::new().set_title("Media folder").pick_folder() {
                with_app(&app, &w, &o, |a| a.set_browser_dir(dir));
            }
        });
    }

    // Output window.
    let show_output = {
        let (app, w, o, desk) = (app.clone(), w.clone(), o.clone(), desk.clone());
        move |show: bool, fullscreen: Option<bool>| {
            // `sync_screen_outputs` shows and hides the windows; fullscreen is asked for here.
            desk.show(0, show);
            if show && let Some(fs) = fullscreen {
                desk.place(0, if fs { output_window::Place::Fullscreen } else { output_window::Place::Window });
            }
            with_app(&app, &w, &o, |a| a.output_shown(show));
        }
    };
    // Debug aid: OPENVJ_OUTPUT=1 opens the output window at start-up.
    if std::env::var_os("OPENVJ_OUTPUT").is_some() {
        show_output(true, None);
    }
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        ui.on_perf_clicked(move || with_app(&app, &w, &o, |a| a.toggle_perf()));
    }
    {
        let (app, show) = (app.clone(), show_output.clone());
        ui.on_toggle_output(move || {
            let open = app.try_borrow().map(|a| a.output_open).unwrap_or(false);
            show(!open, None);
        });
    }
    {
        let show = show_output.clone();
        ui.on_fullscreen_output(move || show(true, Some(true)));
    }
    {
        let show = show_output.clone();
        ui.global::<Pl>().on_fullscreen(move || show(true, Some(true)));
    }
    // Output mapping window.
    let mw = MappingWindow::new()?;
    {
        app.borrow_mut().attach_mapping(&mw);
        let show_mapping = {
            let (app, w, o, m, gate) = (app.clone(), w.clone(), o.clone(), mw.as_weak(), gate.clone());
            move |show: bool| {
                let Some(m) = m.upgrade() else { return };
                let _ = if show {
                    // Slint configures the window's surface as it opens.
                    gate.hold();
                    m.show()
                } else {
                    m.hide()
                };
                with_app(&app, &w, &o, |a| a.mapping_shown(show));
            }
        };
        {
            let show = show_mapping.clone();
            ui.on_open_mapping(move || show(true));
        }
        {
            let show = show_mapping.clone();
            mw.on_done(move || show(false));
        }
        {
            let show = show_mapping.clone();
            mw.window().on_close_requested(move || {
                show(false);
                slint::CloseRequestResponse::KeepWindowShown
            });
        }
        macro_rules! map_on {
            ($setter:ident, |$app:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
                let (app, w, o) = (app.clone(), w.clone(), o.clone());
                mw.$setter(move |$($arg: $ty),*| with_app(&app, &w, &o, |$app| $body));
            }};
        }
        map_on!(on_stage_picked, |a, s: i32| a.map_stage(s));
        map_on!(on_layer_picked, |a, i: i32| a.map_layer_picked(i));
        map_on!(on_canvas_pressed, |a, x: f32, y: f32, free: bool| a.map_pressed(x, y, free));
        map_on!(on_toggle_snap, |a| a.map_toggle_snap());
        map_on!(on_guide_opacity_changed, |a, v: f32| a.map_guide_opacity(v));
        map_on!(on_detect_open, |a| a.map_detect_open());
        map_on!(on_detect_close, |a| a.map_detect_close());
        map_on!(on_detect_method_picked, |a, i: i32| a.map_detect_method(i));
        map_on!(on_detect_setting_changed, |a, i: i32, v: f32| a.map_detect_setting(i, v));
        map_on!(on_detect_create, |a| a.map_detect_create());
        map_on!(on_canvas_dragged, |a, x: f32, y: f32| a.map_dragged(x, y));
        map_on!(on_canvas_released, |a| a.map_released());
        map_on!(on_nudge, |a, x: f32, y: f32| a.map_nudge(x, y));
        map_on!(on_next_corner, |a| a.map_next_corner());
        map_on!(on_corner_edited, |a, c: i32, axis: i32, t: slint::SharedString| a.map_corner_edited(c, axis, &t));
        map_on!(on_reset_selected, |a| a.map_reset());
        map_on!(on_grid_size, |a, c: i32, r: i32| a.map_grid_size(c, r));
        map_on!(on_point_mode, |a, b: bool| a.map_point_mode(b));
        map_on!(on_add_slice, |a| a.map_add_slice());
        map_on!(on_remove_selected, |a| a.map_remove());
        map_on!(on_add_mask, |a| a.map_add_mask());
        map_on!(on_renamed, |a, t: slint::SharedString| a.map_rename(&t));
        map_on!(on_move_layer, |a, d: i32| a.map_move(d));
        map_on!(on_add_point, |a| a.map_add_point());
        map_on!(on_toggle_invert, |a| a.map_toggle_invert());
        map_on!(on_layer_toggled, |a, i: i32| a.map_layer_toggled(i));
        map_on!(on_toggle_test_card, |a| a.toggle_test_card());
        map_on!(on_toggle_outlines, |a| a.map_toggle_outlines());
        map_on!(on_toggle_soft_edge, |a| a.map_toggle_soft_edge());
        map_on!(on_soft_edge_changed, |a, c: i32, v: f32| a.map_soft_edge(c, v));
        map_on!(on_screen_picked, |a, i: i32| a.map_screen_picked(i));
        map_on!(on_screen_toggled, |a, i: i32| a.map_screen_toggled(i));
        map_on!(on_add_screen, |a| a.map_add_screen());
        map_on!(on_remove_screen, |a| a.map_remove_screen());
        map_on!(on_screen_renamed, |a, t: slint::SharedString| a.map_rename_screen(&t));
        map_on!(on_display_picked, |a, i: i32| a.map_display_picked(i));
        map_on!(on_color_changed, |a, slice: bool, c: i32, v: f32| a.map_color(slice, c, v));
        {
            let (app, w, o) = (app.clone(), w.clone(), o.clone());
            mw.on_guide_picked(move |i| {
                if i == 1 {
                    let dialog = rfd::FileDialog::new()
                        .add_filter("Image", &["png", "jpg", "jpeg"])
                        .set_title("Guide image: a photo of the stage from the projector");
                    match dialog.pick_file() {
                        Some(path) => with_app(&app, &w, &o, |a| a.map_guide_image(&path)),
                        None => with_app(&app, &w, &o, |a| a.map_guide_picked(-1)),
                    }
                } else {
                    with_app(&app, &w, &o, |a| a.map_guide_picked(i));
                }
            });
        }
        {
            let (app, w, o) = (app.clone(), w.clone(), o.clone());
            mw.on_import_preset(move || {
                let dialog = rfd::FileDialog::new()
                    .add_filter("Resolume Advanced Output preset", &["xml"])
                    .set_title("Import a Resolume Advanced Output preset");
                if let Some(path) = dialog.pick_file() {
                    with_app(&app, &w, &o, |a| a.import_mapping(&path));
                }
            });
        }
    }

    ui.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });

    // Render loop.
    let timer = Timer::default();
    {
        let (app, w, o) = (app.clone(), w.clone(), o.clone());
        let snapshot = std::env::var_os("OPENVJ_SNAPSHOT").map(PathBuf::from);
        let mut frame_count = 0u32;
        let mut screen_outputs = app::ScreenOutputs::default();
        timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let (Some(ui), Some(out)) = (w.upgrade(), o.upgrade()) else { return };
            if let Ok(mut a) = app.try_borrow_mut() {
                a.frame(&ui, &out);
                a.sync_screen_outputs(&ui, &mut screen_outputs);
            }
            frame_count += 1;
            // Debug aid, with OPENVJ_SNAPSHOT: the first-run MilkDrop offer stays out of the picture,
            // OPENVJ_SNAPSHOT_TAB=0..3 shows that properties tab (0 Composition, 1 Layer, 2 Clip)
            // and OPENVJ_SNAPSHOT_CLIP=layer,column launches and selects that clip (from 0).
            if snapshot.is_some() && frame_count == 2 {
                ui.global::<MilkPack>().set_open(false);
                let cell = std::env::var("OPENVJ_SNAPSHOT_CLIP").ok();
                let cell = cell.as_deref().and_then(|c| c.split_once(',')).map(|(l, c)| (l.parse(), c.parse()));
                if let (Some((Ok(l), Ok(c))), Ok(mut a)) = (cell, app.try_borrow_mut()) {
                    a.cell_clicked(l, c);
                }
                if let Some(tab) = std::env::var("OPENVJ_SNAPSHOT_TAB").ok().and_then(|t| t.parse().ok()) {
                    ui.set_props_tab(tab);
                }
            }
            // Debug aid: OPENVJ_SNAPSHOT=out.png saves a screenshot of the window after ~2 s and quits.
            if let Some(path) = snapshot.as_ref().filter(|_| frame_count == 120) {
                match ui.window().take_snapshot() {
                    Ok(buf) => {
                        let (w, h) = (buf.width(), buf.height());
                        if let Err(e) = openvj_media::save_png(path, w, h, buf.as_bytes().to_vec()) {
                            eprintln!("openVJ: snapshot failed: {e:#}");
                        }
                    }
                    Err(e) => eprintln!("openVJ: snapshot failed: {e}"),
                }
                let _ = slint::quit_event_loop();
            }
        });
    }

    ui.show()?;
    ui.invoke_focus_keys();
    slint::run_event_loop()?;
    app.borrow_mut().library.save_now();
    Ok(())
}
