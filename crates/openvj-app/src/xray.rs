//! Face tracking for the X-Ray effect: hands the pictures of clips that have an X-Ray
//! effect on screen to the tracker thread (`openvj-track`), and the heads it finds to the
//! renderer. Nothing runs while no X-Ray effect is on screen.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use openvj_core::xray::{HeadFit, XRAY_ID};
use openvj_core::{ClipId, ClipSource, Composition, Effect};
use openvj_media::Frame;
use openvj_render::Engine;
use openvj_track::Tracker;

/// A still image's way to a head: it is tracked twice (the second look starts from the
/// first one's landmarks and sits better), then the head is kept.
enum Still {
    Loading,
    Tracking { frame: Frame, looks_left: u32 },
    Done(Option<HeadFit>),
}

pub struct XrayTracking {
    /// Started with the first X-Ray effect.
    tracker: Option<Tracker>,
    /// Clips whose picture is tracked this frame.
    wanted: HashSet<ClipId>,
    stills: HashMap<ClipId, Still>,
    loaded_tx: Sender<(ClipId, Option<Frame>)>,
    loaded_rx: Receiver<(ClipId, Option<Frame>)>,
    error_reported: bool,
}

impl Default for XrayTracking {
    fn default() -> Self {
        let (loaded_tx, loaded_rx) = mpsc::channel();
        Self {
            tracker: None,
            wanted: HashSet::new(),
            stills: HashMap::new(),
            loaded_tx,
            loaded_rx,
            error_reported: false,
        }
    }
}

fn has_xray(chain: &[Effect]) -> bool {
    chain.iter().any(|fx| fx.enabled && fx.kind == XRAY_ID)
}

/// The clips on screen (or selected) with an X-Ray effect on them or on their layer, and
/// the file of those that are still images.
pub fn tracked_clips(comp: &Composition, selected: Option<ClipId>) -> HashMap<ClipId, Option<PathBuf>> {
    let mut out = HashMap::new();
    let live: HashSet<ClipId> = comp.live_clip_ids().into_iter().collect();
    for layer in &comp.layers {
        let on_layer = has_xray(&layer.effects);
        for clip in layer.clips.iter().flatten().chain(&layer.held) {
            let shown = live.contains(&clip.id);
            if (shown && (on_layer || has_xray(&clip.effects)))
                || (selected == Some(clip.id) && has_xray(&clip.effects))
            {
                let still = match &clip.source {
                    ClipSource::Image { path } => Some(path.clone()),
                    _ => None,
                };
                out.insert(clip.id, still);
            }
        }
    }
    out
}

impl XrayTracking {
    /// Once a frame, before pictures are uploaded: works out which clips are tracked and
    /// tells the renderer where their heads are. Returns a message the first time
    /// tracking can't run.
    pub fn update(&mut self, comp: &Composition, selected: Option<ClipId>, engine: &mut Engine) -> Option<String> {
        let clips = tracked_clips(comp, selected);
        let before = std::mem::replace(&mut self.wanted, clips.keys().copied().collect());
        for id in before.difference(&self.wanted) {
            engine.set_head(*id, None);
        }
        self.stills.retain(|id, _| self.wanted.contains(id));
        if self.wanted.is_empty() {
            if let Some(t) = &self.tracker {
                t.retain(|_| false);
            }
            return None;
        }
        let tracker = self.tracker.get_or_insert_with(Tracker::start);
        if let Some(e) = tracker.error() {
            let first = !std::mem::replace(&mut self.error_reported, true);
            return first.then(|| format!("X-Ray can't track faces: {e}"));
        }
        let wanted = &self.wanted;
        tracker.retain(|key| wanted.contains(&ClipId(key)));

        while let Ok((id, frame)) = self.loaded_rx.try_recv() {
            if let Some(still) = self.stills.get_mut(&id) {
                *still = match frame {
                    Some(frame) => Still::Tracking { frame, looks_left: 2 },
                    None => Still::Done(None),
                };
            }
        }
        for (id, path) in clips {
            let Some(path) = path else {
                engine.set_head(id, tracker.head(id.0));
                continue;
            };
            let still = self.stills.entry(id).or_insert_with(|| {
                let tx = self.loaded_tx.clone();
                let max = (comp.width, comp.height);
                std::thread::spawn(move || {
                    let _ = tx.send((id, openvj_media::load_image(&path, max.0, max.1).ok()));
                });
                Still::Loading
            });
            if let Still::Tracking { frame, looks_left } = still
                && tracker.wants(id.0)
            {
                if *looks_left == 0 {
                    *still = Still::Done(tracker.head(id.0));
                } else {
                    tracker.submit(id.0, &frame.rgba, frame.width, frame.height);
                    *looks_left -= 1;
                }
            }
            if let Still::Done(head) = still {
                engine.set_head(id, *head);
            }
        }
        None
    }

    /// A clip's new picture, as it is uploaded to the renderer. Copied for the tracker
    /// only when the clip is tracked and the tracker is ready for it.
    pub fn picture(&self, id: ClipId, width: u32, height: u32, rgba: &[u8]) {
        if let Some(tracker) = &self.tracker
            && self.wanted.contains(&id)
            && !self.stills.contains_key(&id)
            && tracker.wants(id.0)
        {
            tracker.submit(id.0, rgba, width, height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clips_on_screen_with_xray_are_tracked() {
        let mut comp = Composition::new(64, 36, 2, 2);
        let cam = comp.set_clip(0, 0, ClipSource::Video { path: "a.mov".into() }).unwrap();
        let photo = comp.set_clip(1, 0, ClipSource::Image { path: "face.png".into() }).unwrap();
        let other = comp.set_clip(1, 1, ClipSource::Image { path: "b.png".into() }).unwrap();
        assert!(tracked_clips(&comp, None).is_empty());

        comp.layers[0].clips[0].as_mut().unwrap().effects.push(Effect::new(XRAY_ID));
        assert!(tracked_clips(&comp, None).is_empty(), "not playing yet");
        assert_eq!(tracked_clips(&comp, Some(cam)).keys().copied().collect::<Vec<_>>(), [cam], "selected: previewed");
        comp.trigger(0, 0, 0.0);
        assert_eq!(tracked_clips(&comp, None).get(&cam), Some(&None));

        // On a layer, X-Ray follows whichever clip the layer shows; stills name their file.
        comp.layers[1].effects.push(Effect::new(XRAY_ID));
        comp.trigger(1, 0, 0.0);
        let tracked = tracked_clips(&comp, None);
        assert_eq!(tracked.get(&photo), Some(&Some(PathBuf::from("face.png"))));
        assert!(!tracked.contains_key(&other));

        // A bypassed effect tracks nothing.
        comp.layers[1].effects[0].enabled = false;
        assert!(!tracked_clips(&comp, None).contains_key(&photo));
    }
}
