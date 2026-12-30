// echoes - what the walls about the ear do to a sound: worldlib's hearing.rs says where they are, the crate fangecho sends rays among them, and fangsynth's land.rs
// plays what comes back. And the way each near sound takes to the ear: through an open door, round a corner, or through the wall.
//
// A look takes about a third of a second, a few rays a frame; then the next begins, unless ear and walls are as they were. No clock in it but the
// frames' own time, so that a session played again sounds the same. FANG_ECHO=0 turns it off: then the places stand for the walls, as before.

use fang::math::Vec3;
use fangecho::{Opening, Scene, Tracer, Wall, Way, Ways, SPEED};
use fangsynth::land::{Tap, Traced, TAPS, UNKNOWN};
use worldlib::hearing::{self, Around, Stuff};
use worldlib::world::World;

const GU: f64 = worldlib::flight::GU;
const RAYS: usize = 600; // of a look
const LOOK: f32 = 0.33; // seconds it takes
const AGAIN: f32 = 0.2; // seconds after which a way is asked for once more,
const A_FRAME: usize = 2; // but not of more sounds than this in a frame; a new one is asked for at once

struct Found {
    key: u32,
    way: Way,
    age: f32,
    seen: bool,
}

pub struct Echoing {
    pub on: bool,
    tracer: Tracer,
    scene: Scene,
    ways: Ways,
    walls: Vec<[f32; 9]>, // the scene's, to see whether anything has changed
    origin: [f64; 3],     // the ear at the start of the look: the scene is round it
    ear: [f64; 3],        // and now
    busy: bool,
    known: bool,
    traced: Traced,
    from: [[f32; 3]; TAPS],
    pub open: f32, // the share of the sky that is open
    found: Vec<Found>,
}

fn stuff(s: Stuff) -> u8 {
    use fangecho::scene as f;
    match s {
        Stuff::Plaster => f::PLASTER,
        Stuff::Brick => f::BRICK,
        Stuff::Wood => f::WOOD,
        Stuff::Stone => f::STONE,
        Stuff::Metal => f::METAL,
        Stuff::Grass => f::GRASS,
        Stuff::Glass => f::GLASS,
        Stuff::Soft => f::SOFT,
    }
}

pub fn scene(a: &Around) -> Scene {
    let mut walls = Vec::new();
    for w in &a.walls {
        walls.push(Wall { x: w.x, y: w.y, ux: w.ux, uy: w.uy, hu: w.hu, hv: w.hv, z0: w.z0, z1: w.z1, stuff: stuff(w.stuff) });
    }
    let mut openings = Vec::new();
    for o in &a.openings {
        openings.push(Opening { at: *o });
    }
    Scene::new(walls, openings, a.ground, stuff(a.floor))
}

// A look's answer as the mixer plays it, and where each echo comes from (x east, y south, z up).
pub fn traced(a: &fangecho::Answer, look: u32) -> (Traced, [[f32; 3]; TAPS]) {
    let mut t = UNKNOWN;
    let mut from = [[0.0f32; 3]; TAPS];
    t.look = look;
    t.count = a.count.min(TAPS).min(a.echoes.len());
    for i in 0..t.count {
        let e = a.echoes[i];
        t.taps[i] = Tap { late: e.late, gain: e.gain, side: 0.0, hz: e.hz };
        from[i] = e.from;
    }
    t.rest = a.rest;
    t.after = a.after;
    t.long = a.long;
    t.damp = a.damp;
    (t, from)
}

impl Echoing {
    pub fn new() -> Echoing {
        let empty = Scene::new(Vec::new(), Vec::new(), -1.7, stuff(Stuff::Grass));
        let ways = Ways::new(&empty);
        let on = std::env::var("FANG_ECHO").map_or(true, |v| v != "0");
        Echoing { on: on, tracer: Tracer::new(RAYS), scene: empty, ways: ways, walls: Vec::new(), origin: [0.0; 3], ear: [0.0; 3], busy: false, known: false, traced: UNKNOWN, from: [[0.0; 3]; TAPS], open: 1.0, found: Vec::new() }
    }

