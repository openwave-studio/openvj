//! MIDI mappings: which controller button, pad or knob drives which part of a composition.
//!
//! This module is pure data and logic. Opening MIDI ports is the app's job; it feeds raw
//! messages to [`MidiMap::handle`] and applies the resulting [`MidiAction`]s with
//! [`apply_midi`].

use serde::{Deserialize, Serialize};

use crate::{BlendMode, Composition};

/// A message from a MIDI controller, as far as mappings care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiMessage {
    /// Note on with a velocity above zero.
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    /// Note off, or note on with velocity zero.
    NoteOff {
        channel: u8,
        note: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
}

impl MidiMessage {
    /// Parses a raw channel message. Clock, sysex and other messages return `None`.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let [status, data1, rest @ ..] = bytes else { return None };
        let data2 = rest.first().copied().unwrap_or(0) & 0x7f;
        let (channel, data1) = (status & 0x0f, data1 & 0x7f);
        Some(match status & 0xf0 {
            0x80 => MidiMessage::NoteOff { channel, note: data1 },
            0x90 if data2 == 0 => MidiMessage::NoteOff { channel, note: data1 },
            0x90 => MidiMessage::NoteOn { channel, note: data1, velocity: data2 },
            0xb0 => MidiMessage::ControlChange { channel, controller: data1, value: data2 },
            _ => return None,
        })
    }

    /// The control this message came from.
    pub fn control(self) -> MidiControl {
        match self {
            MidiMessage::NoteOn { channel, note, .. } | MidiMessage::NoteOff { channel, note } => {
                MidiControl { kind: MidiKind::Note, channel, number: note }
            }
            MidiMessage::ControlChange { channel, controller, .. } => {
                MidiControl { kind: MidiKind::Cc, channel, number: controller }
            }
        }
    }

    /// The message's value, normalised to 0..1 (velocity for notes, 0 for note off).
    pub fn value(self) -> f32 {
        match self {
            MidiMessage::NoteOn { velocity, .. } => velocity as f32 / 127.0,
            MidiMessage::NoteOff { .. } => 0.0,
            MidiMessage::ControlChange { value, .. } => value as f32 / 127.0,
        }
    }

    /// True when a button goes down: a note on, or a CC above zero.
    pub fn is_press(self) -> bool {
        match self {
            MidiMessage::NoteOn { .. } => true,
            MidiMessage::NoteOff { .. } => false,
            MidiMessage::ControlChange { value, .. } => value > 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MidiKind {
    Note,
    Cc,
}

/// One physical control: a note or controller number on a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MidiControl {
    pub kind: MidiKind,
    /// 0..15 (shown to people as 1..16).
    pub channel: u8,
    pub number: u8,
}

impl MidiControl {
    pub fn label(&self) -> String {
        let kind = match self.kind {
            MidiKind::Note => "Note",
            MidiKind::Cc => "CC",
        };
        format!("{kind} {} ch {}", self.number, self.channel + 1)
    }
}

/// A layer by position, or whichever layer is selected when the message arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerRef {
    Index(usize),
    Selected,
}

impl LayerRef {
    fn resolve(self, selected: usize) -> usize {
        match self {
            LayerRef::Index(i) => i,
            LayerRef::Selected => selected,
        }
    }
}

/// An effect in a layer's chain, or in the composition's chain when `layer` is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectRef {
    pub layer: Option<LayerRef>,
    pub index: usize,
}

/// A clip by its slot, or whichever clip a layer is playing when the message arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClipRef {
    Slot { layer: usize, column: usize },
    Playing { layer: LayerRef },
}

impl ClipRef {
    /// The (layer, column) this names right now, if that slot holds a clip.
    pub fn resolve(self, comp: &Composition, selected: usize) -> Option<(usize, usize)> {
        let slot = match self {
            ClipRef::Slot { layer, column } => (layer, column),
            ClipRef::Playing { layer } => {
                let l = layer.resolve(selected);
                (l, comp.layers.get(l)?.playing_column()?)
            }
        };
        comp.clip(slot.0, slot.1).map(|_| slot)
    }
}

/// What a mapping controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MidiTarget {
    Master,
    LayerOpacity {
        layer: LayerRef,
    },
    LayerBypass {
        layer: LayerRef,
    },
    LayerSolo {
        layer: LayerRef,
    },
    LayerSelect {
        layer: LayerRef,
    },
    LayerClear {
        layer: LayerRef,
    },
    LayerBlend {
        layer: LayerRef,
        blend: BlendMode,
    },
    /// A fader that steps through the blend modes.
    LayerBlendFader {
        layer: LayerRef,
    },
    LayerNextClip {
        layer: LayerRef,
    },
    /// Triggers cue point `cue` (0-based, below [`crate::CUE_COUNT`]) on the clip the layer
    /// plays: jumps there, or sets it at the playhead if it isn't set yet.
    LayerCue {
        layer: LayerRef,
        cue: usize,
    },
    LayerPrevClip {
        layer: LayerRef,
    },
    ClipLaunch {
        layer: usize,
        column: usize,
    },
    ColumnLaunch {
        column: usize,
    },
    /// Launches the column after (or before) the last one launched.
    ColumnStep {
        forward: bool,
    },
    /// Opens the next (or previous) deck.
    DeckStep {
        forward: bool,
    },
    /// Makes the next (or previous) colour pool active.
    PoolStep {
        forward: bool,
    },
    DeckSelect {
        deck: usize,
    },
    ClearAll,
    EffectParam {
        effect: EffectRef,
        param: usize,
    },
    EffectMix {
        effect: EffectRef,
    },
    EffectBypass {
        effect: EffectRef,
    },
    TempoTap,
    TempoResync,
    /// Sets the tempo across [`BPM_RANGE`].
    Tempo,
    /// The A/B crossfader's position.
    Crossfader,
    /// A layer's transition time, across 0..[`MAX_TRANSITION`] seconds.
    LayerTransition {
        layer: LayerRef,
    },
    /// A channel of a layer's fixed Transform.
    LayerTransform {
        layer: LayerRef,
        param: usize,
    },
    /// A clip's speed, across 0..[`MAX_CLIP_SPEED`].
    ClipSpeed {
        clip: ClipRef,
    },
    /// A generator parameter of a clip: a built-in generator's parameter, or an ISF
    /// generator's channel.
    ClipParam {
        clip: ClipRef,
        param: usize,
    },
    /// A channel of a clip's fixed Transform.
    ClipTransform {
        clip: ClipRef,
        param: usize,
    },
    ClipEffectParam {
        clip: ClipRef,
        effect: usize,
        param: usize,
    },
    ClipEffectMix {
        clip: ClipRef,
        effect: usize,
    },
    ClipEffectBypass {
        clip: ClipRef,
        effect: usize,
    },
    GroupOpacity {
        group: usize,
    },
    GroupBypass {
        group: usize,
    },
    GroupSolo {
        group: usize,
    },
    GroupEffectParam {
        group: usize,
        effect: usize,
        param: usize,
    },
    GroupEffectMix {
        group: usize,
        effect: usize,
    },
    GroupEffectBypass {
        group: usize,
        effect: usize,
    },
}

/// The fastest clip speed a full-range fader on [`MidiTarget::ClipSpeed`] reaches.
pub const MAX_CLIP_SPEED: f32 = 4.0;
/// The longest transition a full-range fader on [`MidiTarget::LayerTransition`] sets, in seconds.
pub const MAX_TRANSITION: f32 = 4.0;

/// The tempo a full-range fader on [`MidiTarget::Tempo`] covers (Resolume's range).
pub const BPM_RANGE: (f32, f32) = (20.0, 500.0);

