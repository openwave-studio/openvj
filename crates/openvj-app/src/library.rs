//! The app's side of the library: `library.json` in the settings folder, kept in step with
//! the effect and MilkDrop folders, and a disk cache of thumbnails rendered by the engine.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use openvj_core::library::{
    Item, Kind, LIBRARY_FILE, Library, LibraryFile, Status, load_preset, presets_dir, scan_items, scan_presets,
};
use openvj_core::milkdrop::milk_library;
use openvj_core::{ClipSource, Effect, GeneratorKind, library as effect_library};
use openvj_render::{Engine, Thumbnail, ThumbnailSource, effect_test_source};

/// How long after a change the library file is written.
/// How long a folder library must stay unchanged before the interface rebuilds for it. The
/// folder watchers rescan once a second, so this joins a run of changes (a pack being
/// unpacked, a batch of files being copied) into one rebuild.
const QUIET: Duration = Duration::from_millis(1250);

/// Tells the interface when to rebuild for a folder library. The first version shows at
/// once. After that a new version shows once it has stayed the same for [`QUIET`], because
/// rebuilding the browser for hundreds of items takes long enough to drop frames, and a pack
/// being unpacked changes the folder every second.
#[derive(Debug)]
pub struct Settled<T> {
    shown: Option<T>,
    seen: Option<(T, Instant)>,
}

impl<T> Default for Settled<T> {
    fn default() -> Self {
        Self { shown: None, seen: None }
    }
}

impl<T: PartialEq + Copy> Settled<T> {
    /// Returns whether to rebuild for `current` now: `Some(true)` for the first version,
    /// `Some(false)` for a later one that has settled.
    pub fn poll(&mut self, current: T, now: Instant) -> Option<bool> {
        if self.shown == Some(current) {
            self.seen = None;
            return None;
        }
        if self.shown.is_none() {
            self.shown = Some(current);
            return Some(true);
        }
        match self.seen {
            Some((seen, since)) if seen == current => {
                if now.duration_since(since) < QUIET {
                    return None;
                }
                self.shown = Some(current);
                self.seen = None;
                Some(false)
            }
            _ => {
                self.seen = Some((current, now));
                None
            }
        }
    }
}

const SAVE_DELAY: Duration = Duration::from_secs(2);

/// Bump when thumbnails should be rendered again (a new look for effects, a new size).
const THUMB_VERSION: u32 = 1;

/// Thumbnails the engine is given at once; the rest wait here so the order can change.
const IN_FLIGHT: usize = 2;

/// Smoothed frame time above which thumbnails pause, so a show never stutters for them.
pub const THUMB_FRAME_BUDGET: Duration = Duration::from_millis(22);

/// openVJ's cache folder: `~/Library/Caches/openVJ` on macOS, `%LOCALAPPDATA%\openVJ\Cache`
/// on Windows, `$XDG_CACHE_HOME/openvj` elsewhere.
pub fn cache_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        Some(home?.join("Library/Caches/openVJ"))
    } else if cfg!(windows) {
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("openVJ").join("Cache"))
    } else {
        Some(
            std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| home.map(|h| h.join(".cache")))?
                .join("openvj"),
        )
    }
}

/// The library as the app uses it.
pub struct AppLibrary {
    pub lib: Library,
    /// `None` when there is no settings folder, or the file couldn't be read (it is then
    /// left alone rather than overwritten).
    path: Option<PathBuf>,
    changed_at: Option<Instant>,
    /// The effect and MilkDrop library generations the items were built from.
    folders: Settled<(u64, u64)>,
    /// The presets folder needs listing again (a preset was saved).
    presets_dirty: bool,
    pub thumbs: ThumbCache,
    pub view: LibraryView,
}

impl AppLibrary {
    pub fn load() -> Self {
        let path = crate::prefs::settings_dir().map(|d| d.join(LIBRARY_FILE));
        let (file, path) = match path.as_deref().map(LibraryFile::load) {
            Some(Ok(file)) => (file, path),
            Some(Err(e)) => {
                eprintln!("openVJ: library not loaded, and won't be saved this session: {e}");
                (LibraryFile::default(), None)
            }
            None => (LibraryFile::default(), None),
        };
        Self {
            lib: Library::new(Vec::new(), file),
            path,
            changed_at: None,
            folders: Settled::default(),
            presets_dirty: true,
            thumbs: ThumbCache::new(cache_dir().map(|d| d.join("Thumbnails"))),
            view: LibraryView::default(),
        }
    }

