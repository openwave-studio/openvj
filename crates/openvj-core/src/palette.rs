//! Colour pools: small weighted palettes that sources pick their colours from, after HYPE
//! Processing's HColorPool. A composition holds several and one of them is active.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Fewest and most colours a pool can hold.
pub const POOL_MIN_COLOURS: usize = 2;
pub const POOL_MAX_COLOURS: usize = 8;
/// Largest weight of a colour. The smallest is 1.
pub const POOL_MAX_WEIGHT: u8 = 10;

/// One colour of a pool. Saved as `{"colour": "#rrggbb", "weight": n}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PoolColour {
    /// sRGB, each 0..1.
    #[serde(rename = "colour", serialize_with = "to_hex", deserialize_with = "from_hex")]
    pub rgb: [f32; 3],
    /// How often the colour is picked, against the other colours' weights.
    #[serde(default = "one")]
    pub weight: u8,
}

fn one() -> u8 {
    1
}

impl PoolColour {
    pub fn new(hex: u32, weight: u8) -> Self {
        let c = |shift: u32| ((hex >> shift) & 0xff) as f32 / 255.0;
        Self { rgb: [c(16), c(8), c(0)], weight: weight.clamp(1, POOL_MAX_WEIGHT) }
    }

    /// As `#rrggbb`.
    pub fn hex(&self) -> String {
        let [r, g, b] = self.rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// Hue, saturation and value, each 0..1.
    pub fn hsv(&self) -> [f32; 3] {
        let [r, g, b] = self.rgb;
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        let h = if d <= f32::EPSILON {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } / 6.0;
        [h, if max <= f32::EPSILON { 0.0 } else { d / max }, max]
    }

    pub fn set_hsv(&mut self, [h, s, v]: [f32; 3]) {
        let f = |n: f32| {
            let k = (n + h.rem_euclid(1.0) * 6.0).rem_euclid(6.0);
            v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
        };
        self.rgb = [f(5.0), f(3.0), f(1.0)];
    }
}

fn to_hex<S: Serializer>(rgb: &[f32; 3], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&PoolColour { rgb: *rgb, weight: 1 }.hex())
}

fn from_hex<'de, D: Deserializer<'de>>(d: D) -> Result<[f32; 3], D::Error> {
    let text = String::deserialize(d)?;
    let digits = text.trim_start_matches('#');
    match u32::from_str_radix(digits, 16) {
        Ok(hex) if digits.len() == 6 => Ok(PoolColour::new(hex, 1).rgb),
        _ => Err(serde::de::Error::custom(format!("not a #rrggbb colour: {text}"))),
    }
}

/// A named, weighted list of [`POOL_MIN_COLOURS`] to [`POOL_MAX_COLOURS`] colours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColourPool {
    pub name: String,
    pub colours: Vec<PoolColour>,
}

impl ColourPool {
    pub fn new(name: &str, colours: &[(u32, u8)]) -> Self {
        let mut pool =
            Self { name: name.into(), colours: colours.iter().map(|(c, w)| PoolColour::new(*c, *w)).collect() };
        pool.repair();
        pool
    }

    /// Brings a loaded or edited pool back inside its limits.
    fn repair(&mut self) {
        self.colours.truncate(POOL_MAX_COLOURS);
        while self.colours.len() < POOL_MIN_COLOURS {
            self.colours.push(PoolColour::new(if self.colours.is_empty() { 0x000000 } else { 0xffffff }, 1));
        }
        for c in &mut self.colours {
            c.weight = c.weight.clamp(1, POOL_MAX_WEIGHT);
        }
    }

    fn total_weight(&self) -> u32 {
        self.colours.iter().map(|c| c.weight as u32).sum()
    }

    /// Index of the colour at `u` (0..1) along the pool, where each colour takes a stretch
    /// as long as its weight. A source that keeps one `u` per shape keeps its colour.
    pub fn index_at(&self, u: f32) -> usize {
        let mut left = u.clamp(0.0, 0.999_999) * self.total_weight() as f32;
        for (i, c) in self.colours.iter().enumerate() {
            left -= c.weight as f32;
            if left < 0.0 {
                return i;
            }
        }
        self.colours.len() - 1
    }

    /// The colour for shape `index`: a repeatable weighted pick. `seed` varies the picks
    /// between two sources that read the same pool.
    pub fn pick(&self, index: u32, seed: u32) -> [f32; 3] {
        self.colours[self.index_at(unit_hash(index, seed))].rgb
    }

