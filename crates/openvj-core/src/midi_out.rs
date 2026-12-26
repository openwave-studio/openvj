//! MIDI feedback: what openVJ sends back to controllers so their lights, LED rings and motor
//! faders show the composition's state, the way Resolume does. Also the built-in mapping for
//! the DJ TechTools MIDI Fighter Twister, whose knob colours and brightness follow openVJ too.
//!
//! This module is pure data. The app opens the MIDI outputs, asks [`feedback`] for the
//! messages each controller should have, and sends the ones that changed.

use crate::{
    ClipRef, Composition, EffectRef, LayerRef, MidiBehaviour, MidiControl, MidiKind, MidiMap, MidiMapping, MidiTarget,
    same_device, target_value,
};

/// One message for a controller: a note on (velocity) or a CC (value) on a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Feedback {
    pub control: MidiControl,
    pub value: u8,
}

impl Feedback {
    /// The raw MIDI bytes.
    pub fn bytes(self) -> [u8; 3] {
        let status = match self.control.kind {
            MidiKind::Note => 0x90,
            MidiKind::Cc => 0xb0,
        };
        [status | (self.control.channel & 0x0f), self.control.number & 0x7f, self.value & 0x7f]
    }
}

/// Velocities a clip pad gets: no clip, a clip that isn't playing, the clip playing.
pub const CLIP_EMPTY: u8 = 0;
pub const CLIP_LOADED: u8 = 1;
pub const CLIP_PLAYING: u8 = 127;

/// What the controller on port `port` should show, one message per mapped control. Mappings
/// made for another connected controller are left out, like their input. Controls whose
/// target has no state (column launch, tap, clear) get nothing.
pub fn feedback(map: &MidiMap, comp: &Composition, selected: usize, port: &str, connected: &[String]) -> Vec<Feedback> {
    let for_port = |m: &MidiMapping| match &m.device {
        Some(d) if connected.iter().any(|p| same_device(p, d)) => same_device(port, d),
        _ => true,
    };
    let twister = is_twister(port);
    let mut out: Vec<Feedback> = Vec::new();
    for m in map.mappings.iter().filter(|m| for_port(m)) {
        // A Twister's switches share their CC numbers with the knob colours: those are set
        // by `twister_lights` below instead.
        if twister && m.control.channel == TWISTER_SWITCH_CH {
            continue;
        }
        let Some(value) = mapping_value(m, comp, selected) else { continue };
        // The first mapping of a control wins when several share it.
        if !out.iter().any(|f| f.control == m.control) {
            out.push(Feedback { control: m.control, value });
        }
    }
    if twister {
        out.extend(twister_lights(map, comp, selected, &for_port));
    }
    out
}

/// The 0..127 value one mapping's control should show.
fn mapping_value(m: &MidiMapping, comp: &Composition, selected: usize) -> Option<u8> {
    let to_midi = |v: f32| (v.clamp(0.0, 1.0) * 127.0).round() as u8;
    if let MidiTarget::ClipLaunch { .. } = m.target {
        return Some(match target_value(m.target, comp, selected) {
            None => CLIP_EMPTY,
            Some(v) if v >= 0.5 => CLIP_PLAYING,
            Some(_) => CLIP_LOADED,
        });
    }
    if !(m.target.is_ranged() || m.target.is_switch()) {
        return None;
    }
    // A missing target (an empty effect slot) shows as off.
    let v = target_value(m.target, comp, selected).unwrap_or(0.0);
    let (lo, hi) = (m.min, m.max);
    let on = if hi >= lo { v >= (lo + hi) / 2.0 } else { v <= (lo + hi) / 2.0 };
    Some(match m.behaviour {
        MidiBehaviour::Fader if m.target.is_ranged() && m.control.kind == MidiKind::Cc => {
            if (hi - lo).abs() < 1e-6 {
                if on { 127 } else { 0 }
            } else {
                to_midi((v - lo) / (hi - lo))
            }
        }
        _ if on => 127,
        _ => 0,
    })
}