impl MidiTarget {
    /// True for targets that hold a continuous value (a fader makes sense).
    pub fn is_ranged(&self) -> bool {
        matches!(
            self,
            MidiTarget::Master
                | MidiTarget::LayerOpacity { .. }
                | MidiTarget::LayerBlendFader { .. }
                | MidiTarget::EffectParam { .. }
                | MidiTarget::EffectMix { .. }
                | MidiTarget::Tempo
                | MidiTarget::Crossfader
                | MidiTarget::LayerTransition { .. }
                | MidiTarget::LayerTransform { .. }
                | MidiTarget::ClipSpeed { .. }
                | MidiTarget::ClipParam { .. }
                | MidiTarget::ClipTransform { .. }
                | MidiTarget::ClipEffectParam { .. }
                | MidiTarget::ClipEffectMix { .. }
                | MidiTarget::GroupOpacity { .. }
                | MidiTarget::GroupEffectParam { .. }
                | MidiTarget::GroupEffectMix { .. }
        )
    }

    /// True for on/off targets.
    pub fn is_switch(&self) -> bool {
        matches!(
            self,
            MidiTarget::LayerBypass { .. }
                | MidiTarget::LayerSolo { .. }
                | MidiTarget::EffectBypass { .. }
                | MidiTarget::ClipEffectBypass { .. }
                | MidiTarget::GroupBypass { .. }
                | MidiTarget::GroupSolo { .. }
                | MidiTarget::GroupEffectBypass { .. }
        )
    }

    /// The behaviour a newly learned mapping starts with: faders follow a knob (or flip
    /// between min and max when a pad is pressed), switches toggle, the rest launch on press.
    pub fn default_behaviour(&self, control: MidiControl) -> MidiBehaviour {
        if self.is_ranged() {
            if control.kind == MidiKind::Note { MidiBehaviour::Toggle } else { MidiBehaviour::Fader }
        } else if self.is_switch() {
            MidiBehaviour::Toggle
        } else {
            MidiBehaviour::Press
        }
    }

    /// The id the app gives the on-screen control for this target, for map mode. Only
    /// targets with a control of their own on screen have one.
    ///
    /// `master`, `crossfader`, `tap`, `opacity:L`, `bypass:L`, `solo:L`, `clear:L`,
    /// `clip:L:C`, `column:C`, and for effects `fx:S:I:P`, `fxmix:S:I` and `fxbypass:S:I`,
    /// where S is a layer index or `comp` and I the effect's place in that chain.
    pub fn ui_id(&self) -> Option<String> {
        fn chain(e: &EffectRef) -> Option<String> {
            match e.layer {
                None => Some(format!("comp:{}", e.index)),
                Some(LayerRef::Index(l)) => Some(format!("{l}:{}", e.index)),
                Some(LayerRef::Selected) => None,
            }
        }
        Some(match self {
            MidiTarget::Master => "master".into(),
            MidiTarget::Crossfader => "crossfader".into(),
            MidiTarget::TempoTap => "tap".into(),
            MidiTarget::PoolStep { forward: true } => "pool:next".into(),
            MidiTarget::PoolStep { forward: false } => "pool:prev".into(),
            MidiTarget::LayerOpacity { layer: LayerRef::Index(l) } => format!("opacity:{l}"),
            MidiTarget::LayerBypass { layer: LayerRef::Index(l) } => format!("bypass:{l}"),
            MidiTarget::LayerSolo { layer: LayerRef::Index(l) } => format!("solo:{l}"),
            MidiTarget::LayerClear { layer: LayerRef::Index(l) } => format!("clear:{l}"),
            MidiTarget::LayerCue { layer: LayerRef::Index(l), cue } => format!("cue:{l}:{cue}"),
            MidiTarget::ClipLaunch { layer, column } => format!("clip:{layer}:{column}"),
            MidiTarget::ColumnLaunch { column } => format!("column:{column}"),
            MidiTarget::EffectParam { effect, param } => format!("fx:{}:{param}", chain(effect)?),
            MidiTarget::EffectMix { effect } => format!("fxmix:{}", chain(effect)?),
            MidiTarget::EffectBypass { effect } => format!("fxbypass:{}", chain(effect)?),
            MidiTarget::GroupOpacity { group } => format!("gopacity:{group}"),
            MidiTarget::GroupBypass { group } => format!("gbypass:{group}"),
            MidiTarget::GroupSolo { group } => format!("gsolo:{group}"),
            _ => return None,
        })
    }

    /// The target an on-screen control's id stands for; the inverse of [`ui_id`](Self::ui_id).
    pub fn from_ui_id(id: &str) -> Option<Self> {
        let parts: Vec<&str> = id.split(':').collect();
        let num = |i: usize| parts.get(i)?.parse::<usize>().ok();
        let layer = || Some(LayerRef::Index(num(1)?));
        let effect = || {
            let layer = match *parts.get(1)? {
                "comp" => None,
                l => Some(LayerRef::Index(l.parse().ok()?)),
            };
            Some(EffectRef { layer, index: num(2)? })
        };
        let n = parts.len();
        Some(match (parts[0], n) {
            ("master", 1) => MidiTarget::Master,
            ("crossfader", 1) => MidiTarget::Crossfader,
            ("tap", 1) => MidiTarget::TempoTap,
            ("pool", 2) if parts[1] == "next" => MidiTarget::PoolStep { forward: true },
            ("pool", 2) if parts[1] == "prev" => MidiTarget::PoolStep { forward: false },
            ("opacity", 2) => MidiTarget::LayerOpacity { layer: layer()? },
            ("bypass", 2) => MidiTarget::LayerBypass { layer: layer()? },
            ("solo", 2) => MidiTarget::LayerSolo { layer: layer()? },
            ("clear", 2) => MidiTarget::LayerClear { layer: layer()? },
            ("cue", 3) => MidiTarget::LayerCue { layer: layer()?, cue: num(2).filter(|&c| c < crate::CUE_COUNT)? },
            ("clip", 3) => MidiTarget::ClipLaunch { layer: num(1)?, column: num(2)? },
            ("column", 2) => MidiTarget::ColumnLaunch { column: num(1)? },
            ("fx", 4) => MidiTarget::EffectParam { effect: effect()?, param: num(3)? },
            ("fxmix", 3) => MidiTarget::EffectMix { effect: effect()? },
            ("fxbypass", 3) => MidiTarget::EffectBypass { effect: effect()? },
            ("gopacity", 2) => MidiTarget::GroupOpacity { group: num(1)? },
            ("gbypass", 2) => MidiTarget::GroupBypass { group: num(1)? },
            ("gsolo", 2) => MidiTarget::GroupSolo { group: num(1)? },
            _ => return None,
        })
    }
}

/// How a control's messages turn into changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MidiBehaviour {
    /// The control's value sets the target (knobs and faders).
    #[default]
    Fader,
    /// Each press flips the target between off and on (or min and max).
    Toggle,
    /// Pressing turns the target on (or launches it); releasing does nothing.
    Press,
    /// On while held, off when released.
    Hold,
}

/// One control driving one target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiMapping {
    pub control: MidiControl,
    pub target: MidiTarget,
    #[serde(default)]
    pub behaviour: MidiBehaviour,
    /// The part of the target's 0..1 range the control covers.
    #[serde(default)]
    pub min: f32,
    #[serde(default = "one")]
    pub max: f32,
    /// The controller this mapping listens to. While a controller with this name is
    /// connected, the same note or CC from other controllers is ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

fn one() -> f32 {
    1.0
}

impl MidiMapping {
    pub fn new(control: MidiControl, target: MidiTarget, behaviour: MidiBehaviour) -> Self {
        Self { control, target, behaviour, min: 0.0, max: 1.0, device: None }
    }
}