    /// The pool as a strip of `len` RGBA pixels, each colour as wide as its weight, for a
    /// shader to look colours up in with the same `u` as [`ColourPool::index_at`].
    pub fn strip(&self, len: usize) -> Vec<[u8; 4]> {
        (0..len)
            .map(|i| {
                let [r, g, b] = self.colours[self.index_at((i as f32 + 0.5) / len as f32)].rgb;
                [(r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8, 255]
            })
            .collect()
    }

    /// Adds a copy of colour `after` next to it. False when the pool is full.
    pub fn add_colour(&mut self, after: usize) -> bool {
        if self.colours.len() >= POOL_MAX_COLOURS || after >= self.colours.len() {
            return false;
        }
        self.colours.insert(after + 1, self.colours[after]);
        true
    }

    /// Removes a colour. False when the pool is at its smallest.
    pub fn remove_colour(&mut self, index: usize) -> bool {
        if self.colours.len() <= POOL_MIN_COLOURS || index >= self.colours.len() {
            return false;
        }
        self.colours.remove(index);
        true
    }

    /// A pool of the dominant colours of a picture (RGBA8 pixels; scale the picture down
    /// first, a few thousand pixels are plenty), each weighted by how much of the picture
    /// it covers. Transparent pixels are left out. A median cut, split at the middle value.
    pub fn from_pixels(name: &str, rgba: &[u8], max_colours: usize) -> Self {
        let pixels: Vec<[u8; 3]> =
            rgba.as_chunks::<4>().0.iter().filter(|p| p[3] >= 128).map(|p| [p[0], p[1], p[2]]).collect();
        let max_colours = max_colours.clamp(POOL_MIN_COLOURS, POOL_MAX_COLOURS);
        let mut boxes = vec![pixels];
        while boxes.len() < max_colours {
            // Split the box with the widest spread of any channel (and the most pixels), half
            // way along that channel, so a flat area of the picture stays in one box.
            let widest = boxes
                .iter()
                .enumerate()
                .filter(|(_, b)| b.len() > 1)
                .map(|(i, b)| (i, spread(b)))
                .filter(|(_, (range, _))| *range > 12)
                .max_by_key(|(i, (range, _))| (*range as usize) * boxes[*i].len().min(1 << 20));
            let Some((i, (_, channel))) = widest else { break };
            let b = boxes.swap_remove(i);
            let (lo, hi) = b.iter().fold((255u8, 0u8), |(lo, hi), p| (lo.min(p[channel]), hi.max(p[channel])));
            let middle = lo + (hi - lo) / 2;
            let (lower, upper) = b.into_iter().partition(|p| p[channel] <= middle);
            boxes.push(lower);
            boxes.push(upper);
        }
        // Mean colour and size of each box. Boxes that came out nearly the same colour (a
        // gradient cut in two) are joined.
        let mut found: Vec<([f32; 3], usize)> = Vec::new();
        for b in boxes.iter().filter(|b| !b.is_empty()) {
            let sum = b.iter().fold([0u64; 3], |s, p| [s[0] + p[0] as u64, s[1] + p[1] as u64, s[2] + p[2] as u64]);
            let mean = sum.map(|s| s as f32 / b.len() as f32);
            let near = |c: &[f32; 3]| (0..3).all(|ch| (c[ch] - mean[ch]).abs() < 20.0);
            match found.iter_mut().find(|(c, _)| near(c)) {
                Some((c, n)) => {
                    let total = (*n + b.len()) as f32;
                    *c = [0, 1, 2].map(|ch| (c[ch] * *n as f32 + mean[ch] * b.len() as f32) / total);
                    *n += b.len();
                }
                None => found.push((mean, b.len())),
            }
        }
        found.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let largest = found.first().map_or(1, |f| f.1) as f32;
        let colours = found
            .iter()
            .map(|(c, n)| {
                let weight = (*n as f32 / largest * POOL_MAX_WEIGHT as f32).round() as u8;
                PoolColour { rgb: c.map(|v| v / 255.0), weight: weight.clamp(1, POOL_MAX_WEIGHT) }
            })
            .collect();
        let mut pool = Self { name: name.into(), colours };
        pool.repair();
        pool
    }
}

/// The widest channel range in a box of pixels, and which channel has it.
fn spread(pixels: &[[u8; 3]]) -> (u8, usize) {
    (0..3)
        .map(|ch| {
            let (lo, hi) = pixels.iter().fold((255u8, 0u8), |(lo, hi), p| (lo.min(p[ch]), hi.max(p[ch])));
            (hi - lo, ch)
        })
        .max()
        .unwrap()
}

/// A repeatable value in 0..1 for a shape index and seed. `shapes.wgsl` uses the same hash
/// (PCG), so the CPU and the GPU agree on each shape's colour.
pub fn unit_hash(index: u32, seed: u32) -> f32 {
    let mut x = index.wrapping_mul(747_796_405).wrapping_add(seed.wrapping_mul(2_891_336_453)).wrapping_add(1);
    x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277_803_737);
    x = (x >> 22) ^ x;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// A composition's colour pools and which one is active.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColourPools {
    pub pools: Vec<ColourPool>,
    /// Index into `pools` of the pool that sources following "the active pool" read.
    pub active: usize,
}