// ------------------------------------------------------------------ MIDI Fighter Twister

/// The name the Twister's MIDI port has ("Midi Fighter Twister" on macOS).
pub const TWISTER_NAME: &str = "Midi Fighter Twister";
/// Channels (0-based) the Twister uses: knobs and their LED rings, the push switches and
/// the knob colour, and the colour's animation and brightness.
pub const TWISTER_KNOB_CH: u8 = 0;
pub const TWISTER_SWITCH_CH: u8 = 1;
pub const TWISTER_ANIM_CH: u8 = 2;
/// Brightness values on the animation channel (17 = off .. 47 = full).
const BRIGHT_OFF: u8 = 17;
const BRIGHT_DIM: u8 = 24;
const BRIGHT_FULL: u8 = 47;

pub fn is_twister(port: &str) -> bool {
    same_device(port, TWISTER_NAME) || same_device(port, "MIDI Fighter Twister")
}

/// The Twister's colour value (1..126 around the hue wheel, starting at blue) for a hue in
/// degrees.
pub fn twister_hue(degrees: f32) -> u8 {
    let from_blue = (240.0 - degrees).rem_euclid(360.0);
    (from_blue / 360.0 * 126.0).round() as u8 % 126 + 1
}

/// Knob colours by kind of target: layers and mixes cyan, effects magenta, the clip amber,
/// the composition green.
fn colour_of(target: MidiTarget) -> u8 {
    use MidiTarget::*;
    let hue = match target {
        EffectParam { .. } | EffectBypass { .. } | GroupEffectParam { .. } | GroupEffectBypass { .. } => 300.0,
        ClipEffectParam { .. } | ClipEffectBypass { .. } => 300.0,
        ClipSpeed { .. } | ClipParam { .. } | ClipTransform { .. } => 40.0,
        Master | Crossfader | Tempo | TempoTap | ClearAll => 120.0,
        _ => 180.0,
    };
    twister_hue(hue)
}

/// Colour and brightness for every Twister knob that has a mapping: the knob's colour shows
/// what kind of thing it drives, full brightness when it's live, dim when its push switch has
/// it bypassed, and off when the target doesn't exist (an empty effect slot, no clip).
fn twister_lights(
    map: &MidiMap,
    comp: &Composition,
    selected: usize,
    for_port: &dyn Fn(&MidiMapping) -> bool,
) -> Vec<Feedback> {
    let mut out = Vec::new();
    let knob = |ch: u8, n: u8| MidiControl { kind: MidiKind::Cc, channel: ch, number: n };
    for n in 0..64u8 {
        let find = |ch: u8| map.mappings.iter().find(|m| m.control == knob(ch, n) && for_port(m));
        let (turn, push) = (find(TWISTER_KNOB_CH), find(TWISTER_SWITCH_CH));
        let Some(main) = turn.or(push) else { continue };
        let exists = target_value(main.target, comp, selected).is_some();
        let bypassed = push
            .filter(|p| p.target.is_switch())
            .and_then(|p| target_value(p.target, comp, selected))
            .is_some_and(|v| v >= 0.5);
        let brightness = match (exists, bypassed) {
            (false, _) => BRIGHT_OFF,
            (true, true) => BRIGHT_DIM,
            (true, false) => BRIGHT_FULL,
        };
        out.push(Feedback { control: knob(TWISTER_SWITCH_CH, n), value: colour_of(main.target) });
        out.push(Feedback { control: knob(TWISTER_ANIM_CH, n), value: brightness });
    }
    out
}

