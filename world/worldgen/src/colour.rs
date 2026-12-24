// worldgen::colour - ground-colour.js and art-style.js: the clay-diorama palette and the ground colouring (grass tones,
// ground cover, biome blends, relief tones, lake shores). Colours are linear [r, g, b] in 0..1, like the vertex colours of the
// game (hexRGB). The sRGB curve's power 2.4 is computed by Newton iteration (no libm), so palette values agree with
// JavaScript to ~1e-15. Not ported: dirt/ruin tiles (a distance-to-road dirt fade stands in), woodland moss, rivers, swamp pools,
// the sea coast.

use crate::biome::Weights;
use crate::hash::Seed;
use crate::noise::{clamp01, smooth, vnoise2};

pub type Rgb = [f64; 3];

// c ** 2.4 for c in (0, 1].
pub fn pow24(c: f64) -> f64 {
    if c <= 0.0 {
        return 0.0;
    }
    let mut y = c.sqrt().sqrt(); // first guess of c ** 0.2
    for _k in 0..14 {
        let y2 = y * y;
        y = (4.0 * y + c / (y2 * y2)) / 5.0;
    }
    c * c * y * y
}

fn linear(c: f64) -> f64 {
    if c <= 0.04045 {
        return c / 12.92;
    }
    pow24((c + 0.055) / 1.055)
}

// '#rrggbb' as linear [r, g, b] (hexRGB of ground-colour.js).
pub fn hex_rgb(n: u32) -> Rgb {
    [linear(((n >> 16) & 255) as f64 / 255.0), linear(((n >> 8) & 255) as f64 / 255.0), linear((n & 255) as f64 / 255.0)]
}