    /// Notes a change; the file is written a little later by [`AppLibrary::save_if_due`].
    pub fn changed(&mut self) {
        self.changed_at.get_or_insert_with(Instant::now);
    }

    /// Lists the presets folder again on the next [`AppLibrary::refresh`].
    pub fn presets_changed(&mut self) {
        self.presets_dirty = true;
    }

    /// Rebuilds the items when an effect, MilkDrop or presets folder changed. Returns
    /// whether it did.
    pub fn refresh(&mut self) -> bool {
        let fx = effect_library();
        let milk = milk_library();
        let folders = self.folders.poll((fx.generation, milk.generation), Instant::now()).is_some();
        if !folders && !self.presets_dirty {
            return false;
        }
        self.presets_dirty = false;
        let bundled = openvj_core::effect_folders::bundled_dir();
        let mut items = scan_items(&fx, &milk, bundled.as_deref());
        if let Some(dir) = presets_dir() {
            items.extend(scan_presets(&dir, &fx));
        }
        self.lib.set_items(items);
        if self.lib.apply_starter_set() {
            self.changed();
        }
        self.thumbs.want(self.lib.items(), |id| self.lib.status(id));
        true
    }

    pub fn save_if_due(&mut self) {
        if self.changed_at.is_some_and(|t| t.elapsed() >= SAVE_DELAY) {
            self.save_now();
        }
    }

    pub fn save_now(&mut self) {
        if self.changed_at.take().is_none() {
            return;
        }
        if let Some(path) = &self.path
            && let Err(e) = self.lib.file.save(path)
        {
            eprintln!("openVJ: could not save the library to {}: {e}", path.display());
        }
    }
}

/// A clip that plays a source with default settings.
fn source_clip(source: ClipSource) -> openvj_core::Clip {
    let mut comp = openvj_core::Composition::new(16, 9, 1, 1);
    comp.set_clip(0, 0, source);
    comp.clip(0, 0).cloned().expect("slot 0,0 exists")
}

/// The test pattern effects are shown on.
pub fn test_pattern_clip() -> Option<openvj_core::Clip> {
    Some(source_clip(effect_test_source()))
}

/// A library item as a clip: a source with default settings, a saved preset with its own,
/// or (for an effect) the test pattern with the effect on it.
pub fn item_clip(item: &Item) -> Option<openvj_core::Clip> {
    let (prefix, rest) = item.id.split_once(':')?;
    match (prefix, item.kind) {
        ("gen", _) => Some(source_clip(ClipSource::Generator {
            kind: GeneratorKind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(rest))?,
        })),
        ("isf", Kind::Generator) => Some(source_clip(ClipSource::isf(rest))),
        ("isf", Kind::Effect) => {
            let mut clip = source_clip(effect_test_source());
            clip.effects.push(Effect::new(rest));
            Some(clip)
        }
        ("milk", _) => Some(source_clip(ClipSource::Milkdrop { preset: rest.to_owned() })),
        ("preset", _) => load_preset(item.path.as_deref()?).ok().map(|p| p.clip),
        _ => None,
    }
}

/// What the engine renders for an item's thumbnail.
pub fn thumbnail_source(item: &Item) -> Option<ThumbnailSource> {
    item_clip(item).map(|c| ThumbnailSource::Clip(Box::new(c)))
}

