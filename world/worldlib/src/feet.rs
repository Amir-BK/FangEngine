// feet - a figure on foot as numbers: what its player presses in a step (Press), all that the next step depends on (Feet) and what others see of
// it (Seen). The step itself is walker.rs.

use fang::math::TWO_PI;

use crate::angles::wrap_angle;

pub const STEPS: u32 = 30; // a second
pub const STEP: f32 = 1.0 / 30.0; // seconds
pub const SWIM_IN: f64 = 45.5; // one swims where it is deeper: 45, and clear of the rivers' beds, which are exactly that deep and are waded
pub const SOON: f64 = 300.0; // game units, 9 m: so far ahead of a figure a server has the world ready (Feet::chunks_soon)

// Press::held
pub const SPRINT: u16 = 1;
pub const SNEAK: u16 = 2;
pub const FACE: u16 = 4; // the figure faces where the player looks, also when it stands

// Feet::state
pub const SWIMS: u16 = 1;
pub const WADES: u16 = 2;
pub const BACK: u16 = 4; // it steps back
pub const SNEAKS: u16 = 8;
pub const CLIMBS: u16 = 16; // on a ladder (ladders.rs),
pub const HEADS_DOWN: u16 = 32; // onto which the key that is still down brought it from above

// What a player presses in one step: `ahead` and `aside` are 128 for nothing, more to go ahead and to the right, less for back and left;
// `yaw` is where the player looks, in 65536ths of a turn, and `pitch` how far up, in 65536ths of a turn from straight down.
#[derive(Clone, Copy, PartialEq)]
pub struct Press {
    pub ahead: u8,
    pub aside: u8,
    pub held: u16,
    pub yaw: u16,
    pub pitch: u16,
}

// All of a figure that its next step depends on: the bits of Character's numbers.
#[derive(Clone, Copy, PartialEq)]
pub struct Feet {
    pub x: u64,
    pub y: u64,
    pub z: u64,
    pub road: u64,
    pub depth: u64,
    pub yaw: u32,
    pub speed: u32,
    pub aside: u32,
    pub legs: u32,
    pub state: u16,
}

// A figure as others see it: x, y and z in 256ths of a game unit from -2^31, yaw in 65536ths of a turn, speed in 256ths of a game
// unit a second, aside in 256ths of a turn.
#[derive(Clone, Copy, PartialEq)]
pub struct Seen {
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub yaw: u16,
    pub speed: u16,
    pub aside: u8,
    pub state: u8,
}

pub fn turn_of(angle: f32) -> u16 {
    let t = (angle / TWO_PI) * 65536.0;
    ((t + 0.5).floor() as i32 & 0xffff) as u16
}

pub fn angle_of(turn: u16) -> f32 {
    wrap_angle((turn as f32) * (TWO_PI / 65536.0))
}

pub fn grid(v: f64) -> u32 {
    let g = (v * 256.0 + 2147483648.0).floor();
    g.max(0.0).min(4294967295.0) as u32
}

fn off_grid(v: u32) -> f64 {
    ((v as f64) - 2147483648.0) / 256.0
}

impl Seen {
    pub fn place(&self) -> [f64; 3] {
        [off_grid(self.x), off_grid(self.y), off_grid(self.z)]
    }

    pub fn heading(&self) -> f32 {
        angle_of(self.yaw)
    }

    pub fn pace(&self) -> f32 {
        (self.speed as f32) / 256.0
    }

    pub fn side(&self) -> f32 {
        wrap_angle((self.aside as f32) * (TWO_PI / 256.0))
    }
}

impl Feet {
    pub fn nowhere() -> Feet {
        Feet { x: 0, y: 0, z: 0, road: 0, depth: 0, yaw: 0, speed: 0, aside: 0, legs: 0, state: 0 }
    }

    pub fn place(&self) -> [f64; 3] {
        [f64::from_bits(self.x), f64::from_bits(self.y), f64::from_bits(self.z)]
    }

    pub fn heading(&self) -> f32 {
        f32::from_bits(self.yaw)
    }

    // Metres east and south of the map's middle, for people to read.
    pub fn metres(&self) -> [i32; 2] {
        let p = self.place();
        [(p[0] * 0.03).floor() as i32, (p[1] * 0.03).floor() as i32]
    }

    pub fn chunk(&self) -> [i32; 2] {
        let p = self.place();
        [(p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32]
    }

    // The chunks that the figure can be in when it has gone SOON units, whichever way, its own first: what a step there asks for has to be made by then.
    pub fn chunks_soon(&self) -> Vec<[i32; 2]> {
        let p = self.place();
        let mut all = vec![self.chunk()];
        for dy in [0.0, -SOON, SOON] {
            for dx in [0.0, -SOON, SOON] {
                let c = [((p[0] + dx) / 1000.0).floor() as i32, ((p[1] + dy) / 1000.0).floor() as i32];
                if !all.contains(&c) {
                    all.push(c);
                }
            }
        }
        all
    }

    // Nearer than `reach` game units, in plan?
    pub fn within(&self, other: &Feet, reach: u32) -> bool {
        let (a, b) = (self.place(), other.place());
        let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
        dx * dx + dy * dy < (reach as f64) * (reach as f64)
    }

    pub fn seen(&self) -> Seen {
        let p = self.place();
        let aside = f32::from_bits(self.aside) / TWO_PI * 256.0;
        let speed = (f32::from_bits(self.speed) * 256.0).max(0.0).min(65535.0);
        Seen { x: grid(p[0]), y: grid(p[1]), z: grid(p[2]), yaw: turn_of(self.heading()), speed: speed as u16, aside: ((aside + 0.5).floor() as i32 & 255) as u8, state: (self.state & 255) as u8 }
    }

    // Every number is one, and the place is on the map (the sea ends a good way inside of it).
    pub fn sound(&self) -> bool {
        let p = self.place();
        let far = 4000000.0;
        p[0].abs() < far
            && p[1].abs() < far
            && p[2].abs() < far
            && f64::from_bits(self.road).is_finite()
            && f64::from_bits(self.depth).is_finite()
            && f32::from_bits(self.yaw).is_finite()
            && f32::from_bits(self.speed).is_finite()
            && f32::from_bits(self.aside).is_finite()
            && f32::from_bits(self.legs).is_finite()
    }
}

// The place in game units.
pub fn lies_at(at: [u32; 3]) -> (f64, f64, f64) {
    (off_grid(at[0]), off_grid(at[1]), off_grid(at[2]))
}

// The chunk of it.
pub fn lies_in(at: [u32; 3]) -> [i32; 2] {
    let (x, y, _) = lies_at(at);
    [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]
}
