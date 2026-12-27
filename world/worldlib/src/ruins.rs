// ruins - the houses that have come down (docs/design/destruction.md, "Houses"): those that crack, those on their way down, and the rubble that stays. This
// file is where they are. For the rest of the world such a house is one that an edit took away (World::raze), and its rubble is ground: a heap one walks
// over, with the stubs of its walls in the way. Whom it falls on is survive_collapse.rs; the numbers are survival::collapse. With none down every
// question is answered at once and nothing in the world is other than it was.

use survival::{breaking, collapse};
use worldgen::edits::{self, chunk_of, Edits};
use worldgen::hash::{hash2, hash_int};
use worldgen::noise::{smooth, vnoise_t};
use worldgen::terrain::Ctx;

use crate::collide;
use crate::game::Game;
use crate::housewalk::{self, to_local, to_world, Block, Cut, PlanSlot, GROUND_UP, OUTER_T};
use crate::obstacle::{Obstacle, KIND_STAND};
use crate::survive_fortify::Fort;
use crate::things;
use crate::town::{self, HouseSpec};
use crate::world::World;

// Ruin::told.
pub const FALLS: u8 = 0; // it has given way, and nobody has been told
pub const HEARD: u8 = 1; // it is on its way down
pub const LANDED: u8 = 2; // it is down, and whom it hit has been hit

const PULL: f64 = 327.0; // units a second faster in each: 9.81 m/s2
pub(crate) const SKIRT: f64 = 0.8; // the rubble runs out so steeply round the walls, down to the ground
const RUNS_OUT: f64 = 130.0; // and no farther than this
const RISES: f64 = 0.3; // the heap begins to grow at this part of the fall
const AT_WALLS: f64 = 0.3; // of its height it has where the walls stood
const ROUND: f64 = 120.0; // nothing that goes with a house is farther from its walls: its porch, its steps, bicycles against it

pub struct Ruin {
    pub spec: HouseSpec, // the house it was
    pub x: f64,          // the middle of its footprint
    pub y: f64,
    pub foot: f64,       // the foot of its outer walls, under the ground
    pub stuff: u8,       // what they are made of (survival::breaking)
    pub placed: bool,    // a line of the edits had put it there,
    pub was: Option<edits::Place>, // which was this one
    pub forts: Vec<Fort>, // what the player had made it fast with (survive_collapse.rs counts what comes back of it)
    pub age: f64,        // seconds since it gave way
    pub told: u8,        // FALLS, HEARD or LANDED: what survive_collapse.rs has made of it
    pub holes: Vec<Cut>, // the pieces of its walls that were out by then, for the picture of its fall
    pub high: f64,       // the heap over its base
    pub seed: u32,
    pub own: (i32, i32), // the chunk that draws the house as it stood (of the lot's origin, or of the footprint's middle: town::houses)
    pub bare: bool,      // that chunk has been made again without it
}

// A house that is about to come down.
pub struct Crack {
    pub spec: HouseSpec,
    pub left: f64, // seconds until it does
}

impl Ruin {
    pub fn lies(&self) -> bool {
        self.age >= collapse::TAKES
    }

    // How much of the rubble is there, 0 to 1.
    pub fn heaped(&self) -> f64 {
        let t = (self.age / collapse::TAKES - RISES) / (1.0 - RISES);
        smooth(t.max(0.0).min(1.0))
    }

    // How far a piece of the house has fallen that gave way `after` seconds after the first.
    pub fn sunk(&self, after: f64) -> f64 {
        let t = (self.age - after).max(0.0);
        0.5 * PULL * t * t
    }

    // The heap over the base at (u, v) from the middle of the footprint, all of it down; `rim`: how far in from the walls that is.
    fn heap(&self, u: f64, v: f64, rim: f64) -> f64 {
        let in_it = smooth((rim / (self.high * 1.3)).min(1.0));
        let rough = vnoise_t(self.seed, 1, u, v, 120.0);
        let fine = vnoise_t(self.seed, 2, u, v, 40.0);
        self.high * (AT_WALLS + (1.0 - AT_WALLS) * in_it) * (0.6 + 0.4 * rough) + 9.0 * (fine - 0.5)
    }

