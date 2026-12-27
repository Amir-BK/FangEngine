// horde - what the zombies of a shared world ask of the world (docs/design/multiplayer.md, "Slice 4"): who lives in a chunk, where one stands when it
// comes into the world, whether one sees something, and one step on foot. What each of them wants, whom it is after, who of them is awake and who is
// told is not decided here but by the server (world/minds). Whole numbers go in and come out, places as walker::Seen has them (256ths of a game unit
// from -2^31). The rules of the ground are those of the game for one: they are survive_foes.rs's own functions.

use fang::math::{atan2, cos, sin};
use survival::foe;
use survival::senses;

use crate::fleet::Bumper;
use crate::obstacle::Obstacle;
use crate::survive::CHEST;
use crate::survive_foes::{ashore, chunk_of, come_home, flat, house_at, most_deep, plan, route, step_clear, surrounded, turned, under, wade_out, wall_radius, Graph, Zombie, INDOORS};
use crate::walker::{angle_of, grid, lies_at, turn_of, Feet, SNEAKS};
use crate::world::World;

const EYE: f64 = 50.0; // its eyes above its feet, times its size
const SEE_RISE: f64 = 260.0; // it does not see what is so much higher or lower
const RISE_LIMIT: f64 = 40.0; // nor pushes one on another storey
const TURN: f32 = 7.0 / 30.0; // radians a step
const WADE: f64 = 0.5; // of its pace, in water
const WAY_KEEP: u8 = 5; // steps a way point near a house is kept
const FAN_FROM: f64 = 340.0; // so near its goal one of several fans out,
const FAN_NEAR: f64 = 180.0; // if another that is after somebody is as near as this
const FAN: [f32; 5] = [0.0, 0.24, -0.24, 0.42, -0.42];
const CELL: f64 = 64.0; // of the neighbour grid: wider than two of them
const BUCKETS: usize = 1024;
const NONE: u32 = 0xFFFF_FFFF;

// One of a chunk's residents, before it comes into the world.
#[derive(Clone, Copy)]
pub struct Resident {
    pub id: u32, // its chunk and its place there, as survive_foes.rs numbers them
    pub kind: u8,
    pub pace: u16, // how fast it is after somebody: 256ths of a game unit a step
    z: Zombie,
}

// One that is in the world, as far as the world has to know it.
#[derive(Clone, Copy)]
pub struct Body {
    pub id: u32,
    pub kind: u8,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub turn: u16,
    way_x: f64, // the way point it walks to while a house is in the way,
    way_y: f64,
    way_t: u8, // and for how many steps it still keeps it
}

// What it wants of this step.
#[derive(Clone, Copy)]
pub struct Wish {
    pub x: u32, // where to
    pub y: u32,
    pub z: u32,
    pub far: u16,   // how far it goes in this step at the most, 256ths of a game unit; 0: it only turns there
    pub near: u16,  // it stops so far from the place, and is not let nearer
    pub round: bool, // by the doors of houses, not straight
    pub fans: bool, // after somebody: several of them come from several sides
    pub aside: u8,  // 1 or 2: also a step aside, one way or the other, past what holds it
}

// What became of it.
#[derive(Clone, Copy, PartialEq)]
pub struct Went {
    pub wanted: u16, // how far it meant to go, and how far it came that way, 256ths of a game unit
    pub came: u16,
    pub shore: bool, // deep water is in its way
    pub wades: bool,
}

#[derive(Clone, Copy)]
struct Mate {
    x: f64,
    y: f64,
    z: f64,
    radius: f64,
    after: bool,
    next: u32,
}

// All that are awake, for who is next to whom, and what finding the way needs.
pub struct Herd {
    graphs: Vec<Graph>,
    tick: u32, // of those: which was used last
    near: Vec<Obstacle>,
    mates: Vec<Mate>,
    heads: Vec<u32>,
}

impl Body {
    // One that stands there, for checks.
    pub fn at(kind: u8, x: f64, y: f64, z: f64) -> Body {
        Body { id: 0, kind: kind, x: grid(x), y: grid(y), z: grid(z), turn: 0, way_x: x, way_y: y, way_t: 0 }
    }

    pub fn place(&self) -> (f64, f64, f64) {
        lies_at([self.x, self.y, self.z])
    }

    pub fn chunk(&self) -> [i32; 2] {
        let p = self.place();
        [chunk_of(p.0), chunk_of(p.1)]
    }
}

fn cell_of(v: f64) -> i32 {
    (v / CELL).floor() as i32
}

fn bucket(cx: i32, cy: i32) -> usize {
    let h = (cx as u32).wrapping_mul(0x9e37_79b1) ^ (cy as u32).wrapping_mul(0x85eb_ca77);
    (((h >> 16) ^ h) as usize) % BUCKETS
}