/// A set of mappings, usually for one controller (like a Resolume MIDI shortcut preset).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiMap {
    /// The preset's name, such as "Circuit Tracks".
    pub name: String,
    /// The controller most of the mappings are for, for display. Each mapping keeps its own.
    pub device: Option<String>,
    pub mappings: Vec<MidiMapping>,
    /// OSC addresses learned in map mode (see [`crate::osc`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub osc: Vec<crate::osc::OscMapping>,
    /// Computer keys learned in keyboard map mode.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<KeyMapping>,
}

/// A computer key driving one target, like Resolume's keyboard shortcuts. Keys are buttons:
/// they toggle, press or hold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyMapping {
    /// The key's text as typed: "q", "Q" (with Shift), " ", or one of the special keys
    /// such as the arrows (see [`key_label`]).
    pub key: String,
    pub target: MidiTarget,
    #[serde(default)]
    pub behaviour: MidiBehaviour,
    #[serde(default)]
    pub min: f32,
    #[serde(default = "one")]
    pub max: f32,
}

/// Special keys, as Slint reports them, and how they are shown.
const SPECIAL_KEYS: &[(char, &str)] = &[
    (' ', "Space"),
    ('\t', "Tab"),
    ('\n', "Return"),
    ('\r', "Return"),
    ('\u{F700}', "↑"),
    ('\u{F701}', "↓"),
    ('\u{F702}', "←"),
    ('\u{F703}', "→"),
    ('\u{F704}', "F1"),
    ('\u{F705}', "F2"),
    ('\u{F706}', "F3"),
    ('\u{F707}', "F4"),
    ('\u{F708}', "F5"),
    ('\u{F709}', "F6"),
    ('\u{F70A}', "F7"),
    ('\u{F70B}', "F8"),
    ('\u{F70C}', "F9"),
    ('\u{F70D}', "F10"),
    ('\u{F70E}', "F11"),
    ('\u{F70F}', "F12"),
    ('\u{F729}', "Home"),
    ('\u{F72B}', "End"),
    ('\u{F72C}', "Page Up"),
    ('\u{F72D}', "Page Down"),
];

/// True for a key that can be mapped: one printable character or a special key from the
/// list. Escape, Delete and Backspace stay the app's, and so do modifier keys on their own.
pub fn is_mappable_key(key: &str) -> bool {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return false };
    SPECIAL_KEYS.iter().any(|(k, _)| *k == c) || (!c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c))
}

/// How a key is shown on its tag: "Q", "⇧Q", "Space", "←".
pub fn key_label(key: &str) -> String {
    let mut chars = key.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return key.to_owned() };
    if let Some((_, name)) = SPECIAL_KEYS.iter().find(|(k, _)| *k == c) {
        return (*name).to_owned();
    }
    if c.is_uppercase() { format!("⇧{c}") } else { c.to_uppercase().collect() }
}

/// What a single message asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MidiInput {
    /// Set a ranged target to this 0..1 value, or a switch on when it is ≥ 0.5.
    Set(f32),
    /// Flip a switch, or move a ranged target between its min and max.
    Toggle { min: f32, max: f32 },
    /// Launch or trigger the target.
    Trigger,
    /// A clip launch's note was let go (for Piano clips).
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidiAction {
    pub target: MidiTarget,
    pub input: MidiInput,
}

impl MidiMap {
    pub fn is_empty(&self) -> bool {
        self.mappings.is_empty() && self.osc.is_empty() && self.keys.is_empty()
    }

    /// Maps `control` (from `device`, when known) to `target`, as in map mode. It replaces
    /// any mapping of that target, and any mapping of that control from the same device,
    /// so one knob drives one thing and one thing answers one knob.
    pub fn learn(&mut self, control: MidiControl, device: Option<&str>, target: MidiTarget) -> &MidiMapping {
        let same_source = |m: &MidiMapping| {
            m.control == control
                && match (&m.device, device) {
                    (Some(a), Some(b)) => same_device(a, b),
                    (None, _) | (_, None) => true,
                }
        };
        self.mappings.retain(|m| m.target != target && !same_source(m));
        let mut mapping = MidiMapping::new(control, target, target.default_behaviour(control));
        mapping.device = device.map(str::to_owned);
        if self.device.is_none() {
            self.device = mapping.device.clone();
        }
        self.mappings.push(mapping);
        self.mappings.last().unwrap()
    }

    /// Removes every MIDI and OSC mapping of `target`. Returns true if there was one.
    pub fn forget(&mut self, target: MidiTarget) -> bool {
        let before = self.mappings.len() + self.osc.len();
        self.mappings.retain(|m| m.target != target);
        self.osc.retain(|m| m.target != target);
        self.mappings.len() + self.osc.len() != before
    }

    /// Maps `key` to `target`, as in keyboard map mode, replacing any key mapping of that
    /// target and any other target of that key.
    pub fn learn_key(&mut self, key: &str, target: MidiTarget) -> &KeyMapping {
        self.keys.retain(|m| m.target != target && m.key != key);
        let behaviour = match target.default_behaviour(MidiControl { kind: MidiKind::Note, channel: 0, number: 0 }) {
            MidiBehaviour::Fader => MidiBehaviour::Toggle,
            b => b,
        };
        self.keys.push(KeyMapping { key: key.to_owned(), target, behaviour, min: 0.0, max: 1.0 });
        self.keys.last().unwrap()
    }

    /// Removes the key mapping of `target`. Returns true if there was one.
    pub fn forget_key(&mut self, target: MidiTarget) -> bool {
        let before = self.keys.len();
        self.keys.retain(|m| m.target != target);
        self.keys.len() != before
    }

    pub fn key_mapping_for(&self, target: MidiTarget) -> Option<&KeyMapping> {
        self.keys.iter().find(|m| m.target == target)
    }

    pub fn key_mapping_for_mut(&mut self, target: MidiTarget) -> Option<&mut KeyMapping> {
        self.keys.iter_mut().find(|m| m.target == target)
    }

    /// True if `key` drives anything (so it shouldn't also search or launch a column).
    pub fn has_key(&self, key: &str) -> bool {
        self.keys.iter().any(|m| m.key == key)
    }

    /// The actions a key press (or release) triggers. A release matches the key in either
    /// case, so letting go of Shift before the key still ends a hold.
    pub fn handle_key(&self, key: &str, press: bool) -> Vec<MidiAction> {
        self.keys
            .iter()
            .filter(|m| if press { m.key == key } else { m.key.to_lowercase() == key.to_lowercase() })
            .filter_map(|m| {
                let input = input_for(m.target, m.behaviour, m.min, m.max, press, if press { 1.0 } else { 0.0 })?;
                Some(MidiAction { target: m.target, input })
            })
            .collect()
    }

    /// The first mapping of `target`, if any.
    pub fn mapping_for(&self, target: MidiTarget) -> Option<&MidiMapping> {
        self.mappings.iter().find(|m| m.target == target)
    }

    pub fn mapping_for_mut(&mut self, target: MidiTarget) -> Option<&mut MidiMapping> {
        self.mappings.iter_mut().find(|m| m.target == target)
    }

    /// The actions one message triggers, in mapping order.
    pub fn handle(&self, msg: MidiMessage) -> Vec<MidiAction> {
        self.handle_from(msg, "", &[])
    }