    // How high what is left of the house reaches at (x, y), with `heaped` of the rubble there (the floor slab at least); it runs out round the walls and
    // goes on into the ground. None: nothing of it is so far out.
    pub fn top(&self, x: f64, y: f64, heaped: f64) -> Option<f64> {
        let s = &self.spec;
        let (hu, hv) = (s.w * 0.5, s.d * 0.5);
        let (a, f) = to_local(s, x, y);
        let (u, v) = (a - s.shift, f - s.front_b + hv);
        let (cu, cv) = (u.max(-hu).min(hu), v.max(-hv).min(hv));
        let out = ((u - cu) * (u - cu) + (v - cv) * (v - cv)).sqrt();
        if out > RUNS_OUT {
            return None;
        }
        let rim = (hu - cu.abs()).min(hv - cv.abs());
        Some(s.base + (self.heap(cu, cv, rim) * heaped).max(GROUND_UP) - out * SKIRT)
    }

    // Is (x, y) where the house stood, or no farther than `margin` from it?
    pub fn over(&self, x: f64, y: f64, margin: f64) -> bool {
        crate::housechange::over(&self.spec, x, y, margin)
    }

    // A number of its own for each thing about it, 0 to 1.
    pub fn draw(&self, n: i32, k: i32) -> f64 {
        hash2(self.seed as i32, n, 611 + k)
    }

    // What still stands of its walls, in the house's frame: two boxes at each corner, and here and there a piece of a wall.
    pub fn stubs(&self) -> Vec<Block> {
        let s = &self.spec;
        let (long, up, stays) = collapse::stubs(self.stuff);
        let (a0, a1, f0, f1) = (s.shift - s.w * 0.5, s.shift + s.w * 0.5, s.front_b - s.d, s.front_b);
        let floor = s.base + GROUND_UP;
        let mut out: Vec<Block> = Vec::new();
        for k in 0..4 {
            let (right, front) = (k % 2 == 1, k / 2 == 1);
            let l = [long[0] + (long[1] - long[0]) * self.draw(k, 0), long[0] + (long[1] - long[0]) * self.draw(k, 1)];
            let h = [floor + up[0] + (up[1] - up[0]) * self.draw(k, 2), floor + up[0] + (up[1] - up[0]) * self.draw(k, 3)];
            let (p0, p1) = if right { (a1 - l[0], a1) } else { (a0, a0 + l[0]) };
            let (q0, q1) = if front { (f1 - OUTER_T, f1) } else { (f0, f0 + OUTER_T) };
            out.push(Block::new(p0, p1, q0, q1, self.foot, h[0]));
            let (p0, p1) = if right { (a1 - OUTER_T, a1) } else { (a0, a0 + OUTER_T) };
            let (q0, q1) = if front { (f1 - OUTER_T - l[1], f1 - OUTER_T) } else { (f0 + OUTER_T, f0 + OUTER_T + l[1]) };
            out.push(Block::new(p0, p1, q0, q1, self.foot, h[1]));
        }
        for k in 0..4 {
            if self.draw(k, 4) >= stays {
                continue;
            }
            let half = 0.5 * (long[0] + (long[1] - long[0]) * self.draw(k, 5));
            let h = floor + up[0] + (up[1] - up[0]) * self.draw(k, 6);
            let along = if k < 2 { s.w } else { s.d };
            let mid = (self.draw(k, 7) - 0.5) * (along - 4.0 * long[1]).max(0.0);
            if along < 2.0 * long[1] + 4.0 * half {
                continue;
            }
            if k < 2 {
                let q0 = if k == 0 { f0 } else { f1 - OUTER_T };
                out.push(Block::new(s.shift + mid - half, s.shift + mid + half, q0, q0 + OUTER_T, self.foot, h));
            } else {
                let p0 = if k == 2 { a0 } else { a1 - OUTER_T };
                let m = s.front_b - s.d * 0.5 + mid;
                out.push(Block::new(p0, p0 + OUTER_T, m - half, m + half, self.foot, h));
            }
        }
        out
    }