fn small(units: f64) -> u16 {
    (units * 256.0 + 0.5).floor().max(0.0).min(65535.0) as u16
}

// The chunk that a resident of this number lives in.
pub fn resident_home(id: u32) -> (i32, i32) {
    let signed = |v: u32| (((v & 0x3FFF) << 18) as i32) >> 18;
    (signed(id >> 17), signed(id >> 3))
}

// Who lives in a chunk, by the plan of the game for one with `salt` mixed in: at most eight. None: the chunks round it are not all there yet.
pub fn residents(world: &World, cx: i32, cy: i32, home: &Feet, salt: u32, fast: bool) -> Option<Vec<Resident>> {
    if !surrounded(world, cx, cy) {
        return None;
    }
    let p = home.place();
    let mut born: Vec<Zombie> = Vec::new();
    plan(world, cx, cy, p[0], p[1], fast, salt, false, &mut born);
    let mut out = Vec::new();
    for k in 0..born.len() {
        let z = born[k];
        out.push(Resident { id: z.id, kind: z.kind, pace: small(z.speed / 30.0), z: z });
    }
    Some(out)
}

impl Herd {
    pub fn new() -> Herd {
        Herd { graphs: Vec::new(), tick: 0, near: Vec::new(), mates: Vec::new(), heads: vec![NONE; BUCKETS] }
    }

    // A resident as it stands in the world. None: not yet, its house has no rooms so far.
    pub fn comes(&mut self, world: &World, r: &mut Resident) -> Option<Body> {
        if !come_home(world, &mut r.z) {
            return None;
        }
        let mut z = r.z;
        step_clear(world, &mut z, &mut self.near);
        Some(Body { id: z.id, kind: z.kind, x: grid(z.x), y: grid(z.y), z: grid(z.z), turn: turn_of(z.yaw), way_x: z.x, way_y: z.y, way_t: 0 })
    }

    // Before a step: nobody is anywhere; then `put` for each, in the order in which they go.
    pub fn begin(&mut self) {
        self.mates.clear();
        for h in self.heads.iter_mut() {
            *h = NONE;
        }
    }

    pub fn put(&mut self, b: &Body, after: bool) {
        let (x, y, z) = b.place();
        let k = bucket(cell_of(x), cell_of(y));
        self.mates.push(Mate { x: x, y: y, z: z, radius: foe::def(b.kind).radius, after: after, next: self.heads[k] });
        self.heads[k] = (self.mates.len() - 1) as u32;
    }

    // Does it see the figure: inside its view, not on quite another height, and nothing between? (How far it sees is for the caller.)
    pub fn sees(&mut self, world: &World, b: &Body, f: &Feet) -> bool {
        let (x, y, z) = b.place();
        let p = f.place();
        if (p[2] - z).abs() > SEE_RISE {
            return false;
        }
        let a = angle_of(b.turn);
        if !senses::in_view(p[0] - x, p[1] - y, -(sin(a) as f64), -(cos(a) as f64), 1.0e9) {
            return false;
        }
        let tall = if f.state & SNEAKS != 0 { CHEST - 10.0 } else { CHEST };
        world.sight_blocked([x, y, z + EYE * foe::def(b.kind).scale], [p[0], p[1], p[2] + tall], &mut self.near).is_none()
    }

    // Could the figure see one standing there: is the line from its eyes free, wherever it looks?
    pub fn is_seen(&mut self, world: &World, f: &Feet, b: &Body) -> bool {
        let (x, y, z) = b.place();
        self.is_free(world, f.place(), [x, y, z])
    }

    // The same of two places where they stand.
    pub fn is_free(&mut self, world: &World, p: [f64; 3], to: [f64; 3]) -> bool {
        let [x, y, z] = to;
        world.sight_blocked([p[0], p[1], p[2] + 55.0], [x, y, z + 40.0], &mut self.near).is_none()
    }

    // Is there a wall between it and a place somebody made a noise at?
    pub fn is_walled(&mut self, world: &World, b: &Body, at: [u32; 3]) -> bool {
        let (x, y, z) = b.place();
        let p = lies_at(at);
        world.sight_blocked([x, y, z + EYE * foe::def(b.kind).scale], [p.0, p.1, p.2 + 40.0], &mut self.near).is_some()
    }