    /// Like [`handle`](Self::handle), for a message from port `port` while `connected`
    /// ports are open: a mapping made for a device that is connected only answers that
    /// device.
    pub fn handle_from(&self, msg: MidiMessage, port: &str, connected: &[String]) -> Vec<MidiAction> {
        let control = msg.control();
        let press = msg.is_press();
        let listens = |m: &MidiMapping| match &m.device {
            Some(d) if connected.iter().any(|p| same_device(p, d)) => same_device(port, d),
            _ => true,
        };
        self.mappings
            .iter()
            .filter(|m| m.control == control && listens(m))
            .filter_map(|m| {
                let input = input_for(m.target, m.behaviour, m.min, m.max, press, msg.value())?;
                Some(MidiAction { target: m.target, input })
            })
            .collect()
    }
}

/// What a button or fader message asks of a target: `press` is whether it went down, and
/// `value` its 0..1 value (a knob's position, a pad's velocity).
fn input_for(
    target: MidiTarget,
    behaviour: MidiBehaviour,
    min: f32,
    max: f32,
    press: bool,
    value: f32,
) -> Option<MidiInput> {
    Some(if target.is_ranged() || target.is_switch() {
        match behaviour {
            MidiBehaviour::Fader => MidiInput::Set(min + (max - min) * value),
            MidiBehaviour::Toggle if press => MidiInput::Toggle { min, max },
            MidiBehaviour::Press if press => MidiInput::Set(max),
            MidiBehaviour::Hold => MidiInput::Set(if press { max } else { min }),
            _ => return None,
        }
    } else if let MidiTarget::ClipLaunch { .. } = target {
        // Clip launches carry the note's velocity, and its release, for Piano clips.
        if press { MidiInput::Set(value) } else { MidiInput::Release }
    } else if press {
        MidiInput::Trigger
    } else {
        return None;
    })
}

/// True if a port name and a preset's device name refer to the same controller. Port names
/// differ between systems ("Circuit Tracks MIDI" on macOS, "Circuit Tracks:Circuit Tracks
/// MIDI 1 24:0" on Linux), so this compares letters and digits only and accepts either
/// containing the other.
pub fn same_device(port: &str, device: &str) -> bool {
    let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let (p, d) = (norm(port), norm(device));
    !p.is_empty() && !d.is_empty() && (p.contains(&d) || d.contains(&p))
}

/// Things an action asks of the app, beyond changing the composition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MidiEffect {
    /// The composition changed.
    Changed,
    /// Nothing to do (the target doesn't exist in this composition).
    Ignored,
    SelectLayer(usize),
    TapTempo,
    ResyncTempo,
    /// Launch the next (or previous) column; the app knows which column was launched last.
    StepColumn {
        forward: bool,
    },
    /// Open this deck.
    OpenDeck(usize),
}

/// Applies one action to a composition at time `now`. `selected` is the selected layer.
pub fn apply_midi(comp: &mut Composition, action: MidiAction, now: f64, selected: usize) -> MidiEffect {
    use MidiEffect::*;

    fn ranged(p: &mut f32, input: MidiInput) {
        *p = match input {
            MidiInput::Set(v) => v,
            MidiInput::Toggle { min, max } => {
                if *p < (min + max) / 2.0 {
                    max
                } else {
                    min
                }
            }
            MidiInput::Trigger | MidiInput::Release => *p,
        }
        .clamp(0.0, 1.0);
    }
    fn switch(b: &mut bool, input: MidiInput) {
        *b = match input {
            MidiInput::Set(v) => v >= 0.5,
            MidiInput::Toggle { .. } => !*b,
            MidiInput::Trigger => true,
            MidiInput::Release => *b,
        };
    }

    let input = action.input;
    let n_layers = comp.layers.len();
    let layer_of = |r: LayerRef| Some(r.resolve(selected)).filter(|&l| l < n_layers);
    match action.target {
        MidiTarget::Master => ranged(&mut comp.master, input),
        MidiTarget::LayerOpacity { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            ranged(&mut comp.layers[l].opacity, input);
        }
        MidiTarget::LayerBypass { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            switch(&mut comp.layers[l].bypass, input);
        }
        MidiTarget::LayerSolo { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            switch(&mut comp.layers[l].solo, input);
        }
        MidiTarget::LayerSelect { layer } => return layer_of(layer).map_or(Ignored, SelectLayer),
        MidiTarget::LayerClear { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            comp.clear_layer(l, now);
        }
        MidiTarget::LayerBlend { layer, blend } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            comp.layers[l].blend = blend;
        }
        MidiTarget::LayerNextClip { layer } | MidiTarget::LayerPrevClip { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            let forward = matches!(action.target, MidiTarget::LayerNextClip { .. });
            let Some(col) = step_clip(comp, l, forward) else { return Ignored };
            comp.trigger(l, col, now);
        }
        MidiTarget::LayerCue { layer, cue } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            if comp.layers[l].playing_column().is_none() {
                return Ignored;
            }
            comp.trigger_layer_cue(l, cue, now);
        }
        MidiTarget::ClipLaunch { layer, column } => {
            if comp.clip(layer, column).is_none() {
                return Ignored;
            }
            match input {
                MidiInput::Release => comp.release(layer, column, now),
                MidiInput::Set(velocity) => comp.trigger_velocity(layer, column, now, velocity),
                _ => comp.trigger(layer, column, now),
            }
        }
        MidiTarget::ColumnLaunch { column } => {
            if column >= comp.columns.len() {
                return Ignored;
            }
            comp.trigger_column(column, now);
        }
        MidiTarget::LayerBlendFader { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            let MidiInput::Set(v) = input else { return Ignored };
            let n = BlendMode::ALL.len();
            comp.layers[l].blend = BlendMode::ALL[((v.clamp(0.0, 1.0) * n as f32) as usize).min(n - 1)];
        }
        MidiTarget::ColumnStep { forward } => return StepColumn { forward },
        MidiTarget::PoolStep { forward } => comp.colours.step(if forward { 1 } else { -1 }),
        MidiTarget::DeckStep { forward } => {
            let n = comp.decks.len().max(1);
            let c = comp.current_deck;
            return OpenDeck(if forward { (c + 1) % n } else { (c + n - 1) % n });
        }
        MidiTarget::DeckSelect { deck } => {
            return if deck < comp.decks.len() { OpenDeck(deck) } else { Ignored };
        }
        MidiTarget::ClearAll => comp.clear_all(now),
        MidiTarget::EffectParam { effect, param } => {
            let Some(fx) = effect_mut(comp, effect, selected) else { return Ignored };
            // `param` is a channel index of the effect type.
            let Some(key) = fx.ty().and_then(|t| t.channels.get(param).map(|c| c.key.clone())) else {
                return Ignored;
            };
            let Some(p) = fx.param_mut(&key) else { return Ignored };
            ranged(&mut p.value, input);
        }
        MidiTarget::EffectMix { effect } => {
            let Some(fx) = effect_mut(comp, effect, selected) else { return Ignored };
            ranged(&mut fx.mix.value, input);
        }
        MidiTarget::EffectBypass { effect } => {
            let Some(fx) = effect_mut(comp, effect, selected) else { return Ignored };
            let mut bypassed = !fx.enabled;
            switch(&mut bypassed, input);
            fx.enabled = !bypassed;
        }
        MidiTarget::TempoTap => return TapTempo,
        MidiTarget::TempoResync => return ResyncTempo,
        MidiTarget::Crossfader => ranged(&mut comp.crossfader.position, input),
        MidiTarget::Tempo => {
            let (lo, hi) = BPM_RANGE;
            let mut v = (comp.bpm - lo) / (hi - lo);
            ranged(&mut v, input);
            comp.bpm = ((lo + v * (hi - lo)) * 10.0).round() / 10.0;
        }
        MidiTarget::LayerTransition { layer } => {
            let Some(l) = layer_of(layer) else { return Ignored };
            let t = &mut comp.layers[l].transition_secs;
            let mut v = *t / MAX_TRANSITION;
            ranged(&mut v, input);
            *t = (v * MAX_TRANSITION * 10.0).round() / 10.0;
        }
        MidiTarget::GroupOpacity { group } => {
            let Some(g) = comp.groups.get_mut(group) else { return Ignored };
            ranged(&mut g.opacity, input);
        }
        MidiTarget::GroupBypass { group } => {
            let Some(g) = comp.groups.get_mut(group) else { return Ignored };
            switch(&mut g.bypass, input);
        }
        MidiTarget::GroupSolo { group } => {
            let Some(g) = comp.groups.get_mut(group) else { return Ignored };
            switch(&mut g.solo, input);
        }
        MidiTarget::ClipSpeed { clip } => {
            let Some(c) = clip_mut(comp, clip, selected) else { return Ignored };
            let mut v = c.speed / MAX_CLIP_SPEED;
            ranged(&mut v, input);
            c.speed = (v * MAX_CLIP_SPEED * 100.0).round() / 100.0;
        }
        MidiTarget::ClipParam { clip, param } => {
            let Some(c) = clip_mut(comp, clip, selected) else { return Ignored };
            let generator = c.source.is_generator();
            match &mut c.source {
                crate::ClipSource::Isf { generator } => {
                    let Some(p) = channel_mut(generator, param) else { return Ignored };
                    ranged(&mut p.value, input);
                }
                _ if generator && param < crate::PARAM_COUNT => ranged(&mut c.params[param], input),
                _ => return Ignored,
            }
        }
        target => {
            let Some(fx) = target_effect_mut(comp, target, selected) else { return Ignored };
            match target {
                MidiTarget::LayerTransform { param, .. }
                | MidiTarget::ClipTransform { param, .. }
                | MidiTarget::ClipEffectParam { param, .. }
                | MidiTarget::GroupEffectParam { param, .. } => {
                    let Some(p) = channel_mut(fx, param) else { return Ignored };
                    ranged(&mut p.value, input);
                }
                MidiTarget::ClipEffectMix { .. } | MidiTarget::GroupEffectMix { .. } => {
                    ranged(&mut fx.mix.value, input)
                }
                _ => {
                    let mut bypassed = !fx.enabled;
                    switch(&mut bypassed, input);
                    fx.enabled = !bypassed;
                }
            }
        }
    }
    Changed
}