/// 64-bit FNV-1a: stable across Rust versions and machines, unlike `DefaultHasher`.
fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, b| (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// The cache key of an item's thumbnail: its id and kind, the thumbnail version and the
/// file's content (or openVJ's version for built-ins), so an edited file gets a new one.
pub fn thumb_key(id: &str, kind: Kind, path: Option<&Path>) -> String {
    let mut h = fnv1a(FNV_OFFSET, &THUMB_VERSION.to_le_bytes());
    h = fnv1a(h, id.as_bytes());
    h = fnv1a(h, kind.name().as_bytes());
    h = match path.map(std::fs::read) {
        Some(Ok(bytes)) => fnv1a(h, &bytes),
        _ => fnv1a(h, env!("CARGO_PKG_VERSION").as_bytes()),
    };
    format!("{h:016x}")
}

/// The thumbnail id of a clip that isn't a library item: a hash of the clip itself (source,
/// parameter values, effects), so the same look shares one thumbnail wherever it is.
pub fn clip_thumb_id(clip: &openvj_core::Clip) -> String {
    let mut c = clip.clone();
    c.id = openvj_core::ClipId(0);
    let json = serde_json::to_vec(&c).unwrap_or_default();
    let h = fnv1a(fnv1a(FNV_OFFSET, &THUMB_VERSION.to_le_bytes()), &json);
    format!("clip:{h:016x}")
}

/// The VJ's own pick ("Use Preview frame as thumbnail") is stored by item id.
fn custom_key(id: &str) -> String {
    format!("custom-{:016x}", fnv1a(FNV_OFFSET, id.as_bytes()))
}

/// Thumbnails on disk, and the queue of ones still to render.
pub struct ThumbCache {
    dir: Option<PathBuf>,
    /// Cache key by item id, once hashed.
    keys: HashMap<String, String>,
    /// Keys with a file in the cache folder.
    on_disk: HashSet<String>,
    /// Item ids still to render, most wanted first, and their keys while in the engine.
    todo: VecDeque<String>,
    in_flight: HashMap<String, String>,
    sources: HashMap<String, Item>,
    /// Not reviewed items: thousands can wait in Discover, so theirs render only once
    /// something shows them (see [`ThumbCache::request`]).
    deferred: HashSet<String>,
    /// Clips that aren't library items (the Player's presets), by their [`clip_thumb_id`].
    clips: HashMap<String, openvj_core::Clip>,
    keys_rx: Option<mpsc::Receiver<Vec<(String, String)>>>,
    saved_tx: mpsc::Sender<(String, Option<String>)>,
    saved_rx: mpsc::Receiver<(String, Option<String>)>,
    /// Item ids whose thumbnail file appeared since [`ThumbCache::take_updated`].
    updated: Vec<String>,
}

impl ThumbCache {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let on_disk = dir
            .as_deref()
            .and_then(|d| std::fs::read_dir(d).ok())
            .map(|rd| {
                rd.flatten().filter_map(|e| e.file_name().to_str()?.strip_suffix(".jpg").map(str::to_owned)).collect()
            })
            .unwrap_or_default();
        let (saved_tx, saved_rx) = mpsc::channel();
        Self {
            dir,
            keys: HashMap::new(),
            on_disk,
            todo: VecDeque::new(),
            in_flight: HashMap::new(),
            sources: HashMap::new(),
            deferred: HashSet::new(),
            clips: HashMap::new(),
            keys_rx: None,
            saved_tx,
            saved_rx,
            updated: Vec::new(),
        }
    }

    /// The thumbnail file for an item, if there is one: the VJ's own pick first.
    pub fn path(&self, id: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        let custom = custom_key(id);
        if self.on_disk.contains(&custom) {
            return Some(dir.join(format!("{custom}.jpg")));
        }
        let key = self.keys.get(id)?;
        self.on_disk.contains(key).then(|| dir.join(format!("{key}.jpg")))
    }

    /// Item ids whose thumbnail appeared since the last call.
    pub fn take_updated(&mut self) -> Vec<String> {
        std::mem::take(&mut self.updated)
    }

    /// Thumbnails waiting to render.
    pub fn pending(&self) -> usize {
        self.todo.len() + self.in_flight.len()
    }

    /// Queues the thumbnail of a not reviewed item that is about to be shown, ahead of
    /// the rest. Does nothing for an item already queued, rendered or unknown.
    pub fn request(&mut self, id: &str) {
        if !self.deferred.remove(id) {
            return;
        }
        // Before the keys arrive, leaving `deferred` is enough: `pump` queues it then.
        if self.keys.get(id).is_some_and(|key| !self.on_disk.contains(key)) {
            self.todo.push_front(id.to_owned());
        }
    }

    /// Queues thumbnails for clips that aren't library items (the Player's presets), ahead
    /// of the library's. Returns each clip's id for [`ThumbCache::path`].
    pub fn want_clips<'a>(&mut self, clips: impl IntoIterator<Item = &'a openvj_core::Clip>) -> Vec<String> {
        let mut ids = Vec::new();
        for clip in clips {
            let id = clip_thumb_id(clip);
            ids.push(id.clone());
            if self.dir.is_none() || self.keys.contains_key(&id) {
                continue;
            }
            let key = id.trim_start_matches("clip:").to_owned();
            if !self.on_disk.contains(&key) {
                self.todo.push_front(id.clone());
                self.clips.insert(id.clone(), clip.clone());
            }
            self.keys.insert(id, key);
        }
        ids
    }

    /// Hashes every item's file on a worker thread; kept and unwanted items without a
    /// cached thumbnail then queue up, My library first. Not reviewed ones wait for
    /// [`ThumbCache::request`].
    fn want(&mut self, items: &[Item], status: impl Fn(&str) -> Status) {
        if self.dir.is_none() {
            return;
        }
        let mut list: Vec<Item> = items.iter().filter(|i| thumbnail_source(i).is_some()).cloned().collect();
        list.sort_by_key(|i| match status(&i.id) {
            Status::Kept => 0,
            Status::NotReviewed => 1,
            Status::Unwanted => 2,
        });
        self.deferred = list.iter().filter(|i| status(&i.id) == Status::NotReviewed).map(|i| i.id.clone()).collect();
        self.sources = list.iter().map(|i| (i.id.clone(), i.clone())).collect();
        let jobs: Vec<(String, Kind, Option<PathBuf>)> = list.into_iter().map(|i| (i.id, i.kind, i.path)).collect();
        let (tx, rx) = mpsc::channel();
        self.keys_rx = Some(rx);
        std::thread::Builder::new()
            .name("thumbnail keys".into())
            .spawn(move || {
                let keys = jobs.into_iter().map(|(id, kind, path)| {
                    let key = thumb_key(&id, kind, path.as_deref());
                    (id, key)
                });
                let _ = tx.send(keys.collect());
            })
            .expect("spawn thumbnail key thread");
    }

    /// Keeps the engine fed with thumbnails to render and saves the finished ones. Call
    /// once per frame; `over_budget` pauses the work.
    pub fn pump(&mut self, engine: &mut Engine, over_budget: bool) {
        if let Some(keys) = self.keys_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.keys_rx = None;
            // Keep the Player's clips queued; the library's items are listed again below.
            let clips = &self.clips;
            self.todo.retain(|id| clips.contains_key(id));
            for (id, key) in keys {
                if self.on_disk.contains(&key) {
                    self.updated.push(id.clone());
                } else if !self.deferred.contains(&id) {
                    self.todo.push_back(id.clone());
                }
                self.keys.insert(id, key);
            }
        }
        engine.pause_thumbnails(over_budget);
        while !over_budget && self.in_flight.len() < IN_FLIGHT {
            let Some(id) = self.todo.pop_front() else { break };
            let Some(key) = self.keys.get(&id) else { continue };
            if self.on_disk.contains(key) || self.in_flight.values().any(|k| k == key) {
                continue;
            }
            let source = match (self.sources.get(&id), self.clips.get(&id)) {
                (Some(item), _) => thumbnail_source(item),
                (None, Some(clip)) => Some(ThumbnailSource::Clip(Box::new(clip.clone()))),
                _ => None,
            };
            let Some(source) = source else { continue };
            engine.request_thumbnail(key.clone(), source);
            self.in_flight.insert(id, key.clone());
        }
        for thumb in engine.take_thumbnails() {
            self.save(thumb);
        }
        while let Ok((key, id)) = self.saved_rx.try_recv() {
            self.on_disk.insert(key);
            self.updated.extend(id);
        }
    }

    /// Stores the Preview's next frame as an item's thumbnail.
    pub fn use_preview(&mut self, engine: &mut Engine, id: &str) {
        if self.dir.is_none() {
            return;
        }
        let key = custom_key(id);
        engine.request_thumbnail(key.clone(), ThumbnailSource::Preview);
        self.in_flight.insert(id.to_owned(), key);
    }

    /// Encodes a finished thumbnail as JPEG on a worker thread.
    fn save(&mut self, thumb: Thumbnail) {
        let id = self.in_flight.iter().find(|(_, k)| **k == thumb.key).map(|(id, _)| id.clone());
        if let Some(id) = &id {
            self.in_flight.remove(id);
            self.clips.remove(id);
        }
        let (Some(dir), Some(rgba)) = (self.dir.clone(), thumb.rgba) else { return };
        let tx = self.saved_tx.clone();
        let key = thumb.key;
        let (w, h) = (thumb.width, thumb.height);
        std::thread::spawn(move || {
            let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            let Some(img) = image::RgbImage::from_raw(w, h, rgb) else { return };
            let path = dir.join(format!("{key}.jpg"));
            let tmp = dir.join(format!("{key}.jpg.tmp"));
            let written = std::fs::create_dir_all(&dir)
                .map_err(|e| e.to_string())
                .and_then(|_| {
                    let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(|e| e.to_string())?);
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
                        .encode_image(&img)
                        .map_err(|e| e.to_string())
                })
                .and_then(|_| std::fs::rename(&tmp, &path).map_err(|e| e.to_string()));
            match written {
                Ok(()) => {
                    let _ = tx.send((key, id));
                }
                Err(e) => eprintln!("openVJ: could not save thumbnail {}: {e}", path.display()),
            }
        });
    }
}