    // How the others push the i-th, who stands at (x, y, z); and whether one of them that is after somebody is near.
    fn apart(&self, i: usize, x: f64, y: f64, z: f64, r: f64) -> (f64, f64) {
        let (cx, cy) = (cell_of(x), cell_of(y));
        let (mut sx, mut sy) = (0.0, 0.0);
        let mut done = [NONE; 9]; // (two cells may share a bucket)
        for n in 0..9 {
            let k = bucket(cx + (n % 3) - 1, cy + (n / 3) - 1) as u32;
            if done.contains(&k) {
                continue;
            }
            done[n as usize] = k;
            let mut j = self.heads[k as usize];
            while j != NONE {
                let o = &self.mates[j as usize];
                let need = r + o.radius - 5.0;
                let (dx, dy) = (x - o.x, y - o.y);
                let d2 = dx * dx + dy * dy;
                if j as usize != i && d2 < need * need && (z - o.z).abs() <= RISE_LIMIT {
                    let d = d2.sqrt();
                    let push = (need - d) * 0.1;
                    if d > 0.001 {
                        sx += dx / d * push;
                        sy += dy / d * push;
                    } else {
                        sx += if i < j as usize { push } else { -push };
                    }
                }
                j = o.next;
            }
        }
        (sx, sy)
    }

    fn in_company(&self, i: usize, x: f64, y: f64, z: f64) -> bool {
        let (cx, cy) = (cell_of(x), cell_of(y));
        for dy in -3..4 {
            for dx in -3..4 {
                let mut j = self.heads[bucket(cx + dx, cy + dy)];
                while j != NONE {
                    let o = &self.mates[j as usize];
                    if j as usize != i && o.after && (z - o.z).abs() <= RISE_LIMIT && flat(x, y, o.x, o.y) <= FAN_NEAR {
                        return true;
                    }
                    j = o.next;
                }
            }
        }
        false
    }

    // Does anybody stand in the way of the i-th, so that it has to move although it wants nothing?
    pub fn is_pushed(&self, i: usize) -> bool {
        if i >= self.mates.len() {
            return false;
        }
        let m = self.mates[i];
        let p = self.apart(i, m.x, m.y, m.z, m.radius);
        p.0.abs() + p.1.abs() > 0.05
    }

    // Somebody walks into the i-th, or stands where it is: it makes way for them, whatever it does, as in single player.
    pub fn makes_way(&mut self, world: &World, i: usize, b: &mut Body, f: &Feet) {
        let (ox, oy, oz) = b.place();
        let p = f.place();
        let near = foe::PLAYER_RADIUS + foe::def(b.kind).radius - foe::PLAYER_OVERLAP;
        let e = flat(p[0], p[1], ox, oy);
        if e >= near || (p[2] - oz).abs() >= RISE_LIMIT {
            return;
        }
        let a = angle_of(b.turn);
        let (ux, uy) = if e > 1.0e-6 { ((ox - p[0]) / e, (oy - p[1]) / e) } else { (sin(a) as f64, cos(a) as f64) };
        self.shoved(world, i, b, (p[0] + ux * near, p[1] + uy * near));
    }

    // The i-th that was `put` is in the way of a car that moves (fleet::Bumper): a slow one pushes it aside, and it is on its feet still. True: this
    // one knocks it down, and that is the caller's.
    pub fn run_into(&mut self, world: &World, i: usize, b: &mut Body, by: &Bumper) -> bool {
        let (x, y, z) = b.place();
        let r = foe::def(b.kind).radius;
        match by.aside(x, y, z, r) {
            Some(_) if by.knocks() => true,
            Some(to) => {
                self.shoved(world, i, b, to);
                false
            }
            None => false,
        }
    }

    // It is there now, or as near as walls and the sea let it.
    fn shoved(&mut self, world: &World, i: usize, b: &mut Body, to: (f64, f64)) {
        let (ox, oy, oz) = b.place();
        let (mut x, mut y) = to;
        world.collide_circle(&mut x, &mut y, wall_radius(b.kind), oz, &mut self.near);
        let to = ashore(world, b.kind, (ox, oy), (x, y));
        if !world.has(chunk_of(to.0), chunk_of(to.1)) {
            return;
        }
        let z = world.stand(to.0, to.1, oz).max(world.water(to.0, to.1) - under(world, b.kind));
        b.x = grid(to.0);
        b.y = grid(to.1);
        b.z = grid(z);
        if i < self.mates.len() {
            let m = &mut self.mates[i];
            m.x = to.0;
            m.y = to.1;
            m.z = z;
        }
    }

