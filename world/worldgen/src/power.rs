// power - the grid of an island (docs/design/power.md): pylons from the nuclear station to the towns, poles beside the roads to the villages.
// Where everything stands and where every wire hangs; worldlib's powerline.rs and worldvk's wires.rs draw from these numbers. Placed after
// everything else (isleroads.rs), so that nothing moves for it.

use crate::basins::land;
use crate::hash::Seed;
use crate::islerivers::IsleRivers;
use crate::isleroads::IsleRoads;
use crate::outposts::{Site, NUCLEAR};
use crate::roads::{organic_radius, Town, OMT_F, TOWN};

// What a stand is.
pub const PYLON: u8 = 0; // a lattice pylon the line goes straight past: its insulators hang
pub const ANGLE: u8 = 1; // a heavier one where the line turns or ends: they lie along the wires
pub const GANTRY: u8 = 2; // the low portal in a yard, where the line comes down to the transformers
pub const POLE: u8 = 3; // a concrete pole
pub const STRUT: u8 = 4; // one with a raking strut, where the poles turn or end
pub const KIOSK: u8 = 5; // the last pole before a village, with the transformer

// What the years did to it.
pub const WHOLE: u8 = 0;
pub const LEANS: u8 = 1; // a pole, `tip` out of the upright
pub const DOWN: u8 = 2; // a pylon that lies on its side, a pole broken off: it holds no wire

pub const ARM: f64 = 633.0; // a pylon's lower arms over its foot (Stand::tall more)
pub const ARM_OUT: f64 = 117.0; // and how far out they reach
pub const UPPER: f64 = 133.0; // the upper arm over the lower, on one side only
pub const UPPER_OUT: f64 = 90.0;
pub const TOP: f64 = 317.0; // the top, with the earth wire, over the lower arms
pub const STRING: f64 = 43.0; // a string of insulators
pub const GANTRY_HIGH: f64 = 270.0;
pub const GANTRY_OUT: f64 = 100.0; // between two of its wires
pub const POLE_HIGH: f64 = 283.0;
pub const POLE_ARM: f64 = 252.0; // a pole's cross-arm over its foot
pub const POLE_OUT: f64 = 30.0;
pub const PIN: f64 = 9.0; // an insulator on its pin
pub const SWATH: f64 = 420.0; // no tree so near the middle of a 110 kV line
pub const YARD: (f64, f64) = (430.0, 330.0); // half a transformer yard along its line and across it

#[derive(Clone, Copy)]
pub struct Stand {
    pub kind: u8,
    pub x: f64,
    pub y: f64,
    pub z: f64, // the ground there
    pub ux: f64, // along the line; where it turns, half way between the two
    pub uy: f64,
    pub tall: f64, // a pylon's extra height
    pub fate: u8,
    pub tip: f64, // LEANS: the sine of the angle, to the left of u when it is positive
    pub nest: bool, // a stork's
}

// The wires between two stands.
#[derive(Clone, Copy)]
pub struct Span {
    pub a: u32, // Power::stands
    pub b: u32,
    pub sag: f64, // in the middle
    pub parted: u8, // a bit for each wire that is not there any more
}

// A yard with transformers: at the station and at each large town. The line's gantry stands at `a` = YARD.0 - 60 in its frame.
#[derive(Clone, Copy)]
pub struct Yard {
    pub x: f64,
    pub y: f64,
    pub z: f64, // the highest ground in it
    pub ux: f64, // towards the first pylon
    pub uy: f64,
    pub low: f64, // the lowest ground in it
}

#[derive(Clone)]
pub struct Power {
    pub stands: Vec<Stand>,
    pub spans: Vec<Span>,
    pub yards: Vec<Yard>, // the station's first
    pub left_out: Vec<[f64; 2]>, // towns no line could reach
}

impl Stand {
    pub fn high_voltage(&self) -> bool {
        self.kind <= GANTRY
    }

    // How many wires it holds: 0 to 2 the phases, 3 the earth wire (not at a gantry).
    pub fn wires(&self) -> usize {
        if self.kind <= ANGLE { 4 } else { 3 }
    }

    // Where wire `w` is held, the insulator counted, on the side towards (dx, dy) (a unit vector; only where the strings lie along the wires does the
    // side matter). [x, y, z]
    pub fn hold(&self, w: usize, dx: f64, dy: f64) -> [f64; 3] {
        let (vx, vy) = (-self.uy, self.ux);
        let (out, high, along, drop) = match self.kind {
            PYLON | ANGLE => {
                let (out, high) = [(ARM_OUT, ARM), (-ARM_OUT, ARM), (UPPER_OUT, ARM + UPPER), (0.0, ARM + TOP)][w];
                let string = if w == 3 { 0.0 } else { STRING };
                if self.kind == PYLON { (out, high + self.tall, 0.0, string) } else { (out, high + self.tall, string, 0.0) }
            }
            GANTRY => ((w as f64 - 1.0) * GANTRY_OUT, GANTRY_HIGH, STRING, 0.0),
            _ => {
                let (out, high) = [(POLE_OUT, POLE_ARM), (-POLE_OUT, POLE_ARM), (0.0, POLE_HIGH)][w];
                (out, high, 0.0, -PIN)
            }
        };
        let up = (1.0 - self.tip * self.tip).sqrt();
        let (o, h) = (out * up + (high - drop) * self.tip, (high - drop) * up - out * self.tip);
        [self.x + vx * o + dx * along, self.y + vy * o + dy * along, self.z + h]
    }
}