/// The built-in Twister mapping, one Twister bank each (knobs 1-16 are bank 1):
///
/// 1. Mix: rows 1-2 layer 1-8 opacity (push: bypass); row 3 composition effect 1-4 mix (push:
///    bypass); row 4 master, crossfader, the selected layer's transition (push: tap tempo),
///    group 1 opacity (push: bypass).
/// 2. Layer FX: the selected layer's effects 1-4, one per row: parameters 1-3, then mix
///    (push: bypass).
/// 3. Clip, the clip playing on the selected layer: row 1 generator parameters 1-4; row 2
///    Transform scale, position X, position Y, rotation; row 3 speed and clip effect 1-3 mix
///    (push: bypass); row 4 clip effect 1 parameters 1-4.
/// 4. Clip FX: that clip's effects 1-4, one per row, like bank 2.
///
/// Every mapping is tied to `device`, the Twister's port name.
pub fn twister_map(device: &str) -> Vec<MidiMapping> {
    use MidiTarget::*;
    let sel = LayerRef::Selected;
    let clip = ClipRef::Playing { layer: sel };
    let layer_fx = |index| EffectRef { layer: Some(sel), index };
    let comp_fx = |index| EffectRef { layer: None, index };
    // Transform channels: position X 0, position Y 1, scale 2, rotation Z 7.
    const TRANSFORM: [usize; 4] = [2, 0, 1, 7];

    let mut knobs: Vec<(u8, MidiTarget, Option<MidiTarget>)> = Vec::new();
    let mut put = |n: usize, turn: MidiTarget, push: Option<MidiTarget>| knobs.push((n as u8, turn, push));
    // Bank 1: mix.
    for l in 0..8 {
        let layer = LayerRef::Index(l);
        put(l, LayerOpacity { layer }, Some(LayerBypass { layer }));
    }
    for i in 0..4 {
        put(8 + i, EffectMix { effect: comp_fx(i) }, Some(EffectBypass { effect: comp_fx(i) }));
    }
    put(12, Master, None);
    put(13, Crossfader, None);
    put(14, LayerTransition { layer: sel }, Some(TempoTap));
    put(15, GroupOpacity { group: 0 }, Some(GroupBypass { group: 0 }));
    // Bank 2: the selected layer's effects.
    for e in 0..4 {
        let base = 16 + e * 4;
        for p in 0..3 {
            put(base + p, EffectParam { effect: layer_fx(e), param: p }, None);
        }
        put(base + 3, EffectMix { effect: layer_fx(e) }, Some(EffectBypass { effect: layer_fx(e) }));
    }
    // Bank 3: the playing clip.
    for (p, channel) in TRANSFORM.into_iter().enumerate() {
        put(32 + p, ClipParam { clip, param: p }, None);
        put(36 + p, ClipTransform { clip, param: channel }, None);
        put(44 + p, ClipEffectParam { clip, effect: 0, param: p }, None);
    }
    put(40, ClipSpeed { clip }, None);
    for e in 0..3 {
        put(41 + e, ClipEffectMix { clip, effect: e }, Some(ClipEffectBypass { clip, effect: e }));
    }
    // Bank 4: the playing clip's effects.
    for e in 0..4 {
        let base = 48 + e * 4;
        for p in 0..3 {
            put(base + p, ClipEffectParam { clip, effect: e, param: p }, None);
        }
        put(base + 3, ClipEffectMix { clip, effect: e }, Some(ClipEffectBypass { clip, effect: e }));
    }

    let mut out = Vec::new();
    for (n, turn, push) in knobs {
        let mut m = MidiMapping::new(
            MidiControl { kind: MidiKind::Cc, channel: TWISTER_KNOB_CH, number: n },
            turn,
            MidiBehaviour::Fader,
        );
        m.device = Some(device.to_owned());
        out.push(m);
        if let Some(push) = push {
            let control = MidiControl { kind: MidiKind::Cc, channel: TWISTER_SWITCH_CH, number: n };
            let mut m = MidiMapping::new(control, push, push.default_behaviour(control));
            m.device = Some(device.to_owned());
            out.push(m);
        }
    }
    out
}