    fn begin(&mut self, world: &World) {
        let a = hearing::around(world, self.ear);
        let mut walls: Vec<[f32; 9]> = Vec::new();
        for w in &a.walls {
            walls.push([w.x, w.y, w.ux, w.uy, w.hu, w.hv, w.z0, w.z1, stuff(w.stuff) as f32]);
        }
        if self.known && self.origin == self.ear && walls == self.walls {
            return; // nothing has changed
        }
        self.walls = walls;
        self.origin = self.ear;
        self.scene = scene(&a);
        self.ways = Ways::new(&self.scene);
        self.tracer.begin([0.0; 3]);
        self.busy = true;
        for f in self.found.iter_mut() {
            f.age = f.age.max(AGAIN * 0.5);
        }
    }

    // Once a frame. `ear`: game units, x, y and height. `right`: the renderer's axes.
    pub fn step(&mut self, world: &World, ear: [f64; 3], dt: f32) {
        if !self.on {
            return;
        }
        self.ear = ear;
        let leap = (0..3).any(|k| (ear[k] - self.origin[k]).abs() > 12.0 * GU);
        if !self.busy || leap {
            self.begin(world);
        }
        if self.busy {
            let n = ((RAYS as f32) * dt / LOOK).ceil().max(8.0).min((RAYS / 3) as f32) as usize;
            if self.tracer.step(&self.scene, n) {
                let a = self.tracer.answer();
                let (t, from) = traced(&a, self.traced.look.wrapping_add(1).max(1));
                self.traced = t;
                self.from = from;
                self.open = a.open;
                self.busy = false;
                self.known = true;
            }
        }
        for f in self.found.iter_mut() {
            f.age += dt;
            f.seen = false;
        }
    }

    // What the mixer plays, with the echoes on the sides they come from.
    pub fn now(&self, right: Vec3) -> Traced {
        if !self.on || !self.known {
            return UNKNOWN;
        }
        let mut t = self.traced;
        for i in 0..t.count {
            let f = self.from[i];
            t.taps[i].side = f[0] * right.x + f[1] * right.z + f[2] * right.y;
        }
        t
    }

    // The way of the sound `key` from `at` (game units) to the ear; None: nothing is known yet.
    pub fn way(&mut self, key: u32, at: [f64; 3], asked: &mut usize) -> Option<Way> {
        if !self.on || self.walls.is_empty() {
            return None;
        }
        let place = |p: [f64; 3], o: [f64; 3]| -> [f32; 3] { [((p[0] - o[0]) / GU) as f32, ((p[1] - o[1]) / GU) as f32, ((p[2] - o[2]) / GU) as f32] };
        let i = self.found.iter().position(|f| f.key == key);
        if let Some(i) = i {
            self.found[i].seen = true;
            if self.found[i].age < AGAIN || *asked >= A_FRAME {
                return Some(self.found[i].way);
            }
            *asked += 1;
        }
        let way = self.ways.find(&self.scene, place(self.ear, self.origin), place(at, self.origin));
        match i {
            Some(i) => {
                self.found[i].way = way;
                self.found[i].age = 0.0;
            }
            None => self.found.push(Found { key: key, way: way, age: 0.0, seen: true }),
        }
        Some(way)
    }

    // After the last `way` of a frame.
    pub fn done(&mut self) {
        self.found.retain(|f| f.seen);
    }

    pub fn say(&self) -> String {
        let t = &self.traced;
        let mut s = format!("{} walls, {:.2} open, rest {:.3} for {:.2} s, {:.0} Hz, {} echoes", self.walls.len(), self.open, t.rest, t.long, t.damp, t.count);
        for i in 0..t.count.min(3) {
            s.push_str(&format!(" {:.0}m:{:.3}", t.taps[i].late * SPEED * 0.5, t.taps[i].gain));
        }
        s
    }
}