    // One of them as what stops a body and a shot.
    fn obstacle(&self, b: &Block) -> Obstacle {
        let s = &self.spec;
        let (x, y) = to_world(s, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
        let mut o = Obstacle::new(KIND_STAND);
        o.x = x;
        o.y = y;
        o.ux = -s.fy;
        o.uy = s.fx;
        o.hu = (b.a1 - b.a0) * 0.5;
        o.hv = (b.f1 - b.f0) * 0.5;
        o.z0 = b.z0;
        o.top = b.z1;
        o
    }

    fn stand_in(&self, cx: i32, cy: i32, obs: &mut Vec<Obstacle>) {
        if (chunk_of(self.x) - cx).abs() > 1 || (chunk_of(self.y) - cy).abs() > 1 {
            return;
        }
        for b in self.stubs().iter() {
            let o = self.obstacle(b);
            if chunk_of(o.x) == cx && chunk_of(o.y) == cy {
                obs.push(o);
            }
        }
    }

    // Do the edits leave its house standing (`undo`)?
    fn stands_again(&self, e: &Edits) -> bool {
        if self.placed {
            return e.places.iter().any(|p| p.kind == edits::HOUSE && p.x == self.spec.lcx && p.y == self.spec.lcy);
        }
        !town::house_gone(e, &self.spec)
    }
}

pub struct Ruins {
    pub list: Vec<Ruin>,
    pub cracks: Vec<Crack>,
    pub went: Vec<(f64, f64, Option<edits::Place>)>, // those whose rubble made room for others: where, and the line that had put the house there
    pub stamp: u64, // another whenever one gives way, lies or goes: for who keeps something made of them
    pub within: Vec<PlanSlot>, // the plans of those on their way down, which went with their names: for who draws them (ruindraw.rs)
}

impl Ruins {
    pub fn none() -> Ruins {
        Ruins { list: Vec::new(), cracks: Vec::new(), went: Vec::new(), stamp: 0, within: Vec::new() }
    }

    pub fn any(&self) -> bool {
        self.list.len() > 0
    }

    pub fn touch(&mut self) {
        self.stamp = self.stamp.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.cracks.clear();
        self.went.clear();
        self.touch();
    }

    // How high the rubble reaches at (x, y), as it lies now.
    pub fn top(&self, x: f64, y: f64) -> Option<f64> {
        let mut high = None;
        for r in self.list.iter() {
            let far = (r.spec.w + r.spec.d) * 0.5 + RUNS_OUT;
            if (x - r.x).abs() > far || (y - r.y).abs() > far {
                continue;
            }
            if let Some(z) = r.top(x, y, r.heaped()) {
                high = Some(z.max(high.unwrap_or(z)));
            }
        }
        high
    }

    // Is (x, y) on one?
    pub fn over(&self, x: f64, y: f64) -> bool {
        self.list.iter().any(|r| r.over(x, y, 10.0))
    }

    // What of them stands in chunk (cx, cy) goes in with its obstacles.
    pub fn stand_in(&self, cx: i32, cy: i32, obs: &mut Vec<Obstacle>) {
        for r in self.list.iter() {
            r.stand_in(cx, cy, obs);
        }
    }

    // Those whose house the edits leave standing go (`undo`).
    pub fn agree(&mut self, e: &Edits) {
        let count = self.list.len();
        self.list.retain(|r| !r.stands_again(e));
        if self.list.len() < count {
            self.touch();
        }
    }