// ---------------------------------------------------------------- the browser's view

/// Kind filter choices in the Sources tab, in chip order (`kind` index 0 = all).
pub const SOURCE_KINDS: [(&str, Option<Kind>); 4] = [
    ("All kinds", None),
    ("Generators", Some(Kind::Generator)),
    ("MilkDrop", Some(Kind::MilkDrop)),
    ("Presets", Some(Kind::Preset)),
];

/// Intensity filter choices (`intensity` index 0 = any).
const INTENSITY_RANGES: [Option<(u8, u8)>; 4] = [None, Some((0, 1)), Some((2, 3)), Some((4, 5))];

/// Decoded thumbnails kept in memory, at most.
const IMAGE_CACHE: usize = 600;

/// What the Sources or Effects grid shows, and the thumbnails it has decoded.
pub struct LibraryView {
    /// The view chip (My library, Favorites, …) and the filters.
    pub filter: openvj_core::library::Filter,
    /// Index into [`SOURCE_KINDS`].
    pub kind: usize,
    /// Index into the intensity choices.
    pub intensity: usize,
    /// Showing effects (the Effects tab) rather than sources.
    pub effects: bool,
    /// Item ids in grid order.
    pub shown: Vec<String>,
    /// Ids of tiles whose row has been on screen since the list last changed.
    pub seen: HashSet<String>,
    /// The views behind the chips shown, in order.
    pub chips: Vec<openvj_core::library::View>,
    pub selected: Option<String>,
    /// The library fills the clip grid's place, with a sidebar and an info panel.
    pub expanded: bool,
    /// What each sidebar row does, in order.
    pub side: Vec<SideAction>,
    /// Decoded thumbnails by file, most recently used last.
    images: HashMap<PathBuf, slint::Image>,
    order: VecDeque<PathBuf>,
    decoding: HashSet<PathBuf>,
    decode_tx: mpsc::Sender<PathBuf>,
    decoded_rx: mpsc::Receiver<(PathBuf, Option<slint::SharedPixelBuffer<slint::Rgb8Pixel>>)>,
}