impl Power {
    // The two ends of a wire of a span. Both of a span's stands are WHOLE or LEANS, unless the bit in `parted` is set.
    pub fn ends(&self, s: &Span, w: usize) -> ([f64; 3], [f64; 3]) {
        let (p, q) = (&self.stands[s.a as usize], &self.stands[s.b as usize]);
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        let (dx, dy) = (dx / l, dy / l);
        // (a gantry's frame looks at the line; the far stand's left is the near one's only where both look the same way)
        let same = p.ux * q.ux + p.uy * q.uy >= 0.0;
        let other = if same || w > 1 && q.kind != GANTRY && p.kind != GANTRY { w } else if p.kind == GANTRY || q.kind == GANTRY { [2, 1, 0, 3][w] } else { 1 - w };
        (p.hold(w, dx, dy), q.hold(other, -dx, -dy))
    }

    // How many wires a span has.
    pub fn wires(&self, s: &Span) -> usize {
        self.stands[s.a as usize].wires().min(self.stands[s.b as usize].wires())
    }

    // A point of a wire, `t` from 0 to 1.
    pub fn at(&self, s: &Span, w: usize, t: f64) -> [f64; 3] {
        let (p, q) = self.ends(s, w);
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t - 4.0 * s.sag * t * (1.0 - t)]
    }
}

// THE STAND-IN: a straight line from the station to the nearest large town, past everything, and a few poles. To be replaced by the rules of power.md.
pub fn build(seed: &Seed, _water: &IsleRivers, towns: &Vec<Town>, sites: &Vec<Site>, _net: &IsleRoads) -> Option<Power> {
    let s = sites.iter().find(|s| s.kind == NUCLEAR)?;
    let mut best: Option<(f64, f64, f64)> = None;
    for t in towns.iter() {
        let (x, y) = ((t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F);
        let l = ((x - s.x) * (x - s.x) + (y - s.y) * (y - s.y)).sqrt() - organic_radius(t);
        if t.class == TOWN && best.map_or(true, |b| l < b.0) {
            best = Some((l, x, y));
        }
    }
    let (l, tx, ty) = best?;
    let far = ((tx - s.x) * (tx - s.x) + (ty - s.y) * (ty - s.y)).sqrt();
    let (ux, uy) = ((tx - s.x) / far, (ty - s.y) / far);
    let mut p = Power { stands: Vec::new(), spans: Vec::new(), yards: Vec::new(), left_out: Vec::new() };
    let put = |p: &mut Power, kind: u8, a: f64, o: f64, way: f64| {
        let (x, y) = (s.x + ux * a - uy * o, s.y + uy * a + ux * o);
        p.stands.push(Stand { kind: kind, x: x, y: y, z: land(seed, x, y), ux: ux * way, uy: uy * way, tall: 0.0, fate: WHOLE, tip: 0.0, nest: false });
    };
    let (from, to) = (s.half * 1.5 + 900.0, l - 900.0);
    for (a, way) in [(from, 1.0), (to, -1.0)] {
        let (x, y) = (s.x + ux * a, s.y + uy * a);
        let z = land(seed, x, y);
        p.yards.push(Yard { x: x, y: y, z: z, ux: ux * way, uy: uy * way, low: z });
    }
    let g = YARD.0 - 60.0;
    let n = ((to - from) / 7000.0).ceil().max(2.0) as usize;
    put(&mut p, GANTRY, from + g, 0.0, 1.0);
    for k in 0..n + 1 {
        put(&mut p, if k == 0 || k == n { ANGLE } else { PYLON }, from + 1500.0 + (to - from - 3000.0) * (k as f64) / (n as f64), 0.0, 1.0);
    }
    put(&mut p, GANTRY, to - g, 0.0, -1.0);
    for k in 0..n + 2 {
        p.spans.push(Span { a: k as u32, b: k as u32 + 1, sag: if k == 0 || k == n + 1 { 25.0 } else { 150.0 }, parted: 0 });
    }
    for k in 0..12u32 {
        put(&mut p, if k == 0 { STRUT } else if k == 11 { KIOSK } else { POLE }, to - 18000.0 + 1700.0 * (k as f64), 1200.0, 1.0);
        let at = p.stands.len() as u32 - 1;
        if k > 0 {
            p.spans.push(Span { a: at - 1, b: at, sag: 20.0, parted: 0 });
        }
    }
    Some(p)
}