    // One more; if there are too many, the farthest of the others from (x, y) goes: answers where it was.
    fn add(&mut self, r: Ruin, x: f64, y: f64) -> Option<(f64, f64)> {
        let mut went = None;
        if self.list.len() >= collapse::MOST {
            let mut far = -1.0;
            let mut at = 0;
            for i in 0..self.list.len() {
                let (dx, dy) = (self.list[i].x - x, self.list[i].y - y);
                if dx * dx + dy * dy > far {
                    far = dx * dx + dy * dy;
                    at = i;
                }
            }
            let r = self.list.remove(at);
            went = Some((r.x, r.y));
            self.went.push((r.x, r.y, r.was.filter(|_p| r.placed)));
        }
        self.list.push(r);
        self.touch();
        went
    }
}

// What a house's outer walls are made of; None: no blow breaks them, and it never comes down.
pub fn stuff_of(s: &HouseSpec) -> Option<u8> {
    if worldgen::civic::fixed(s.civic) || worldgen::civic::park(s.civic) {
        return None;
    }
    crate::breakwall::outer_stuff(s)
}

impl World {
    // Can this house be razed: are the edits of this world, and is there room for one more change when the other houses that crack have had theirs?
    pub fn may_raze(&self, s: &HouseSpec) -> bool {
        let e = &self.edits;
        let ours = e.world.len() == self.seed.len && e.world.as_bytes() == &self.seed.name[..self.seed.len] && e.organic == self.organic;
        let others = self.ruins.cracks.iter().filter(|c| c.spec.lcx != s.lcx || c.spec.lcy != s.lcy).count();
        e.is_empty() || (ours && e.removals.len() + e.places.len() + others + 1 <= edits::MAX_EDITS)
    }

    // The house that is about to come down after `left` seconds of cracking, unless it cracks already. False: it never does.
    pub fn crack(&mut self, s: &HouseSpec, left: f64) -> bool {
        if stuff_of(s).is_none() {
            return false;
        }
        if !self.ruins.cracks.iter().any(|c| c.spec.lcx == s.lcx && c.spec.lcy == s.lcy) {
            if !self.may_raze(s) {
                return false;
            }
            self.ruins.cracks.push(Crack { spec: *s, left: left });
        }
        true
    }

    // `dt` seconds go by for the houses that crack and those on their way down. (One that a chunk still has as it stood waits until that is made again, so
    // that it is never seen twice.)
    pub fn ruins_step(&mut self, dt: f64) {
        for c in self.ruins.cracks.iter_mut() {
            c.left -= dt;
        }
        let list = &self.ruins.list;
        self.ruins.within.retain(|p| list.iter().any(|r| r.spec.lcx == p.x && r.spec.lcy == p.y && !r.lies()));
        for i in 0..self.ruins.list.len() {
            let (age, x, y) = (self.ruins.list[i].age, self.ruins.list[i].spec.lcx, self.ruins.list[i].spec.lcy);
            if !self.ruins.list[i].bare && !self.drawn_yet(x, y) {
                self.ruins.list[i].bare = true;
            }
            if age >= collapse::TAKES || age <= 0.0 && !self.ruins.list[i].bare {
                continue;
            }
            self.ruins.list[i].age = (age + dt).min(collapse::TAKES);
            if age + dt >= collapse::TAKES {
                self.ruins.touch();
            }
        }
    }

    // One whose cracking is over: it is to be razed now.
    pub fn crack_over(&mut self) -> Option<HouseSpec> {
        for i in 0..self.ruins.cracks.len() {
            if self.ruins.cracks[i].left <= 0.0 {
                return Some(self.ruins.cracks.remove(i).spec);
            }
        }
        None
    }

    // Is the chunk that draws the house of this lot still to be made again without it?
    pub fn drawn_yet(&self, x: f64, y: f64) -> bool {
        let (cx, cy) = match self.ruins.list.iter().find(|r| r.spec.lcx == x && r.spec.lcy == y) {
            Some(r) => r.own,
            None => (chunk_of(x), chunk_of(y)),
        };
        match self.get(cx, cy) {
            Some(i) => self.slots[i].stale,
            None => false,
        }
    }

