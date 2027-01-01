//! The picture pool: scratch pictures leased while a frame is recorded.
//!
//! Effect chains, overlays and generators that need somewhere to draw ask for a picture of
//! the size they work at and hand it back once the pass that reads it is recorded. Passes
//! run in the order they were recorded, so a picture can be leased again straight away.
//! Pictures that must outlive the frame (feedback buffers, routes, thumbnails, the output)
//! are owned by whoever needs them, not leased.

use crate::Target;

/// Frames a picture may sit unused before the pool lets go of it.
const KEEP_FRAMES: u64 = 120;

#[derive(Default)]
pub(crate) struct Pool {
    /// Free pictures, with the frame each was last leased in.
    free: Vec<(Target, u64)>,
    leased: Vec<Target>,
    frame: u64,
}

impl Pool {
    /// A picture of this size and format that no pass recorded from now on writes, until it
    /// is released or the frame ends.
    pub fn lease(&mut self, device: &wgpu::Device, width: u32, height: u32, format: wgpu::TextureFormat) -> Target {
        let fits = |t: &Target| (t.width, t.height, t.format) == (width, height, format);
        let target = match self.free.iter().position(|(t, _)| fits(t)) {
            Some(i) => self.free.swap_remove(i).0,
            None => Target::new(device, "pool", width, height, format),
        };
        self.leased.push(target.clone());
        target
    }

    /// Hands a leased picture back. Pictures that aren't the pool's are left alone, so a
    /// caller can release whatever picture it ended up with.
    pub fn release(&mut self, target: &Target) {
        if let Some(i) = self.leased.iter().position(|t| t.id == target.id) {
            let t = self.leased.swap_remove(i);
            self.free.push((t, self.frame));
        }
    }

    /// Takes back everything still leased and drops pictures nobody has asked for in a while.
    pub fn end_frame(&mut self) {
        let frame = self.frame;
        self.free.extend(self.leased.drain(..).map(|t| (t, frame)));
        self.frame += 1;
        self.free.retain(|(_, used)| frame - used < KEEP_FRAMES);
    }

    /// Sizes of the pictures the pool holds.
    #[cfg(test)]
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        self.free
            .iter()
            .map(|(t, _)| (t.width, t.height))
            .chain(self.leased.iter().map(|t| (t.width, t.height)))
            .collect()
    }

    /// Pictures the pool holds, leased or free.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.free.len() + self.leased.len()
    }
}