impl Default for LibraryView {
    fn default() -> Self {
        let (decode_tx, jobs) = mpsc::channel::<PathBuf>();
        let (done, decoded_rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("thumbnail decoder".into())
            .spawn(move || {
                for path in jobs {
                    let img = image::open(&path).ok().map(|i| {
                        let rgb = i.to_rgb8();
                        slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
                            rgb.as_raw(),
                            rgb.width(),
                            rgb.height(),
                        )
                    });
                    if done.send((path, img)).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn thumbnail decoder");
        Self {
            filter: Default::default(),
            kind: 0,
            intensity: 0,
            effects: false,
            shown: Vec::new(),
            seen: HashSet::new(),
            chips: Vec::new(),
            selected: None,
            expanded: false,
            side: Vec::new(),
            images: HashMap::new(),
            order: VecDeque::new(),
            decoding: HashSet::new(),
            decode_tx,
            decoded_rx,
        }
    }
}

impl LibraryView {
    /// The filter for the current tab and choices.
    pub fn query_filter(&self) -> openvj_core::library::Filter {
        let mut f = self.filter.clone();
        f.kinds = if self.effects {
            vec![Kind::Effect]
        } else {
            match SOURCE_KINDS.get(self.kind).and_then(|k| k.1) {
                Some(k) => vec![k],
                None => vec![Kind::Generator, Kind::MilkDrop, Kind::Preset],
            }
        };
        f.intensity = INTENSITY_RANGES.get(self.intensity).copied().flatten();
        if self.effects {
            f.audio_reactive = false;
        }
        f
    }

    /// The decoded thumbnail of a file, if it is in memory.
    pub fn image(&mut self, path: &Path) -> Option<slint::Image> {
        let img = self.images.get(path)?.clone();
        if let Some(i) = self.order.iter().position(|p| p == path) {
            let p = self.order.remove(i).expect("found");
            self.order.push_back(p);
        }
        Some(img)
    }

    /// Asks the decoder thread for a file's thumbnail.
    pub fn want_image(&mut self, path: PathBuf) {
        if !self.images.contains_key(&path) && self.decoding.insert(path.clone()) {
            let _ = self.decode_tx.send(path);
        }
    }

    /// Forgets a file's decoded thumbnail (it was replaced on disk).
    pub fn forget_image(&mut self, path: &Path) {
        self.images.remove(path);
        self.order.retain(|p| p != path);
    }

    /// Files decoded since the last call.
    pub fn take_decoded(&mut self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        while let Ok((path, buf)) = self.decoded_rx.try_recv() {
            self.decoding.remove(&path);
            let Some(buf) = buf else { continue };
            self.images.insert(path.clone(), slint::Image::from_rgb8(buf));
            self.order.push_back(path.clone());
            while self.order.len() > IMAGE_CACHE {
                if let Some(old) = self.order.pop_front() {
                    self.images.remove(&old);
                }
            }
            out.push(path);
        }
        out
    }
}

/// What a row of the expanded library's sidebar does when clicked.
#[derive(Debug, Clone, PartialEq)]
pub enum SideAction {
    Heading,
    View(openvj_core::library::View),
    /// Index into [`SOURCE_KINDS`].
    Kind(usize),
    Effects,
    Pack(String),
    Category(String),
}

/// A row of the expanded library's sidebar.
#[derive(Debug, Clone, PartialEq)]
pub struct SideRow {
    pub label: String,
    pub count: String,
    pub active: bool,
    pub action: SideAction,
}

/// Categories listed in the sidebar, at most.
const SIDE_CATEGORIES: usize = 12;

/// The expanded library's sidebar: views, kinds, crates, packs and the biggest categories,
/// each with how many items it holds in the current tab and view.
pub fn side_rows(lib: &Library, view: &LibraryView) -> Vec<SideRow> {
    use openvj_core::library::{Filter, View};
    let filter = view.query_filter();
    let heading =
        |label: &str| SideRow { label: label.into(), count: String::new(), active: false, action: SideAction::Heading };
    let count = |f: &Filter| lib.query(f).len();
    let mut rows = vec![heading("LIBRARY")];
    let kinds = Filter { kinds: filter.kinds.clone(), ..Default::default() };
    // Not reviewed items stay in the Discover layout: thousands of them don't belong in a grid.
    let views = [View::MyLibrary, View::Favorites, View::Recent, View::Unwanted];
    for v in views {
        let n = count(&Filter { view: v.clone(), ..kinds.clone() });
        rows.push(SideRow {
            label: chip_label(&v),
            count: thousands(n),
            active: filter.view == v,
            action: SideAction::View(v),
        });
    }

    rows.push(heading("KIND"));
    let in_view = Filter { view: filter.view.clone(), ..Default::default() };
    for (i, (label, kind)) in SOURCE_KINDS.iter().enumerate() {
        let kinds = match kind {
            Some(k) => vec![*k],
            None => vec![Kind::Generator, Kind::MilkDrop, Kind::Preset],
        };
        rows.push(SideRow {
            label: if kind.is_none() { "All sources".into() } else { (*label).into() },
            count: thousands(count(&Filter { kinds, ..in_view.clone() })),
            active: !view.effects && view.kind == i,
            action: SideAction::Kind(i),
        });
    }
    rows.push(SideRow {
        label: "Effects".into(),
        count: thousands(count(&Filter { kinds: vec![Kind::Effect], ..in_view.clone() })),
        active: view.effects,
        action: SideAction::Effects,
    });

    if !lib.crates().is_empty() {
        rows.push(heading("CRATES"));
        for name in lib.crates() {
            let v = View::Crate(name.clone());
            rows.push(SideRow {
                label: name.clone(),
                count: thousands(count(&Filter { view: v.clone(), ..kinds.clone() })),
                active: filter.view == v,
                action: SideAction::View(v),
            });
        }
    }

    // Packs and categories of what the view shows (before search, pack and category).
    let base = Filter { pack: String::new(), category: String::new(), search: String::new(), ..filter.clone() };
    let items = lib.query(&base);
    let mut packs: BTreeMap<&str, usize> = BTreeMap::new();
    let mut categories: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for item in &items {
        *packs.entry(item.pack.as_str()).or_default() += 1;
        for c in &item.categories {
            categories.entry(c.to_lowercase()).or_insert_with(|| (c.clone(), 0)).1 += 1;
        }
    }
    packs.remove("");
    if !packs.is_empty() {
        rows.push(heading("PACK"));
        for (pack, n) in packs {
            rows.push(SideRow {
                label: pack.into(),
                count: thousands(n),
                active: filter.pack == pack,
                action: SideAction::Pack(pack.into()),
            });
        }
    }
    let mut categories: Vec<(String, usize)> = categories.into_values().collect();
    categories.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    categories.truncate(SIDE_CATEGORIES);
    if !categories.is_empty() {
        rows.push(heading("CATEGORY"));
        for (cat, n) in categories {
            rows.push(SideRow {
                active: filter.category.eq_ignore_ascii_case(&cat),
                count: thousands(n),
                action: SideAction::Category(cat.clone()),
                label: cat,
            });
        }
    }
    rows
}

/// "Used 3 times, last today" for the expanded library's info panel.
pub fn usage_text(uses: u32, last_used: Option<u64>, now: u64) -> String {
    let Some(last) = last_used.filter(|_| uses > 0) else { return "Not used yet".into() };
    let days = now.saturating_sub(last) / 86_400;
    let when = match days {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        d => format!("{d} days ago"),
    };
    let times = if uses == 1 { "once".to_owned() } else { format!("{uses} times") };
    format!("Used {times}, last {when}")
}

/// The view chips: My library, Favorites, Recent, each crate, Unwanted. Not reviewed items
/// have no chip: they are sorted in the Discover layout.
pub fn chip_views(lib: &Library) -> Vec<openvj_core::library::View> {
    use openvj_core::library::View;
    let mut v = vec![View::MyLibrary, View::Favorites, View::Recent];
    v.extend(lib.crates().iter().cloned().map(View::Crate));
    v.push(View::Unwanted);
    v
}

/// A chip's label.
pub fn chip_label(view: &openvj_core::library::View) -> String {
    use openvj_core::library::View;
    match view {
        View::MyLibrary => "My library".into(),
        View::Favorites => "★ Favorites".into(),
        View::Recent => "Recent".into(),
        View::Crate(name) => name.clone(),
        View::Discover => "Discover".into(),
        View::Unwanted => "Unwanted".into(),
        View::All => "Everything".into(),
    }
}

/// The badge on a tile.
pub fn kind_badge(kind: Kind) -> &'static str {
    match kind {
        Kind::Generator => "GEN",
        Kind::Effect => "FX",
        Kind::MilkDrop => "MD",
        Kind::Preset => "PRE",
    }
}

/// Numbers as the chips show them: 1,018.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settled_shows_the_first_version_at_once_and_later_ones_when_quiet() {
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        let mut s = Settled::default();
        assert_eq!(s.poll(1, at(0)), Some(true));
        assert_eq!(s.poll(1, at(16)), None);
        // A pack being unpacked: a new version every second never settles.
        assert_eq!(s.poll(2, at(1000)), None);
        assert_eq!(s.poll(3, at(2000)), None);
        assert_eq!(s.poll(4, at(3000)), None);
        assert_eq!(s.poll(4, at(4000)), None);
        // Quiet for long enough: one rebuild for the whole run.
        assert_eq!(s.poll(4, at(3000) + QUIET), Some(false));
        assert_eq!(s.poll(4, at(9000)), None);
    }