    // The heap that house `s` would leave as it stands now, with the pieces broken out of its walls so far.
    pub(crate) fn ruin_of(&mut self, s: &HouseSpec, stuff: u8) -> Ruin {
        let (x, y) = town::house_centre(s);
        let mut own = (chunk_of(x), chunk_of(y));
        for (spec, cx, cy) in things::house_specs_near(self, x, y, 2.0).iter() {
            if spec.lcx == s.lcx && spec.lcy == s.lcy {
                own = (*cx, *cy);
            }
        }
        let mut holes: Vec<Cut> = Vec::new();
        for h in self.doors.holes.iter() {
            if h.left <= 0.0 && h.lot_x == s.lcx && h.lot_y == s.lcy {
                holes.push(h.cut);
            }
        }
        let forts = self.doors.forts.iter().filter(|f| f.lot_x == s.lcx && f.lot_y == s.lcy).copied().collect();
        let ctx = Ctx::new(&self.seed, &mut self.cache, chunk_of(s.lcx), chunk_of(s.lcy));
        let mut foot = s.base;
        for k in 0..4 {
            let a = s.shift + (if k % 2 == 0 { -0.5 } else { 0.5 }) * s.w;
            let f = s.front_b - (if k / 2 == 0 { 0.0 } else { s.d });
            let (px, py) = to_world(s, a, f);
            foot = foot.min(ctx.ground(px, py));
        }
        let roof = town::far_rise(s);
        Ruin { spec: *s, x: x, y: y, foot: foot - 10.0, stuff: stuff, placed: false, was: None, forts: forts, age: 0.0, told: FALLS, holes: holes, high: collapse::heap(s.top() - s.base + 0.5 * roof), seed: hash_int(s.lcx.floor() as i32, s.lcy.floor() as i32), own: own, bare: false }
    }

    // The house comes down. It is a house gone from the edits from now on, and what is kept under its name goes (change_edits). `near`: where the player is.
    // False: it cannot, or the world takes no more changes.
    pub fn raze(&mut self, s: &HouseSpec, near: (f64, f64)) -> bool {
        let stuff = match stuff_of(s) {
            Some(k) => k,
            None => return false,
        };
        if !self.may_raze(s) {
            return false;
        }
        let mut e = self.edits.clone();
        if e.is_empty() {
            e.world.clear();
            for i in 0..self.seed.len {
                e.world.push(self.seed.name[i] as char);
            }
            e.organic = self.organic;
        }
        let mut r = self.ruin_of(s, stuff);
        let (x, y) = (r.x, r.y);
        let own = r.own;
        if let Some(i) = housewalk::find_plan(&self.plans, s) {
            let plan = self.plans.remove(i);
            self.ruins.within.push(plan);
        }
        let lines = e.places.len();
        let was = e.places.iter().find(|p| p.kind == edits::HOUSE && p.x == s.lcx && p.y == s.lcy).copied();
        e.places.retain(|p| p.kind != edits::HOUSE || p.x != s.lcx || p.y != s.lcy);
        let placed = e.places.len() < lines;
        r.placed = placed;
        r.was = was;
        if !placed {
            e.removals.push(edits::Removal { kind: edits::HOUSE, x: x, y: y, r: 1.5, line: 0 });
        }
        self.ruins.cracks.retain(|c| c.spec.lcx != s.lcx || c.spec.lcy != s.lcy);
        if let Some((gx, gy)) = self.ruins.add(r, near.0, near.1) {
            for c in self.slots.iter_mut() {
                if c.live && (chunk_of(gx) - c.cx).abs() <= 1 && (chunk_of(gy) - c.cy).abs() <= 1 {
                    c.stale = true;
                }
            }
        }
        if placed {
            // (the ground it was built on changes too)
            self.change_edits(e);
            return true;
        }
        let was: Vec<bool> = self.slots.iter().map(|c| c.stale).collect();
        if s.civic != 0 {
            // (what belongs to a public building is found farther round)
            self.change_edits(e);
        } else {
            let far = (s.w * s.w + s.d * s.d).sqrt() * 0.5 + ROUND;
            self.change_edits_in(e, Some([(x - far).min(s.lcx), (y - far).min(s.lcy), (x + far).max(s.lcx), (y + far).max(s.lcy)]));
        }
        // Only the chunk that draws it is made again at once, however near the player is. The others that know its walls lose them here, and their pictures
        // follow one by one.
        for i in 0..self.slots.len() {
            let (cx, cy) = (self.slots[i].cx, self.slots[i].cy);
            if !self.slots[i].live || (cx, cy) == own {
                continue;
            }
            if self.slots[i].stale && !was[i] {
                self.slots[i].stale = false;
                self.slots[i].repaint = true;
            }
            self.slots[i].obs.retain(|o| !o.house || o.lot_x != s.lcx || o.lot_y != s.lcy);
            if let Some(r) = self.ruins.list.last() {
                r.stand_in(cx, cy, &mut self.slots[i].obs);
            }
        }
        true
    }