impl Default for ColourPools {
    /// The pools openVJ ships. Compositions saved before pools existed get them too.
    fn default() -> Self {
        let pools = vec![
            ColourPool::new("Night cyan", &[(0x151329, 5), (0x4fe6da, 3), (0xffffff, 1), (0x2b6cf6, 2)]),
            ColourPool::new("Mono", &[(0x000000, 4), (0xffffff, 3), (0x808080, 1)]),
            ColourPool::new("Sunset", &[(0x2d1b4e, 3), (0xf9433e, 3), (0xff9f1c, 2), (0xffe66d, 1), (0xc81d77, 2)]),
            ColourPool::new("Neon", &[(0x0b0b12, 4), (0xff2bd6, 2), (0x00f5ff, 2), (0xb6ff00, 1), (0x7a2bff, 2)]),
            ColourPool::new("Fire", &[(0x120500, 3), (0x8b1a00, 2), (0xff4a00, 3), (0xffb300, 2), (0xfff3c4, 1)]),
            ColourPool::new("Forest", &[(0x0c1f17, 4), (0x1f6f50, 3), (0x7fd28a, 2), (0xe8f5c8, 1)]),
            ColourPool::new("Pastel", &[(0xfde2e4, 2), (0xbee1e6, 2), (0xdfe7fd, 2), (0xfad2e1, 2), (0xcddafd, 2)]),
        ];
        Self { pools, active: 0 }
    }
}

impl<'de> Deserialize<'de> for ColourPools {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(default)]
            pools: Vec<ColourPool>,
            #[serde(default)]
            active: usize,
        }
        let Repr { mut pools, active } = Repr::deserialize(d)?;
        if pools.is_empty() {
            return Ok(Self::default());
        }
        pools.iter_mut().for_each(ColourPool::repair);
        let active = active.min(pools.len() - 1);
        Ok(Self { pools, active })
    }
}

impl ColourPools {
    /// The active pool. There is always one.
    pub fn active(&self) -> &ColourPool {
        &self.pools[self.active.min(self.pools.len() - 1)]
    }

    pub fn active_mut(&mut self) -> &mut ColourPool {
        let i = self.active.min(self.pools.len() - 1);
        &mut self.pools[i]
    }

    /// Finds a pool by name, for sources fixed to one pool. Falls back to the active pool
    /// when the name is gone.
    pub fn named(&self, name: &str) -> &ColourPool {
        self.pools.iter().find(|p| p.name == name).unwrap_or_else(|| self.active())
    }

    pub fn set_active(&mut self, index: usize) {
        self.active = index.min(self.pools.len() - 1);
    }

    /// Makes the next (`delta` 1) or previous (−1) pool active, wrapping around.
    pub fn step(&mut self, delta: i32) {
        self.active = (self.active as i64 + delta as i64).rem_euclid(self.pools.len() as i64) as usize;
    }

    /// Adds a pool after the active one and makes it active, with a name no other pool has.
    pub fn insert(&mut self, mut pool: ColourPool) {
        pool.repair();
        pool.name = self.free_name(&pool.name);
        let at = (self.active + 1).min(self.pools.len());
        self.pools.insert(at, pool);
        self.active = at;
    }

    /// Copies the active pool and makes the copy active.
    pub fn duplicate_active(&mut self) {
        self.insert(self.active().clone());
    }

    /// Removes the active pool. False when it is the only one.
    pub fn remove_active(&mut self) -> bool {
        if self.pools.len() <= 1 {
            return false;
        }
        self.pools.remove(self.active.min(self.pools.len() - 1));
        self.active = self.active.min(self.pools.len() - 1);
        true
    }

    /// Renames the active pool, keeping names unique. Empty names are refused.
    pub fn rename_active(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() || name == self.active().name {
            return;
        }
        let name = self.free_name(name);
        self.active_mut().name = name;
    }