    #[test]
    fn thumb_keys_follow_file_content() {
        let dir = std::env::temp_dir().join(format!("openvj-thumbkeys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.fs");
        std::fs::write(&f, "one").unwrap();
        let a = thumb_key("isf:a", Kind::Generator, Some(&f));
        assert_eq!(a, thumb_key("isf:a", Kind::Generator, Some(&f)), "stable");
        assert_ne!(a, thumb_key("isf:a", Kind::Effect, Some(&f)));
        std::fs::write(&f, "two").unwrap();
        assert_ne!(a, thumb_key("isf:a", Kind::Generator, Some(&f)));
        assert_eq!(a.len(), 16);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn view_filters_by_tab_kind_and_intensity() {
        let mut view = LibraryView::default();
        let f = view.query_filter();
        assert_eq!(f.kinds, [Kind::Generator, Kind::MilkDrop, Kind::Preset]);
        assert_eq!(f.intensity, None);
        view.kind = 2;
        view.intensity = 3;
        let f = view.query_filter();
        assert_eq!((f.kinds.as_slice(), f.intensity), ([Kind::MilkDrop].as_slice(), Some((4, 5))));
        view.effects = true;
        view.filter.audio_reactive = true;
        let f = view.query_filter();
        assert_eq!(f.kinds, [Kind::Effect]);
        assert!(!f.audio_reactive, "effects have no audio-reactive filter");
    }

    #[test]
    fn not_reviewed_thumbnails_wait_until_requested() {
        let mut cache = ThumbCache::new(None);
        cache.deferred.insert("milk:a".into());
        cache.keys.insert("milk:a".into(), "key-a".into());
        assert_eq!(cache.pending(), 0);
        cache.request("milk:a");
        cache.request("milk:a");
        cache.request("milk:unknown");
        assert_eq!(cache.todo, ["milk:a"]);
    }

    #[test]
    fn chips_list_crates_and_leave_discover_out() {
        use openvj_core::library::View;
        let mut lib = Library::default();
        lib.add_crate("Peak hour");
        let labels: Vec<String> = chip_views(&lib).iter().map(chip_label).collect();
        assert_eq!(labels, ["My library", "★ Favorites", "Recent", "Peak hour", "Unwanted"]);
        assert_eq!(chip_views(&lib)[3], View::Crate("Peak hour".into()));
    }

    #[test]
    fn sidebar_counts_views_kinds_and_packs() {
        use openvj_core::library::{Library, LibraryFile, View};
        let item = |id: &str, kind, pack: &str, cat: &str| Item {
            id: id.into(),
            kind,
            name: id.into(),
            pack: pack.into(),
            description: String::new(),
            credit: String::new(),
            categories: vec![cat.into()],
            audio_reactive: false,
            bundled: true,
            path: None,
        };
        let mut lib = Library::new(
            vec![
                item("gen:a", Kind::Generator, "Built-in", "Tunnel"),
                item("isf:b", Kind::Generator, "Ghost Arcade", "tunnel"),
                item("isf:c", Kind::Effect, "Ghost Arcade", "Glitch"),
            ],
            LibraryFile::default(),
        );
        for id in ["gen:a", "isf:b", "isf:c"] {
            lib.set_status(id, openvj_core::library::Status::Kept);
        }
        lib.add_to_crate("gen:a", "Techno");
        let view = LibraryView::default();
        let rows = side_rows(&lib, &view);
        let row = |label: &str| rows.iter().find(|r| r.label == label).expect(label).clone();
        assert_eq!(row("My library").count, "2");
        assert!(row("My library").active);
        // Not reviewed items are sorted in the Discover layout, not listed here.
        assert!(rows.iter().all(|r| r.label != "Discover" && r.label != "Everything"));
        assert_eq!(row("All sources").count, "2");
        assert_eq!(row("Effects").count, "1");
        assert_eq!(row("Techno").action, SideAction::View(View::Crate("Techno".into())));
        assert_eq!(row("Ghost Arcade").count, "1");
        // Categories group case-insensitively.
        assert_eq!(row("Tunnel").count, "2");
        assert!(rows.iter().all(|r| r.label != "Glitch"));
    }

    #[test]
    fn usage_reads_naturally() {
        assert_eq!(usage_text(0, None, 1000), "Not used yet");
        assert_eq!(usage_text(1, Some(1000), 1000), "Used once, last today");
        assert_eq!(usage_text(3, Some(0), 3 * 86_400), "Used 3 times, last 3 days ago");
    }

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(1018), "1,018");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn known_fnv_value() {
        assert_eq!(fnv1a(FNV_OFFSET, b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn sources_for_each_kind() {
        let item = |id: &str, kind| Item {
            id: id.into(),
            kind,
            name: String::new(),
            pack: String::new(),
            description: String::new(),
            credit: String::new(),
            categories: Vec::new(),
            audio_reactive: false,
            bundled: false,
            path: None,
        };
        let src = |id, kind| match thumbnail_source(&item(id, kind)) {
            Some(ThumbnailSource::Clip(clip)) => Some(*clip),
            _ => None,
        };
        let plasma = src("gen:plasma", Kind::Generator).expect("built-in");
        assert!(matches!(plasma.source, ClipSource::Generator { kind: GeneratorKind::Plasma }));
        assert_eq!(src("isf:blur", Kind::Effect).expect("effect").effects.len(), 1);
        let milk = src("milk:Geiss/A.milk", Kind::MilkDrop).expect("milk");
        assert!(matches!(milk.source, ClipSource::Milkdrop { preset } if preset == "Geiss/A.milk"));
        assert!(src("preset:x.ovjpreset", Kind::Preset).is_none(), "no file");
    }
}
