// gfx - linear palette colours (as the game stores them) to the 8-bit sRGB colours fang draws with, and the palette cached
// as fang Colors. sRGB encoding needs x ** (1 / 2.4); there is no pow here, so a lookup table is built once with a bisection
// on worldgen's own x ** 2.4.

use fang::color::Color;
use worldgen::colour::{hex_rgb, pow24, Rgb, ASPHALT, ASPHALT_PATCH, AUTUMN, CANOPY, CYPRESS_LEAF, CYPRESS_TRUNK, DASH, DOOR, GLASS, GRAVEL, KERB, LEAF, PLINTH, ROCK, ROOFS, SAGUARO, TRUNK, WALLS, WATER_DEEP, WATER_SHALLOW};

const LUT_N: usize = 4096;

fn encode(c: f64) -> f64 {
    if c <= 0.0031308 {
        return 12.92 * c;
    }
    // y with y ** 2.4 = c
    let mut lo = 0.0f64;
    let mut hi = 1.0f64;
    for _i in 0..40 {
        let mid = (lo + hi) * 0.5;
        if pow24(mid) < c {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    1.055 * ((lo + hi) * 0.5) - 0.055
}

#[derive(Clone)]
pub struct Pal {
    lut: Vec<u8>,
    pub rich: bool, // for the Vulkan backend's richer look: smooth ground, houses with eaves, window frames and chimneys (off: as ever)
    pub forest: bool, // with `rich`: the trees are tall and branching (grove.rs); chunks list them and draw none
    pub asphalt: Color,
    pub asphalt_patch: Color,
    pub kerb: Color,
    pub dash: Color,
    pub walls: [Color; 4],
    pub roofs: [Color; 4],
    pub plinth: Color,
    pub door: Color,
    pub glass: Color,
    pub canopy: [Color; 3],
    pub leaf: [Color; 2],
    pub autumn: [Color; 2],
    pub cypress: [Color; 2],
    pub trunk: Color,
    pub cypress_trunk: Color,
    pub rock: Color,
    pub saguaro: Color,
    pub runway: Color, // the airfield: tarmac, gravel, dirt track, white markings, orange windsock
    pub apron: Color,
    pub track: Color,
    pub marker: Color,
    pub sock: Color,
    pub water_shallow: Rgb,
    pub water_deep: Rgb,
}

impl Pal {
    pub fn new() -> Pal {
        let mut lut = vec![0u8; LUT_N + 1];
        for i in 0..(LUT_N + 1) {
            let v = encode((i as f64) / (LUT_N as f64)) * 255.0 + 0.5;
            lut[i] = if v >= 255.0 { 255u8 } else { v as u8 };
        }
        let mut p = Pal {
            lut: lut,
            rich: false,
            forest: false,
            asphalt: Color::BLACK,
            asphalt_patch: Color::BLACK,
            kerb: Color::BLACK,
            dash: Color::BLACK,
            walls: [Color::BLACK; 4],
            roofs: [Color::BLACK; 4],
            plinth: Color::BLACK,
            door: Color::BLACK,
            glass: Color::BLACK,
            canopy: [Color::BLACK; 3],
            leaf: [Color::BLACK; 2],
            autumn: [Color::BLACK; 2],
            cypress: [Color::BLACK; 2],
            trunk: Color::BLACK,
            cypress_trunk: Color::BLACK,
            rock: Color::BLACK,
            saguaro: Color::BLACK,
            runway: Color::BLACK,
            apron: Color::BLACK,
            track: Color::BLACK,
            marker: Color::BLACK,
            sock: Color::BLACK,
            water_shallow: hex_rgb(WATER_SHALLOW),
            water_deep: hex_rgb(WATER_DEEP),
        };
        p.asphalt = p.hex(ASPHALT);
        p.asphalt_patch = p.hex(ASPHALT_PATCH);
        p.kerb = p.hex(KERB);
        p.dash = p.hex(DASH);
        for i in 0..4 {
            p.walls[i] = p.hex(WALLS[i]);
            p.roofs[i] = p.hex(ROOFS[i]);
        }
        p.plinth = p.hex(PLINTH);
        p.door = p.hex(DOOR);
        p.glass = p.hex(GLASS);
        for i in 0..3 {
            p.canopy[i] = p.hex(CANOPY[i]);
        }
        for i in 0..2 {
            p.leaf[i] = p.hex(LEAF[i]);
            p.autumn[i] = p.hex(AUTUMN[i]);
            p.cypress[i] = p.hex(CYPRESS_LEAF[i]);
        }
        p.trunk = p.hex(TRUNK);
        p.cypress_trunk = p.hex(CYPRESS_TRUNK);
        p.rock = p.hex(ROCK);
        p.saguaro = p.hex(SAGUARO);
        p.runway = p.hex(0x6b6e75);
        p.apron = p.hex(GRAVEL);
        p.track = p.hex(0x9c8560);
        p.marker = p.hex(DASH);
        p.sock = p.hex(0xe86a24);
        p
    }

    fn chan(&self, v: f64) -> u8 {
        let mut t = v;
        if t < 0.0 {
            t = 0.0;
        }
        if t > 1.0 {
            t = 1.0;
        }
        self.lut[(t * (LUT_N as f64) + 0.5) as usize]
    }

    // A linear colour as an sRGB fang Color.
    pub fn c(&self, rgb: Rgb) -> Color {
        Color::rgb(self.chan(rgb[0]), self.chan(rgb[1]), self.chan(rgb[2]))
    }

    pub fn hex(&self, n: u32) -> Color {
        self.c(hex_rgb(n))
    }
}