pub fn mix3(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

// The PALETTE of art-style.js that the world uses (hex values as in the game).
pub const GRASS: [u32; 3] = [0x729f5c, 0x84ab6b, 0x9db980];
pub const RELIEF_SLOPE: u32 = 0xada58d;
pub const RELIEF_TOP: u32 = 0xc3bd89;
pub const RELIEF_HOLLOW: u32 = 0x567d50;
pub const DIRT: u32 = 0xb9a788;
pub const RUIN: u32 = 0xb3ad9e;
pub const DEAD_GRASS: u32 = 0xd0c067;
pub const LUSH: u32 = 0x5f8f4c;
pub const BARE_SOIL: u32 = 0xa89470;
pub const LEAF_LITTER: [u32; 2] = [0xb98d55, 0x9a7040];
pub const ASPHALT: u32 = 0x707481;
pub const ASPHALT_PATCH: u32 = 0x616470;
pub const KERB: u32 = 0xc5c3be;
pub const DASH: u32 = 0xf8f5e8;
pub const SIDEWALK: u32 = 0xdcd9d0;
pub const GRAVEL: u32 = 0xb8ad92;
pub const WALLS: [u32; 4] = [0xf6f1e6, 0xe8f0ec, 0xf3e4d6, 0xe6e9f2];
pub const ROOFS: [u32; 4] = [0xbd7767, 0x648496, 0x8f9a7c, 0xa58a72];
pub const PLINTH: u32 = 0x9f9a8f;
pub const DOOR: u32 = 0x8f5f3f;
pub const GLASS: u32 = 0xbedbe6;
pub const CANOPY: [u32; 3] = [0x418d60, 0x56aa6d, 0x8abf85];
pub const LEAF: [u32; 2] = [0x67a965, 0x90ba78];
pub const AUTUMN: [u32; 2] = [0xc78f5e, 0xdbaf74];
pub const TRUNK: u32 = 0x815e46;
pub const ROCK: u32 = 0xaaa59c;
pub const MOSS: u32 = 0x7d9a5a;
pub const WATER_SHALLOW: u32 = 0x8ecdd6;
pub const WATER_DEEP: u32 = 0x5f9cc4;
pub const DESERT_SAND: [u32; 3] = [0xd2b57c, 0xe0c690, 0xecd9a8];
pub const OCHRE: u32 = 0xc68f56;
pub const SAGUARO: u32 = 0x6f9a58;
pub const DRY_BUSH: u32 = 0xb59a62;
pub const BLEACHED: u32 = 0xe3dccb;
pub const SWAMP_GROUND: [u32; 3] = [0x4d5a34, 0x58673a, 0x66763f];
pub const SWAMP_MUD: u32 = 0x4a4a2c;
pub const SWAMP_POOL: u32 = 0x3d6468;
pub const CYPRESS_TRUNK: u32 = 0x6b5a44;
pub const CYPRESS_LEAF: [u32; 2] = [0x4c7a46, 0x5f8f52];
pub const COAST_SAND: [u32; 3] = [0xe6d6a4, 0xefe2b6, 0xf5ebc8];
pub const COAST_WET: u32 = 0xc9b98a;
pub const MOUNTAIN_ROCK: u32 = 0x8d867a; // bare rock on steep ground (the mountain layer)
pub const MOUNTAIN_HIGH: u32 = 0xb7b2aa; // paler rock high up
pub const MOUNTAIN_SNOW: u32 = 0xf2f5f9;
pub const SKY: u32 = 0xdfe9ff; // hemisphere sky of LIGHT
pub const SUN: u32 = 0xfff4e2;

// The decoded colours the ground colouring reads.
#[derive(Clone, Copy)]
pub struct Look {
    pub tones: [Rgb; 3],
    pub slope: Rgb,
    pub top: Rgb,
    pub hollow: Rgb,
    pub dirt: Rgb,
    pub cover_dry: Rgb,
    pub cover_lush: Rgb,
    pub cover_soil: Rgb,
    pub litter: [Rgb; 2],
    pub sand: [Rgb; 3],
    pub ochre: Rgb,
    pub swamp: [Rgb; 3],
    pub mud: Rgb,
    pub beach: [Rgb; 3],
    pub wet: Rgb,
    pub mrock: Rgb, // the mountain layer's tones: rock, high rock, snow
    pub mhigh: Rgb,
    pub msnow: Rgb,
}

impl Look {
    pub fn new() -> Look {
        Look {
            tones: [hex_rgb(GRASS[0]), hex_rgb(GRASS[1]), hex_rgb(GRASS[2])],
            slope: hex_rgb(RELIEF_SLOPE),
            top: hex_rgb(RELIEF_TOP),
            hollow: hex_rgb(RELIEF_HOLLOW),
            dirt: hex_rgb(DIRT),
            cover_dry: hex_rgb(DEAD_GRASS),
            cover_lush: hex_rgb(LUSH),
            cover_soil: hex_rgb(BARE_SOIL),
            litter: [hex_rgb(LEAF_LITTER[0]), hex_rgb(LEAF_LITTER[1])],
            sand: [hex_rgb(DESERT_SAND[0]), hex_rgb(DESERT_SAND[1]), hex_rgb(DESERT_SAND[2])],
            ochre: hex_rgb(OCHRE),
            swamp: [hex_rgb(SWAMP_GROUND[0]), hex_rgb(SWAMP_GROUND[1]), hex_rgb(SWAMP_GROUND[2])],
            mud: hex_rgb(SWAMP_MUD),
            beach: [hex_rgb(COAST_SAND[0]), hex_rgb(COAST_SAND[1]), hex_rgb(COAST_SAND[2])],
            wet: hex_rgb(COAST_WET),
            mrock: hex_rgb(MOUNTAIN_ROCK),
            mhigh: hex_rgb(MOUNTAIN_HIGH),
            msnow: hex_rgb(MOUNTAIN_SNOW),
        }
    }
}

// seedNumber(seed) % 997 etc.: the seed hash offsets the noise.
pub fn seed_number(seed: &Seed) -> u32 {
    seed.sh
}

// grassTone(seed, x, y): position along the three grass tones, 0 (dark) to 2 (light).
pub fn grass_tone(seed: &Seed, x: f64, y: f64) -> f64 {
    let o = (seed_number(seed) % 997) as f64;
    let n = vnoise2(x / 300.0 + 9.0 + o, y / 300.0 + 4.0 + o * 0.37, 1) * 0.65 + vnoise2(x / 95.0 + o, y / 95.0 - o, 2) * 0.35;
    (((n - 0.25) / 0.5).max(0.0).min(1.0)) * 2.0
}

// grassColour(seed, x, y, tones)
pub fn grass_colour(seed: &Seed, x: f64, y: f64, tones: &[Rgb; 3]) -> Rgb {
    let t = grass_tone(seed, x, y);
    let i = t.floor().min(1.0);
    let k = i as usize;
    mix3(tones[k], tones[k + 1], t - i)
}

// reliefColour(colour, height, slope, look): hollow / top tones by height, slope tone by steepness.
pub fn relief_colour(c: Rgb, height: f64, slope: f64, look: &Look, height_scale: f64) -> Rgb {
    if height == 0.0 {
        return c;
    }
    let exposure = (height.abs() / 8.0).min(1.0);
    let elevation = (height / height_scale).max(0.0).min(1.0);
    let tone = if height < 0.0 { look.hollow } else { mix3(look.hollow, look.top, elevation) };
    let c2 = mix3(c, tone, 0.24 * exposure);
    mix3(c2, look.slope, (slope * 2.1).min(0.42) * exposure)
}

// Where snow settles: from `line` on, moved up and down by the slow noise (`ragged`) and the quick one (`grit`), white `fade` higher; on
// ground steeper than `steep` it thins out, and STEEP_FADE steeper a tenth of it is left. far.frag has the same numbers.
#[derive(Clone, Copy)]
pub struct Snow {
    pub line: f64,
    pub ragged: f64,
    pub grit: f64,
    pub fade: f64,
    pub steep: f64,
}

const STEEP_FADE: f64 = 0.4;

// The endless land's mountains go up to 1300 m and are white from about 500 m. An island's highest summits stand 430 to 650 m above the
// sea and are steep to the top: there the snow begins at about 250 m and lies on steeper ground, so that every island has white tops.
pub fn snow_of(seed: &Seed) -> Snow {
    if seed.island > 0 {
        return Snow { line: 8500.0, ragged: 2600.0, grit: 700.0, fade: 2200.0, steep: 0.75 };
    }
    Snow { line: 17000.0, ragged: 5200.0, grit: 900.0, fade: 3200.0, steep: 0.46 }
}

// What of it the far map's colours hold: none of an island's, whose line is too ragged for them. far.frag lays it, by the numbers above.
pub fn far_snow_of(seed: &Seed) -> Snow {
    let mut s = snow_of(seed);
    if seed.island > 0 {
        s.line = 1.0e9;
    }
    s
}

// How much of the ground is under it, 0 to 1; the arguments are mountain_colour's.
pub fn snow_cover(s: &Snow, height: f64, slope: f64, jitter: f64, fine: f64) -> f64 {
    let line = s.line + (jitter - 0.5) * s.ragged + (fine - 0.5) * s.grit;
    smooth(clamp01((height - line) / s.fade)) * (1.0 - smooth(clamp01((slope - s.steep) / STEEP_FADE)) * 0.9)
}

// The mountain layer's tint over relief_colour: one rule for the chunks and for the far map. Heights in game units (100 / 3 a metre),
// `slope` a ratio over a fixed baseline (relief::slope_at), `jitter` slow noise in [0, 1) (a few hundred units), `fine` quicker noise in
// [0, 1) (the far map, whose texels are too big for it, passes 0.5). From the bottom: the green gives way to rock at a ragged tree line
// (about 125 m; scatter.rs has no trees above 190 m), rock shows on steep ground whatever the height and over most of the ground high up,
// in bands (strata) of two tones that get paler with height, and snow settles above a noisy line except where it is steep (snow_of).
pub fn mountain_colour(c: Rgb, height: f64, slope: f64, jitter: f64, fine: f64, look: &Look, snow: &Snow) -> Rgb {
    let u = height / 380.0 + jitter * 5.0 + fine * 0.6;
    mountain_banded(c, height, slope, jitter, fine, smooth(((u - u.floor()) * 2.0 - 1.0).abs()), look, snow)
}

// The same with the place in the strata given, 0 dark to 1 pale. The far map passes the mean, 0.5: a band is 11 m of height, less than a texel of
// it, so what a texel's middle happens to hit is noise; far.frag draws the bands.
pub fn mountain_banded(c: Rgb, height: f64, slope: f64, jitter: f64, fine: f64, band: f64, look: &Look, snow: &Snow) -> Rgb {
    let tree = 4200.0 + (jitter - 0.5) * 2400.0;
    let alpine = smooth(clamp01((height - tree) / 5000.0));
    let steep = smooth(clamp01((slope - 0.26) / 0.36));
    let high = smooth(clamp01((height - 6000.0) / 14000.0));
    let dark = mix3(look.mrock, [look.mrock[0] * 0.72, look.mrock[1] * 0.70, look.mrock[2] * 0.68], 0.8);
    let pale = mix3(look.mrock, look.mhigh, high);
    let rock = mix3(mix3(dark, look.mrock, high * 0.5), pale, band * 0.8 + 0.1);
    let w = (alpine * 0.6).max(steep * 0.95);
    let mut out = mix3(c, rock, w);
    let cover = snow_cover(snow, height, slope, jitter, fine);
    if cover > 0.0 {
        out = mix3(out, look.msnow, cover);
    }
    out
}

fn cover_share(n: f64, at: f64, max: f64) -> f64 {
    if n <= at {
        return 0.0;
    }
    ((n - at) / (1.0 - at) * 2.2).min(1.0) * max
}

// coverColour(seed, x, y, c, look): dry straw, lush lawn, leaf litter and bare soil patches over the grass.
pub fn cover_colour(seed: &Seed, x: f64, y: f64, c0: Rgb, look: &Look) -> Rgb {
    let o = (seed_number(seed) % 991) as f64;
    let mut c = c0;
    // [scale, threshold, max mix] of lush, dry, litter, soil
    let lush = cover_share(vnoise2(x / 260.0 + o * 0.71 + 4.0, y / 260.0 - o * 0.43 - 4.0, 34), 0.55, 0.45);
    if lush > 0.0 {
        c = mix3(c, look.cover_lush, lush);
    }
    let dry = cover_share(vnoise2(x / 420.0 + o * 0.71 + 1.0, y / 420.0 - o * 0.43 - 1.0, 31), 0.6, 0.5);
    if dry > 0.0 {
        c = mix3(c, look.cover_dry, dry);
    }
    let litter = cover_share(vnoise2(x / 150.0 + o * 0.71 + 2.0, y / 150.0 - o * 0.43 - 2.0, 32), 0.7, 0.5);
    if litter > 0.0 {
        c = mix3(c, mix3(look.litter[0], look.litter[1], vnoise2(x / 60.0 + 5.0, y / 60.0 - 3.0, 34)), litter);
    }
    let soil = cover_share(vnoise2(x / 200.0 + o * 0.71 + 3.0, y / 200.0 - o * 0.43 - 3.0, 33), 0.68, 0.6);
    if soil > 0.0 {
        c = mix3(c, look.cover_soil, soil);
    }
    c
}

// landColour: cover over the grass, the three biome grounds blended by weight, dirt toward roads.
pub fn land_colour(seed: &Seed, x: f64, y: f64, w: Weights, dirt: f64, look: &Look) -> Rgb {
    let base = cover_colour(seed, x, y, grass_colour(seed, x, y, &look.tones), look);
    let mut c = base;
    let wd = w.desert;
    let ws = w.swamp;
    if wd > 0.0 || ws > 0.0 {
        let patch = if wd > 0.0 { vnoise2(x / 500.0 + 3.0, y / 500.0 - 7.0, 5) } else { 0.0 };
        let sand = if wd > 0.0 { mix3(grass_colour(seed, x, y, &look.sand), look.ochre, (patch - 0.55).max(0.0) * 1.6) } else { c };
        let olive = if ws > 0.0 { grass_colour(seed, x, y, &look.swamp) } else { c };
        let wt = 1.0 - wd - ws;
        c = [c[0] * wt + sand[0] * wd + olive[0] * ws, c[1] * wt + sand[1] * wd + olive[1] * ws, c[2] * wt + sand[2] * wd + olive[2] * ws];
    }
    if dirt > 0.0 {
        c = mix3(c, mix3(mix3(look.dirt, look.ochre, wd * 0.6), look.mud, ws * 0.6), dirt);
    }
    c
}

pub const WET_BAND: f64 = 100.0;
pub const WET_STRENGTH: f64 = 0.4;
pub const WET_TINT: Rgb = [0.55, 0.52, 0.45];
pub const BANK_MUD: Rgb = [0.33, 0.27, 0.2];
pub const BANK_PEBBLE: Rgb = [0.5, 0.48, 0.44];
pub const LAKE_SAND: Rgb = [0.74, 0.68, 0.52];

// wetShore: ground within WET_BAND of a lake shore (and under its water) is darker, with a band of mud / pebbles / sand
// along the water line. `d` is the depth into the water (negative on land, -distance to the shore); `bank` the band colour.
pub fn wet_shore(c0: Rgb, d: f64, band: f64, bank: Rgb, noise: f64) -> Rgb {
    let mut c = c0;
    if d < -(WET_BAND.max(band)) {
        return c;
    }
    if d > -band {
        let k = (1.0 - smooth(clamp01((-d - band * 0.4) / (band * 0.6)))) * (0.55 + 0.4 * noise);
        c = mix3(c, bank, k);
    }
    let t = smooth((1.0 + d / WET_BAND).min(1.0)) * WET_STRENGTH;
    mix3(c, [c[0] * WET_TINT[0], c[1] * WET_TINT[1], c[2] * WET_TINT[2]], t)
}