    fn free_name(&self, wanted: &str) -> String {
        let taken = |n: &str| self.pools.iter().any(|p| p.name == n);
        if !taken(wanted) {
            return wanted.to_owned();
        }
        let base = wanted.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_follow_the_weights_and_stay_put() {
        let pool = ColourPool::new("t", &[(0x000000, 6), (0x00ffff, 1)]);
        let cyan = (0..7000).filter(|i| pool.pick(*i, 3)[1] > 0.5).count();
        assert!((850..1150).contains(&cyan), "about one in seven is cyan: {cyan}");
        assert_eq!(pool.pick(42, 3), pool.pick(42, 3));
        assert!((0..64).any(|i| pool.pick(i, 3) != pool.pick(i, 4)), "seeds differ");
        // The strip gives the same answer as a pick for the same u.
        let strip = pool.strip(256);
        assert_eq!(strip.iter().filter(|p| p[1] > 128).count(), 256 / 7 + 1);
        assert_eq!(strip[0], [0, 0, 0, 255]);
        assert_eq!(strip[255], [0, 255, 255, 255]);
        assert_eq!(pool.index_at(1.0), 1);
    }

    #[test]
    fn limits_hold() {
        let mut pool = ColourPool::new("t", &[(0xff0000, 200)]);
        assert_eq!(pool.colours.len(), POOL_MIN_COLOURS);
        assert_eq!(pool.colours[0].weight, POOL_MAX_WEIGHT);
        assert!(!pool.remove_colour(0));
        while pool.add_colour(0) {}
        assert_eq!(pool.colours.len(), POOL_MAX_COLOURS);
        assert!(pool.remove_colour(7));
    }

    #[test]
    fn hex_and_hsv_round_trip() {
        let mut c = PoolColour::new(0x4fe6da, 2);
        assert_eq!(c.hex(), "#4fe6da");
        let hsv = c.hsv();
        c.set_hsv(hsv);
        assert_eq!(c.hex(), "#4fe6da");
        c.set_hsv([0.0, 1.0, 1.0]);
        assert_eq!(c.hex(), "#ff0000");
        c.set_hsv([2.0 / 3.0, 1.0, 0.5]);
        assert_eq!(c.hex(), "#000080");
        assert_eq!(PoolColour::new(0x808080, 1).hsv()[1], 0.0);
    }

    #[test]
    fn saves_and_loads() {
        let mut pools = ColourPools::default();
        assert_eq!(pools.active().name, "Night cyan");
        pools.step(-1);
        assert_eq!(pools.active().name, "Pastel");
        pools.duplicate_active();
        assert_eq!(pools.active().name, "Pastel 2");
        pools.rename_active("Mono");
        assert_eq!(pools.active().name, "Mono 2");
        pools.active_mut().colours[0] = PoolColour::new(0x123456, 9);
        let json = serde_json::to_string(&pools).unwrap();
        assert!(json.contains(r##"{"colour":"#123456","weight":9}"##), "{json}");
        assert_eq!(serde_json::from_str::<ColourPools>(&json).unwrap(), pools);
        // Broken files are repaired, not refused.
        let odd: ColourPools = serde_json::from_str(
            r##"{"pools":[{"name":"x","colours":[{"colour":"#ff0000","weight":0}]}],"active":9}"##,
        )
        .unwrap();
        assert_eq!((odd.active, odd.pools[0].colours.len(), odd.pools[0].colours[0].weight), (0, 2, 1));
        assert_eq!(serde_json::from_str::<ColourPools>("{}").unwrap(), ColourPools::default());
        assert!(serde_json::from_str::<PoolColour>(r#"{"colour":"red"}"#).is_err());
        assert!(pools.remove_active());
        assert_eq!(pools.named("gone").name, pools.active().name);
        assert_eq!(pools.named("Fire").name, "Fire");
    }

    #[test]
    fn pool_from_a_poster() {
        // Mostly black, with some red and a little white.
        let mut rgba = Vec::new();
        for i in 0..1000 {
            let p: [u8; 4] = match i {
                0..700 => [4, 4, 6, 255],
                700..920 => [220, 20, 30, 255],
                920..980 => [250, 250, 250, 255],
                _ => [0, 255, 0, 0],
            };
            rgba.extend_from_slice(&p);
        }
        let pool = ColourPool::from_pixels("Poster", &rgba, 8);
        assert_eq!(pool.colours.len(), 3, "{pool:?}");
        assert_eq!(pool.colours[0].hex(), "#040406");
        assert_eq!(pool.colours[0].weight, POOL_MAX_WEIGHT);
        assert_eq!(pool.colours[1].hex(), "#dc141e");
        assert_eq!(pool.colours[1].weight, 3);
        assert_eq!(pool.colours[2].hex(), "#fafafa");
        assert_eq!(pool.colours[2].weight, 1);
        // Nothing to go on: still a valid pool.
        assert_eq!(ColourPool::from_pixels("Empty", &[], 8).colours.len(), POOL_MIN_COLOURS);
    }
}