    // The nearest house to (x, y) whose middle is within `far`.
    pub fn house_near(&mut self, x: f64, y: f64, far: f64) -> Option<HouseSpec> {
        let mut best = far * far;
        let mut found = None;
        for (s, _cx, _cy) in things::house_specs_near(self, x, y, far).iter() {
            let (hx, hy) = town::house_centre(s);
            let d = (hx - x) * (hx - x) + (hy - y) * (hy - y);
            if d < best {
                best = d;
                found = Some(*s);
            }
        }
        found
    }

    // The first house met from `eye` the way `dir`, at most `far` away.
    pub fn house_met(&mut self, eye: [f64; 3], dir: [f64; 3], far: f64) -> Option<HouseSpec> {
        let mut near: Vec<Obstacle> = Vec::new();
        self.obstacles_near(eye[0] + dir[0] * far * 0.5, eye[1] + dir[1] * far * 0.5, far * 0.5, &mut near);
        let mut best = 1.0;
        let mut met = None;
        for o in near.iter() {
            if o.house {
                let t = collide::sight_enter(o, eye, [dir[0] * far, dir[1] * far, dir[2] * far], false);
                if t < best {
                    best = t;
                    met = Some((o.x, o.y));
                }
            }
        }
        met.and_then(|(x, y)| self.house_near(x, y, 2.0))
    }
}

impl Game {
    // The console's word `raze`: the house one looks at (from `eye` the way `dir`), or the nearest to X Y, comes down. `cracks`: with its seconds of warning.
    // `lies`: it is rubble at once.
    pub fn raze_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let mut at: Vec<f64> = Vec::new();
        let (mut cracks, mut lies) = (false, false);
        for w in arg.split_whitespace() {
            match w {
                "cracks" => cracks = true,
                "lies" => lies = true,
                _ => match w.parse::<f64>() {
                    Ok(v) => at.push(v),
                    Err(_) => return "raze, raze X Y (cracks, lies)".to_string(),
                },
            }
        }
        let house = if at.len() == 2 { self.world.house_near(at[0], at[1], 900.0) } else { self.world.house_met(eye, dir, 4000.0) };
        let s = match house {
            Some(s) => s,
            None => return "no house there".to_string(),
        };
        if stuff_of(&s).is_none() {
            return "that one stands for good".to_string();
        }
        if cracks {
            return if self.world.crack(&s, collapse::CRACKS) { "it cracks".to_string() } else { "this world takes no more changes".to_string() };
        }
        if !self.world.raze(&s, (eye[0], eye[1])) {
            return "this world takes no more changes".to_string();
        }
        if lies {
            let last = self.world.ruins.list.len() - 1;
            self.world.ruins.list[last].age = collapse::TAKES;
            self.world.ruins.list[last].told = LANDED;
        }
        let what = if stuff_of(&s) == Some(breaking::SIDING) { "wooden " } else { "" };
        format!("a {}house of {} x {} m comes down", what, (s.w * 0.03).round() as i64, (s.d * 0.03).round() as i64)
    }
}