    // One step of the i-th that was `put`.
    pub fn go(&mut self, world: &World, i: usize, b: &mut Body, w: &Wish) -> Went {
        let (ox, oy, oz) = b.place();
        let (gx, gy, gz) = lies_at([w.x, w.y, w.z]);
        let def = foe::def(b.kind);
        let r = wall_radius(b.kind);
        let near = (w.near as f64) / 256.0;
        let d = flat(ox, oy, gx, gy);
        let wades = world.footing(ox, oy) < world.water(ox, oy) - 2.0 && world.house_surface(ox, oy, oz).is_none();
        let pace = (w.far as f64) / 256.0 * if wades { WADE } else { 1.0 };
        let (mut mx, mut my) = (0.0, 0.0);
        let mut routed = false;
        // (on another floor one has not arrived by standing beneath its goal)
        if pace > 0.0 && (d > near || (w.round && (gz - oz).abs() > RISE_LIMIT)) {
            let (mut wx, mut wy) = (gx, gy);
            if w.round {
                if b.way_t == 0 || flat(ox, oy, b.way_x, b.way_y) < 8.0 {
                    let goal = house_at(world, gx, gy, gz);
                    let way = route(&mut self.graphs, &mut self.tick, world, [ox, oy, oz], [gx, gy, gz], r, goal, None);
                    b.way_x = way.0;
                    b.way_y = way.1;
                    b.way_t = if way.2 { WAY_KEEP } else { 0 };
                    routed = way.2;
                } else {
                    b.way_t -= 1;
                    routed = true;
                }
                wx = b.way_x;
                wy = b.way_y;
            }
            let to = flat(ox, oy, wx, wy);
            if to > 0.001 {
                let step = to.min(pace);
                mx = (wx - ox) / to * step;
                my = (wy - oy) / to * step;
            }
            if w.fans && !routed && d > near * 1.8 && d < FAN_FROM && self.in_company(i, ox, oy, oz) {
                let a = FAN[(b.id as usize) % FAN.len()] * (((d - near * 1.8) / 140.0).min(1.0) as f32);
                let (ca, sa) = (cos(a) as f64, sin(a) as f64);
                let (ax, ay) = (mx * ca - my * sa, mx * sa + my * ca);
                mx = ax;
                my = ay;
            }
        }
        let intended = (mx * mx + my * my).sqrt();
        let push = self.apart(i, ox, oy, oz, def.radius);
        let (mut x, mut y) = (ox + mx + push.0, oy + my + push.1);
        let e = flat(gx, gy, x, y);
        if near > 0.0 && e < near && (gz - oz).abs() < RISE_LIMIT {
            // never deep inside whom it is after
            let (ux, uy) = if e > 1.0e-6 { ((x - gx) / e, (y - gy) / e) } else { (1.0, 0.0) };
            x = gx + ux * near;
            y = gy + uy * near;
        }
        if world.sea && world.water_over(ox, oy) > most_deep(b.kind) {
            let out = wade_out(world, ox, oy, pace.max(1.0));
            x = ox + out.0;
            y = oy + out.1;
        }
        let mut shore = false;
        if x != ox || y != oy {
            world.collide_circle(&mut x, &mut y, r, oz, &mut self.near);
            let to = ashore(world, b.kind, (ox, oy), (x, y));
            x = to.0;
            y = to.1;
            shore = to.2;
        }
        let came = if intended > 0.0 { ((x - ox) * mx + (y - oy) * my) / intended } else { 0.0 };
        if w.aside != 0 && intended > 0.0 && !wades {
            let side = if w.aside == 1 { 1.5 } else { -1.5 };
            let (mut sx, mut sy) = (x - my * side, y + mx * side);
            world.collide_circle(&mut sx, &mut sy, r, oz, &mut self.near);
            let to = ashore(world, b.kind, (x, y), (sx, sy));
            x = to.0;
            y = to.1;
        }
        if x != ox || y != oy {
            // (only where the ground is known: nobody walks off the edge of what is built)
            if !world.has(chunk_of(x), chunk_of(y)) {
                return Went { wanted: small(intended), came: 0, shore: false, wades: wades };
            }
            let z = world.stand(x, y, oz).max(world.water(x, y) - under(world, b.kind));
            b.x = grid(x);
            b.y = grid(y);
            b.z = grid(z);
            if i < self.mates.len() {
                // (it stays in its bucket for this step: cells are wider than a step)
                let m = &mut self.mates[i];
                m.x = x;
                m.y = y;
                m.z = z;
            }
        }
        let (fx, fy) = if intended > 0.0 { (mx, my) } else { (gx - ox, gy - oy) };
        if fx * fx + fy * fy > 1.0e-6 {
            b.turn = turn_of(turned(angle_of(b.turn), atan2(-(fx as f32), -(fy as f32)), TURN));
        }
        Went { wanted: small(intended), came: small(came), shore: shore, wades: wades }
    }
}

impl Resident {
    // Does it live in a house, whose rooms are there by now?
    pub fn is_inside(&self) -> bool {
        self.z.inside == INDOORS
    }
}