/// True if any mapping is made for this Twister (so plugging it in shouldn't add the
/// built-in one again).
pub fn has_twister_mappings(map: &MidiMap) -> bool {
    map.mappings.iter().any(|m| m.device.as_deref().is_some_and(is_twister))
}

/// Adds the built-in Twister mapping for the Twister on `port`, replacing every mapping made
/// for a Twister before. Returns how many mappings were added.
pub fn load_twister(map: &mut MidiMap, port: &str) -> usize {
    map.mappings.retain(|m| !m.device.as_deref().is_some_and(is_twister));
    let added = twister_map(port);
    let n = added.len();
    map.mappings.extend(added);
    if map.name.is_empty() {
        map.name = "MIDI Fighter Twister".into();
    }
    if map.device.is_none() {
        map.device = Some(port.to_owned());
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClipSource, Effect, GeneratorKind, MidiMessage, apply_midi};

    fn cc(ch: u8, n: u8) -> MidiControl {
        MidiControl { kind: MidiKind::Cc, channel: ch, number: n }
    }

    fn comp() -> Composition {
        let mut c = Composition::new(64, 64, 2, 3);
        c.set_clip(0, 0, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
        c.set_clip(0, 1, ClipSource::Generator { kind: GeneratorKind::ALL[0] });
        c
    }

    #[test]
    fn faders_send_their_value_in_the_mapped_range() {
        let mut c = comp();
        c.layers[0].opacity = 0.5;
        let mut m =
            MidiMapping::new(cc(0, 3), MidiTarget::LayerOpacity { layer: LayerRef::Index(0) }, MidiBehaviour::Fader);
        let map = MidiMap { mappings: vec![m.clone()], ..Default::default() };
        assert_eq!(feedback(&map, &c, 0, "X", &[]), vec![Feedback { control: cc(0, 3), value: 64 }]);
        // Inverted range: 50% sits in the middle too; 0% is at the top.
        m.min = 1.0;
        m.max = 0.0;
        c.layers[0].opacity = 0.0;
        let map = MidiMap { mappings: vec![m], ..Default::default() };
        assert_eq!(feedback(&map, &c, 0, "X", &[])[0].value, 127);
    }

    #[test]
    fn clip_pads_show_empty_loaded_and_playing() {
        let mut c = comp();
        c.trigger(0, 1, 0.0);
        let pad = |col| {
            MidiMapping::new(
                MidiControl { kind: MidiKind::Note, channel: 0, number: col as u8 },
                MidiTarget::ClipLaunch { layer: 0, column: col },
                MidiBehaviour::Press,
            )
        };
        let map = MidiMap { mappings: (0..3).map(pad).collect(), ..Default::default() };
        let values: Vec<u8> = feedback(&map, &c, 0, "X", &[]).iter().map(|f| f.value).collect();
        assert_eq!(values, vec![CLIP_LOADED, CLIP_PLAYING, CLIP_EMPTY]);
        assert_eq!(Feedback { control: map.mappings[1].control, value: 127 }.bytes(), [0x90, 1, 127]);
    }

    #[test]
    fn switches_send_on_or_off_and_triggers_nothing() {
        let mut c = comp();
        c.layers[1].bypass = true;
        let map = MidiMap {
            mappings: vec![
                MidiMapping::new(
                    cc(0, 1),
                    MidiTarget::LayerBypass { layer: LayerRef::Index(1) },
                    MidiBehaviour::Toggle,
                ),
                MidiMapping::new(cc(0, 2), MidiTarget::ClearAll, MidiBehaviour::Press),
            ],
            ..Default::default()
        };
        assert_eq!(feedback(&map, &c, 0, "X", &[]), vec![Feedback { control: cc(0, 1), value: 127 }]);
    }

    #[test]
    fn other_controllers_mappings_are_not_sent() {
        let mut m = MidiMapping::new(cc(0, 1), MidiTarget::Master, MidiBehaviour::Fader);
        m.device = Some("APC40".into());
        let map = MidiMap { mappings: vec![m], ..Default::default() };
        let connected = vec!["APC40 mkII".to_owned(), "Circuit Tracks MIDI".to_owned()];
        assert!(feedback(&map, &comp(), 0, "Circuit Tracks MIDI", &connected).is_empty());
        assert_eq!(feedback(&map, &comp(), 0, "APC40 mkII", &connected).len(), 1);
    }

    #[test]
    fn twister_hues() {
        assert_eq!(twister_hue(240.0), 1); // blue
        assert_eq!(twister_hue(60.0), 64); // yellow, as the Twister guide says
        assert_eq!(twister_hue(180.0), 22); // cyan
    }

    #[test]
    fn twister_map_covers_four_banks_and_drives_the_playing_clip() {
        let map = twister_map(TWISTER_NAME);
        let knobs: Vec<u8> =
            map.iter().filter(|m| m.control.channel == TWISTER_KNOB_CH).map(|m| m.control.number).collect();
        assert_eq!(knobs.len(), 64);
        assert!((0..64).all(|n| knobs.contains(&n)));

        let mut c = comp();
        c.trigger(0, 1, 0.0);
        let mut midi = MidiMap::default();
        assert_eq!(load_twister(&mut midi, TWISTER_NAME), map.len());
        assert!(has_twister_mappings(&midi));
        // Bank 3, knob 9: the speed of the clip playing on the selected layer.
        let msg = MidiMessage::ControlChange { channel: 0, controller: 40, value: 127 };
        for a in midi.handle_from(msg, TWISTER_NAME, &[TWISTER_NAME.to_owned()]) {
            apply_midi(&mut c, a, 0.0, 0);
        }
        assert_eq!(c.clip(0, 1).unwrap().speed, crate::MAX_CLIP_SPEED);
        assert_eq!(c.clip(0, 0).unwrap().speed, 1.0);
        // Loading again replaces rather than doubles.
        load_twister(&mut midi, TWISTER_NAME);
        assert_eq!(midi.mappings.len(), map.len());
    }

    #[test]
    fn twister_knobs_light_by_kind_and_dim_without_a_target() {
        let mut c = comp();
        c.layers[0].effects.push(Effect::new("blur"));
        c.layers[0].bypass = true;
        let midi = MidiMap { mappings: twister_map(TWISTER_NAME), ..Default::default() };
        let out = feedback(&midi, &c, 0, TWISTER_NAME, &[TWISTER_NAME.to_owned()]);
        let get = |ch, n| out.iter().find(|f| f.control == cc(ch, n)).map(|f| f.value);
        // Layer 1 opacity: cyan, dimmed because layer 1 is bypassed. Layer 2: full.
        assert_eq!(get(TWISTER_SWITCH_CH, 0), Some(twister_hue(180.0)));
        assert_eq!(get(TWISTER_ANIM_CH, 0), Some(BRIGHT_DIM));
        assert_eq!(get(TWISTER_ANIM_CH, 1), Some(BRIGHT_FULL));
        // Layer 3 doesn't exist.
        assert_eq!(get(TWISTER_ANIM_CH, 2), Some(BRIGHT_OFF));
        // Bank 2: effect 1 exists (magenta, lit), effect 2 doesn't.
        assert_eq!(get(TWISTER_SWITCH_CH, 16), Some(twister_hue(300.0)));
        assert_eq!(get(TWISTER_ANIM_CH, 16), Some(BRIGHT_FULL));
        assert_eq!(get(TWISTER_ANIM_CH, 20), Some(BRIGHT_OFF));
        // Switch mappings don't also send 0/127 on the colour channel.
        assert_eq!(out.iter().filter(|f| f.control == cc(TWISTER_SWITCH_CH, 0)).count(), 1);
    }
}