/// The clip a [`ClipRef`] names now.
pub fn clip_mut(comp: &mut Composition, clip: ClipRef, selected: usize) -> Option<&mut crate::Clip> {
    let (l, c) = clip.resolve(comp, selected)?;
    comp.clip_mut(l, c)
}

/// Channel `index` of an effect's type (the order its parameters are shown in).
fn channel_mut(fx: &mut crate::Effect, index: usize) -> Option<&mut crate::Param> {
    let key = fx.ty()?.channels.get(index)?.key.clone();
    fx.param_mut(&key)
}

/// The effect (or Transform) a clip, group or layer Transform target points at. `None` for
/// other targets and for effects that don't exist.
fn target_effect_mut(comp: &mut Composition, target: MidiTarget, selected: usize) -> Option<&mut crate::Effect> {
    match target {
        MidiTarget::LayerTransform { layer, .. } => Some(&mut comp.layers.get_mut(layer.resolve(selected))?.transform),
        MidiTarget::ClipTransform { clip, .. } => Some(&mut clip_mut(comp, clip, selected)?.transform),
        MidiTarget::ClipEffectParam { clip, effect, .. }
        | MidiTarget::ClipEffectMix { clip, effect }
        | MidiTarget::ClipEffectBypass { clip, effect } => clip_mut(comp, clip, selected)?.effects.get_mut(effect),
        MidiTarget::GroupEffectParam { group, effect, .. }
        | MidiTarget::GroupEffectMix { group, effect }
        | MidiTarget::GroupEffectBypass { group, effect } => comp.groups.get_mut(group)?.effects.get_mut(effect),
        _ => None,
    }
}

/// A target's current value, 0..1 the way a fader on it would sit: faders give their
/// value, switches 1 or 0, and a clip launch 1 while that clip plays. `None` when the
/// target doesn't exist in this composition, or has no value (triggers).
pub fn target_value(target: MidiTarget, comp: &Composition, selected: usize) -> Option<f32> {
    let layer = |r: LayerRef| comp.layers.get(r.resolve(selected));
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    let clip = |c: ClipRef| c.resolve(comp, selected).and_then(|(l, col)| comp.clip(l, col));
    let channel = |fx: &crate::Effect, i: usize| -> Option<f32> {
        let ty = fx.ty()?;
        let ch = ty.channels.get(i)?;
        Some(fx.param(&ch.key).map_or(ch.default, |p| p.value))
    };
    let effect = |e: EffectRef| match e.layer {
        None => comp.effects.get(e.index),
        Some(l) => layer(l)?.effects.get(e.index),
    };
    let clip_fx = |c: ClipRef, i: usize| clip(c)?.effects.get(i);
    let group_fx = |g: usize, i: usize| comp.groups.get(g)?.effects.get(i);
    Some(match target {
        MidiTarget::Master => comp.master,
        MidiTarget::Crossfader => comp.crossfader.position,
        MidiTarget::Tempo => ((comp.bpm - BPM_RANGE.0) / (BPM_RANGE.1 - BPM_RANGE.0)).clamp(0.0, 1.0),
        MidiTarget::LayerOpacity { layer: l } => layer(l)?.opacity,
        MidiTarget::LayerBypass { layer: l } => flag(layer(l)?.bypass),
        MidiTarget::LayerSolo { layer: l } => flag(layer(l)?.solo),
        MidiTarget::LayerTransition { layer: l } => (layer(l)?.transition_secs / MAX_TRANSITION).clamp(0.0, 1.0),
        MidiTarget::LayerTransform { layer: l, param } => channel(&layer(l)?.transform, param)?,
        MidiTarget::ClipLaunch { layer: l, column } => {
            comp.clip(l, column)?;
            flag(comp.layers.get(l)?.playing_column() == Some(column))
        }
        MidiTarget::EffectParam { effect: e, param } => channel(effect(e)?, param)?,
        MidiTarget::EffectMix { effect: e } => effect(e)?.mix.value,
        MidiTarget::EffectBypass { effect: e } => flag(!effect(e)?.enabled),
        MidiTarget::ClipSpeed { clip: c } => (clip(c)?.speed / MAX_CLIP_SPEED).clamp(0.0, 1.0),
        MidiTarget::ClipParam { clip: c, param } => {
            let c = clip(c)?;
            match &c.source {
                crate::ClipSource::Isf { generator } => channel(generator, param)?,
                s if s.is_generator() => *c.params.get(param)?,
                _ => return None,
            }
        }
        MidiTarget::ClipTransform { clip: c, param } => channel(&clip(c)?.transform, param)?,
        MidiTarget::ClipEffectParam { clip: c, effect: e, param } => channel(clip_fx(c, e)?, param)?,
        MidiTarget::ClipEffectMix { clip: c, effect: e } => clip_fx(c, e)?.mix.value,
        MidiTarget::ClipEffectBypass { clip: c, effect: e } => flag(!clip_fx(c, e)?.enabled),
        MidiTarget::GroupOpacity { group } => comp.groups.get(group)?.opacity,
        MidiTarget::GroupBypass { group } => flag(comp.groups.get(group)?.bypass),
        MidiTarget::GroupSolo { group } => flag(comp.groups.get(group)?.solo),
        MidiTarget::GroupEffectParam { group, effect: e, param } => channel(group_fx(group, e)?, param)?,
        MidiTarget::GroupEffectMix { group, effect: e } => group_fx(group, e)?.mix.value,
        MidiTarget::GroupEffectBypass { group, effect: e } => flag(!group_fx(group, e)?.enabled),
        _ => return None,
    })
}

fn effect_mut(comp: &mut Composition, effect: EffectRef, selected: usize) -> Option<&mut crate::Effect> {
    let chain = match effect.layer {
        None => &mut comp.effects,
        Some(layer) => &mut comp.layers.get_mut(layer.resolve(selected))?.effects,
    };
    chain.get_mut(effect.index)
}

/// The next (or previous) filled slot on a layer after the one playing, wrapping around.
fn step_clip(comp: &Composition, layer: usize, forward: bool) -> Option<usize> {
    let l = comp.layers.get(layer)?;
    let n = l.clips.len();
    let start = l.playing_column();
    (1..=n)
        .map(|step| match start {
            Some(s) if forward => (s + step) % n,
            Some(s) => (s + n * 2 - step) % n,
            None if forward => step - 1,
            None => n - step,
        })
        .find(|&c| l.clips[c].is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClipSource, Effect, GeneratorKind};

    fn note(n: u8) -> MidiControl {
        MidiControl { kind: MidiKind::Note, channel: 0, number: n }
    }
    fn cc(n: u8) -> MidiControl {
        MidiControl { kind: MidiKind::Cc, channel: 0, number: n }
    }

    fn comp() -> Composition {
        let mut c = Composition::new(64, 64, 2, 3);
        for col in [0, 2] {
            c.set_clip(0, col, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
        }
        c.layers[1].effects.push(Effect::new("blur"));
        c
    }

    #[test]
    fn parses_channel_messages() {
        assert_eq!(
            MidiMessage::parse(&[0x91, 60, 100]),
            Some(MidiMessage::NoteOn { channel: 1, note: 60, velocity: 100 })
        );
        assert_eq!(MidiMessage::parse(&[0x90, 60, 0]), Some(MidiMessage::NoteOff { channel: 0, note: 60 }));
        assert_eq!(MidiMessage::parse(&[0x8f, 60, 10]), Some(MidiMessage::NoteOff { channel: 15, note: 60 }));
        assert_eq!(
            MidiMessage::parse(&[0xb5, 7, 127]),
            Some(MidiMessage::ControlChange { channel: 5, controller: 7, value: 127 })
        );
        assert_eq!(MidiMessage::parse(&[0xf8]), None);
        assert_eq!(MidiMessage::parse(&[0xe0, 0, 64]), None);
    }

    #[test]
    fn fader_scales_into_the_mapped_range() {
        let mut m = MidiMapping::new(cc(7), MidiTarget::Master, MidiBehaviour::Fader);
        m.min = 0.2;
        m.max = 0.6;
        let map = MidiMap { mappings: vec![m], ..Default::default() };
        let actions = map.handle(MidiMessage::ControlChange { channel: 0, controller: 7, value: 127 });
        assert_eq!(actions.len(), 1);
        let MidiInput::Set(v) = actions[0].input else { panic!() };
        assert!((v - 0.6).abs() < 1e-6);
        // Another channel doesn't match.
        assert!(map.handle(MidiMessage::ControlChange { channel: 1, controller: 7, value: 127 }).is_empty());
    }

    #[test]
    fn buttons_trigger_on_press_only() {
        let map = MidiMap {
            mappings: vec![MidiMapping::new(
                note(36),
                MidiTarget::ClipLaunch { layer: 0, column: 2 },
                MidiBehaviour::Press,
            )],
            ..Default::default()
        };
        let mut c = comp();
        for a in map.handle(MidiMessage::NoteOn { channel: 0, note: 36, velocity: 90 }) {
            assert_eq!(apply_midi(&mut c, a, 1.0, 0), MidiEffect::Changed);
        }
        assert_eq!(c.layers[0].playing_column(), Some(2));
        // The release only matters to Piano clips.
        for a in map.handle(MidiMessage::NoteOff { channel: 0, note: 36 }) {
            assert_eq!(a.input, MidiInput::Release);
            apply_midi(&mut c, a, 1.5, 0);
        }
        assert_eq!(c.layers[0].playing_column(), Some(2));
    }

    #[test]
    fn piano_clips_play_while_the_note_is_held() {
        let map = MidiMap {
            mappings: vec![MidiMapping::new(
                note(36),
                MidiTarget::ClipLaunch { layer: 0, column: 2 },
                MidiBehaviour::Press,
            )],
            ..Default::default()
        };
        let mut c = comp();
        c.clip_mut(0, 2).unwrap().trigger = crate::TriggerStyle::Piano;
        for a in map.handle(MidiMessage::NoteOn { channel: 0, note: 36, velocity: 64 }) {
            apply_midi(&mut c, a, 1.0, 0);
        }
        let playing = c.layers[0].active.unwrap();
        assert!((playing.gain - 64.0 / 127.0).abs() < 1e-6);
        for a in map.handle(MidiMessage::NoteOff { channel: 0, note: 36 }) {
            apply_midi(&mut c, a, 2.0, 0);
        }
        assert_eq!(c.layers[0].playing_column(), None);
    }

    #[test]
    fn toggle_and_hold_switches() {
        let toggle =
            MidiMapping::new(note(1), MidiTarget::LayerBypass { layer: LayerRef::Index(1) }, MidiBehaviour::Toggle);
        let hold = MidiMapping::new(
            note(2),
            MidiTarget::EffectBypass { effect: EffectRef { layer: Some(LayerRef::Selected), index: 0 } },
            MidiBehaviour::Hold,
        );
        let map = MidiMap { mappings: vec![toggle, hold], ..Default::default() };
        let mut c = comp();
        let send = |c: &mut Composition, msg| {
            for a in map.handle(msg) {
                apply_midi(c, a, 0.0, 1);
            }
        };
        send(&mut c, MidiMessage::NoteOn { channel: 0, note: 1, velocity: 1 });
        send(&mut c, MidiMessage::NoteOff { channel: 0, note: 1 });
        assert!(c.layers[1].bypass);
        send(&mut c, MidiMessage::NoteOn { channel: 0, note: 1, velocity: 1 });
        assert!(!c.layers[1].bypass);

        send(&mut c, MidiMessage::NoteOn { channel: 0, note: 2, velocity: 1 });
        assert!(!c.layers[1].effects[0].enabled);
        send(&mut c, MidiMessage::NoteOff { channel: 0, note: 2 });
        assert!(c.layers[1].effects[0].enabled);
    }

    #[test]
    fn missing_targets_are_ignored() {
        let mut c = comp();
        let fx = EffectRef { layer: Some(LayerRef::Index(0)), index: 0 };
        let set = MidiInput::Set(1.0);
        for target in [
            MidiTarget::LayerOpacity { layer: LayerRef::Index(9) },
            MidiTarget::ClipLaunch { layer: 0, column: 1 },
            MidiTarget::EffectMix { effect: fx },
            // Blur has no second parameter.
            MidiTarget::EffectParam { effect: EffectRef { layer: Some(LayerRef::Index(1)), index: 0 }, param: 1 },
        ] {
            assert_eq!(
                apply_midi(&mut c, MidiAction { target, input: set }, 0.0, 0),
                MidiEffect::Ignored,
                "{target:?}"
            );
        }
    }

    #[test]
    fn next_clip_wraps_and_skips_empty_slots() {
        let mut c = comp();
        let next =
            MidiAction { target: MidiTarget::LayerNextClip { layer: LayerRef::Index(0) }, input: MidiInput::Trigger };
        apply_midi(&mut c, next, 0.0, 0);
        assert_eq!(c.layers[0].playing_column(), Some(0));
        apply_midi(&mut c, next, 0.1, 0);
        assert_eq!(c.layers[0].playing_column(), Some(2));
        apply_midi(&mut c, next, 0.2, 0);
        assert_eq!(c.layers[0].playing_column(), Some(0));
        let prev =
            MidiAction { target: MidiTarget::LayerPrevClip { layer: LayerRef::Index(0) }, input: MidiInput::Trigger };
        apply_midi(&mut c, prev, 0.3, 0);
        assert_eq!(c.layers[0].playing_column(), Some(2));
    }

    #[test]
    fn device_mappings_only_answer_their_device_while_it_is_connected() {
        let mut m = MidiMapping::new(cc(1), MidiTarget::Master, MidiBehaviour::Fader);
        m.device = Some("Circuit Tracks MIDI".into());
        let any = MidiMapping::new(cc(1), MidiTarget::ClearAll, MidiBehaviour::Press);
        let map = MidiMap { mappings: vec![m, any], ..Default::default() };
        let msg = MidiMessage::ControlChange { channel: 0, controller: 1, value: 127 };
        let ports = vec!["Circuit Tracks MIDI".to_owned(), "XONE:K2".to_owned()];
        assert_eq!(map.handle_from(msg, "Circuit Tracks MIDI", &ports).len(), 2);
        assert_eq!(map.handle_from(msg, "XONE:K2", &ports).len(), 1);
        // With the Circuit Tracks unplugged, anything can drive it.
        assert_eq!(map.handle_from(msg, "XONE:K2", &ports[1..]).len(), 2);
    }

    #[test]
    fn device_names_match_loosely() {
        assert!(same_device("Circuit Tracks:Circuit Tracks MIDI 1 24:0", "Circuit Tracks MIDI"));
        assert!(same_device("MIDI Mix", "midimix"));
        assert!(!same_device("APC40 mkII", "Circuit Tracks"));
        assert!(!same_device("", "Circuit Tracks"));
    }

    #[test]
    fn blend_fader_steps_through_modes() {
        let mut c = comp();
        let target = MidiTarget::LayerBlendFader { layer: LayerRef::Index(0) };
        apply_midi(&mut c, MidiAction { target, input: MidiInput::Set(1.0) }, 0.0, 0);
        assert_eq!(c.layers[0].blend, *BlendMode::ALL.last().unwrap());
        apply_midi(&mut c, MidiAction { target, input: MidiInput::Set(0.0) }, 0.0, 0);
        assert_eq!(c.layers[0].blend, BlendMode::ALL[0]);
    }

    #[test]
    fn pool_steps_wrap_and_map_from_the_buttons() {
        let mut c = comp();
        let n = c.colours.pools.len();
        let step = |forward| MidiAction { target: MidiTarget::PoolStep { forward }, input: MidiInput::Trigger };
        assert_eq!(apply_midi(&mut c, step(false), 0.0, 0), MidiEffect::Changed);
        assert_eq!(c.colours.active, n - 1);
        apply_midi(&mut c, step(true), 0.0, 0);
        assert_eq!(c.colours.active, 0);
        for (id, forward) in [("pool:next", true), ("pool:prev", false)] {
            let target = MidiTarget::PoolStep { forward };
            assert_eq!(target.ui_id().as_deref(), Some(id));
            assert_eq!(MidiTarget::from_ui_id(id), Some(target));
        }
    }

    #[test]
    fn deck_steps_wrap() {
        let mut c = comp();
        c.add_deck();
        c.switch_deck(0);
        let step = |forward| MidiAction { target: MidiTarget::DeckStep { forward }, input: MidiInput::Trigger };
        assert_eq!(apply_midi(&mut c, step(true), 0.0, 0), MidiEffect::OpenDeck(1));
        assert_eq!(apply_midi(&mut c, step(false), 0.0, 0), MidiEffect::OpenDeck(1));
        let select = |deck| MidiAction { target: MidiTarget::DeckSelect { deck }, input: MidiInput::Trigger };
        assert_eq!(apply_midi(&mut c, select(5), 0.0, 0), MidiEffect::Ignored);
    }

    #[test]
    fn tempo_fader_covers_resolume_range() {
        let mut c = comp();
        apply_midi(&mut c, MidiAction { target: MidiTarget::Tempo, input: MidiInput::Set(0.25) }, 0.0, 0);
        assert_eq!(c.bpm, 140.0);
    }

    #[test]
    fn map_round_trips_through_json() {
        let map = MidiMap {
            name: "Test".into(),
            device: Some("Circuit Tracks".into()),
            mappings: vec![MidiMapping::new(
                cc(80),
                MidiTarget::EffectParam { effect: EffectRef { layer: None, index: 0 }, param: 2 },
                MidiBehaviour::Fader,
            )],
            osc: Vec::new(),
            keys: vec![KeyMapping {
                key: "q".into(),
                target: MidiTarget::ClipSpeed { clip: ClipRef::Playing { layer: LayerRef::Selected } },
                behaviour: MidiBehaviour::Toggle,
                min: 0.0,
                max: 1.0,
            }],
        };
        let json = serde_json::to_string(&map).unwrap();
        assert_eq!(serde_json::from_str::<MidiMap>(&json).unwrap(), map);
    }

    #[test]
    fn learning_replaces_the_target_and_the_control() {
        let mut map = MidiMap::default();
        let opacity = MidiTarget::LayerOpacity { layer: LayerRef::Index(1) };
        let solo = MidiTarget::LayerSolo { layer: LayerRef::Index(1) };
        assert_eq!(map.learn(cc(21), Some("Circuit Tracks MIDI"), opacity).behaviour, MidiBehaviour::Fader);
        assert_eq!(map.device.as_deref(), Some("Circuit Tracks MIDI"));
        // Re-learning the target replaces its control.
        map.learn(cc(22), Some("Circuit Tracks MIDI"), opacity);
        assert_eq!(map.mappings.len(), 1);
        assert_eq!(map.mapping_for(opacity).unwrap().control, cc(22));
        // Moving the same control for another target takes it away from the first.
        assert_eq!(map.learn(cc(22), Some("Circuit Tracks MIDI"), solo).behaviour, MidiBehaviour::Toggle);
        assert!(map.mapping_for(opacity).is_none());
        // The same CC on another controller is a different control.
        map.learn(cc(22), Some("XONE:K2"), opacity);
        assert_eq!(map.mappings.len(), 2);
        assert!(map.forget(solo));
        assert!(!map.forget(solo));
        assert_eq!(map.mappings.len(), 1);
    }

    #[test]
    fn learned_pads_launch_and_learned_faders_move() {
        let mut c = comp();
        c.midi.learn(note(36), None, MidiTarget::ClipLaunch { layer: 0, column: 0 });
        c.midi.learn(cc(1), None, MidiTarget::Crossfader);
        let mut inverted = c.midi.learn(cc(2), None, MidiTarget::Master).clone();
        inverted.min = 1.0;
        inverted.max = 0.0;
        *c.midi.mapping_for_mut(MidiTarget::Master).unwrap() = inverted;
        for msg in [
            MidiMessage::ControlChange { channel: 0, controller: 1, value: 127 },
            MidiMessage::ControlChange { channel: 0, controller: 2, value: 127 },
            MidiMessage::NoteOn { channel: 0, note: 36, velocity: 100 },
        ] {
            for a in c.midi.handle(msg) {
                apply_midi(&mut c, a, 0.0, 0);
            }
        }
        assert_eq!(c.crossfader.position, 1.0);
        assert_eq!(c.master, 0.0);
        assert_eq!(c.layers[0].playing_column(), Some(0));
    }

    #[test]
    fn ui_ids_round_trip() {
        let fx = |layer| EffectRef { layer, index: 2 };
        for t in [
            MidiTarget::Master,
            MidiTarget::Crossfader,
            MidiTarget::TempoTap,
            MidiTarget::LayerOpacity { layer: LayerRef::Index(3) },
            MidiTarget::LayerBypass { layer: LayerRef::Index(0) },
            MidiTarget::LayerSolo { layer: LayerRef::Index(1) },
            MidiTarget::LayerClear { layer: LayerRef::Index(2) },
            MidiTarget::LayerCue { layer: LayerRef::Index(1), cue: 7 },
            MidiTarget::ClipLaunch { layer: 1, column: 4 },
            MidiTarget::ColumnLaunch { column: 5 },
            MidiTarget::EffectParam { effect: fx(None), param: 1 },
            MidiTarget::EffectParam { effect: fx(Some(LayerRef::Index(1))), param: 0 },
            MidiTarget::EffectMix { effect: fx(Some(LayerRef::Index(0))) },
            MidiTarget::EffectBypass { effect: fx(None) },
        ] {
            let id = t.ui_id().unwrap();
            assert_eq!(MidiTarget::from_ui_id(&id), Some(t), "{id}");
        }
        assert_eq!(MidiTarget::LayerOpacity { layer: LayerRef::Selected }.ui_id(), None);
        assert_eq!(MidiTarget::from_ui_id("cue:0:8"), None, "only 8 cues");
        assert_eq!(MidiTarget::from_ui_id("clip:1"), None);
        assert_eq!(MidiTarget::from_ui_id("nope"), None);
    }

    #[test]
    fn clip_targets_follow_the_slot_or_the_playing_clip() {
        let mut c = comp();
        c.clip_mut(0, 0).unwrap().effects.push(Effect::new("blur"));
        c.trigger(0, 2, 0.0);
        let set = |v| MidiInput::Set(v);
        let slot = ClipRef::Slot { layer: 0, column: 0 };
        let playing = ClipRef::Playing { layer: LayerRef::Selected };
        let act = |c: &mut Composition, target, input| apply_midi(c, MidiAction { target, input }, 0.0, 0);
        assert_eq!(act(&mut c, MidiTarget::ClipSpeed { clip: playing }, set(0.5)), MidiEffect::Changed);
        assert_eq!(c.clip(0, 2).unwrap().speed, MAX_CLIP_SPEED / 2.0);
        act(&mut c, MidiTarget::ClipParam { clip: slot, param: 1 }, set(0.25));
        assert_eq!(c.clip(0, 0).unwrap().params[1], 0.25);
        act(&mut c, MidiTarget::ClipEffectMix { clip: slot, effect: 0 }, set(0.3));
        assert_eq!(c.clip(0, 0).unwrap().effects[0].mix.value, 0.3);
        act(&mut c, MidiTarget::ClipEffectBypass { clip: slot, effect: 0 }, MidiInput::Toggle { min: 0.0, max: 1.0 });
        assert!(!c.clip(0, 0).unwrap().effects[0].enabled);
        act(&mut c, MidiTarget::ClipTransform { clip: slot, param: 2 }, set(0.4));
        assert_eq!(target_value(MidiTarget::ClipTransform { clip: slot, param: 2 }, &c, 0), Some(0.4));
        // No effect there, or nothing playing on layer 2.
        assert_eq!(act(&mut c, MidiTarget::ClipEffectMix { clip: slot, effect: 3 }, set(1.0)), MidiEffect::Ignored);
        let none = ClipRef::Playing { layer: LayerRef::Index(1) };
        assert_eq!(act(&mut c, MidiTarget::ClipSpeed { clip: none }, set(1.0)), MidiEffect::Ignored);
        assert_eq!(target_value(MidiTarget::ClipSpeed { clip: none }, &c, 0), None);
    }

    #[test]
    fn group_and_transform_targets() {
        let mut c = comp();
        c.groups.push(crate::LayerGroup::new("G"));
        c.groups[0].effects.push(Effect::new("blur"));
        let act = |c: &mut Composition, target, input| apply_midi(c, MidiAction { target, input }, 0.0, 1);
        act(&mut c, MidiTarget::GroupOpacity { group: 0 }, MidiInput::Set(0.2));
        act(&mut c, MidiTarget::GroupSolo { group: 0 }, MidiInput::Toggle { min: 0.0, max: 1.0 });
        act(&mut c, MidiTarget::GroupEffectMix { group: 0, effect: 0 }, MidiInput::Set(0.6));
        act(&mut c, MidiTarget::LayerTransition { layer: LayerRef::Selected }, MidiInput::Set(0.5));
        act(&mut c, MidiTarget::LayerTransform { layer: LayerRef::Index(0), param: 0 }, MidiInput::Set(0.7));
        assert_eq!(c.groups[0].opacity, 0.2);
        assert!(c.groups[0].solo);
        assert_eq!(c.groups[0].effects[0].mix.value, 0.6);
        assert_eq!(c.layers[1].transition_secs, MAX_TRANSITION / 2.0);
        let tf = MidiTarget::LayerTransform { layer: LayerRef::Index(0), param: 0 };
        assert!((target_value(tf, &c, 0).unwrap() - 0.7).abs() < 1e-6);
        assert_eq!(
            apply_midi(
                &mut c,
                MidiAction { target: MidiTarget::GroupBypass { group: 5 }, input: MidiInput::Trigger },
                0.0,
                0
            ),
            MidiEffect::Ignored
        );
        let t = MidiTarget::GroupSolo { group: 2 };
        assert_eq!(MidiTarget::from_ui_id(&t.ui_id().unwrap()), Some(t));
    }

    #[test]
    fn keys_toggle_hold_and_launch() {
        let mut map = MidiMap::default();
        map.learn_key("q", MidiTarget::ClipLaunch { layer: 0, column: 2 });
        let bypass = MidiTarget::LayerBypass { layer: LayerRef::Index(1) };
        map.learn_key(" ", bypass);
        map.key_mapping_for_mut(bypass).unwrap().behaviour = MidiBehaviour::Hold;
        let mut c = comp();
        let press = |c: &mut Composition, map: &MidiMap, key: &str, down: bool| {
            for a in map.handle_key(key, down) {
                apply_midi(c, a, 0.0, 0);
            }
        };
        press(&mut c, &map, "q", true);
        assert_eq!(c.layers[0].playing_column(), Some(2));
        press(&mut c, &map, " ", true);
        assert!(c.layers[1].bypass);
        press(&mut c, &map, " ", false);
        assert!(!c.layers[1].bypass);
        // Shift+Q is another key, and re-learning a key moves it.
        assert!(map.handle_key("Q", true).is_empty());
        map.learn_key("q", MidiTarget::Master);
        assert_eq!(map.keys.len(), 2);
        assert_eq!(map.key_mapping_for(MidiTarget::Master).unwrap().behaviour, MidiBehaviour::Toggle);
        assert!(map.has_key("q") && !map.is_empty());
        assert!(map.forget_key(MidiTarget::Master) && !map.has_key("q"));
        assert_eq!(key_label("q"), "Q");
        assert_eq!(key_label("Q"), "⇧Q");
        assert_eq!(key_label("\u{F702}"), "←");
        assert!(is_mappable_key("q") && is_mappable_key(" ") && is_mappable_key("\u{F704}"));
        assert!(
            !is_mappable_key("\u{1b}")
                && !is_mappable_key("\u{7f}")
                && !is_mappable_key("\u{10}")
                && !is_mappable_key("ab")
        );
    }
}
