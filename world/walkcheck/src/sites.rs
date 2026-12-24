// The buildings with rooms that are no houses (worldlib/sites.rs): the figure walks up an airfield's control tower into the cab and down
// again, through a hangar's big door, into garden sheds, and from a farm's yard through a barn and out at its back door. The sizes they
// are checked against are written out here.
//   walkcheck sites      only these

use worldlib::housewalk::{self, HouseWalk};
use worldgen::civic::BARN;
use worldlib::sites::{CONTROL, HANGAR, SHED};
use worldlib::town::HouseSpec;

use crate::*;

// What is known of one: half its size, the thickness of its walls, its doorway (from, to), and the cab's half width.
struct Shape {
    ha: f64,
    hf: f64,
    t: f64,
    door: (f64, f64),
    cab: f64,
    back: f64, // half the doorway in the back, 0 for none
}

fn shape(s: &HouseSpec) -> Shape {
    if s.civic == CONTROL {
        Shape { ha: 160.0, hf: 160.0, t: 12.0, door: (-21.0, 21.0), cab: 208.0, back: 0.0 }
    } else if s.civic == HANGAR {
        Shape { ha: 550.0, hf: 400.0, t: 12.0, door: (-165.0, 165.0), cab: 0.0, back: 0.0 }
    } else if s.civic == BARN {
        Shape { ha: s.w * 0.5, hf: s.d * 0.5, t: 12.0, door: (-55.0, 55.0), cab: 0.0, back: 21.0 }
    } else {
        Shape { ha: 48.0, hf: 37.0, t: 4.0, door: (2.0, 42.0), cab: 0.0, back: 0.0 }
    }
}

struct Walker {
    spec: HouseSpec,
    sh: Shape,
    t: Tally,
    walls: u32, // frames with the figure in a wall
    cam: u32,   // frames with the camera in one, or left outside
    out: u32,   // frames in a row with the camera outside and the figure well inside
    steps: f64, // the largest change of height in a frame
}

impl Walker {
    fn new(s: &HouseSpec) -> Walker {
        Walker { spec: *s, sh: shape(s), t: Tally::new(), walls: 0, cam: 0, out: 0, steps: 0.0 }
    }

    fn floor(&self, k: usize) -> f64 {
        self.spec.level(k as i32) + GROUND_UP
    }

    // How far (a, f) at height z is inside the outer face of the walls (below 0: outside).
    fn depth(&self, a: f64, f: f64, z: f64) -> f64 {
        let up = self.sh.cab > 0.0 && z > self.floor(9) - 6.0;
        let (ha, hf) = if up { (self.sh.cab, self.sh.cab) } else { (self.sh.ha, self.sh.hf) };
        (ha - a.abs()).min(hf - f.abs())
    }

    fn at(&self, g: &Game) -> (f64, f64) {
        housewalk::to_local(&self.spec, g.ch.x, g.ch.y)
    }

    fn step(&mut self, g: &mut Game, i: &Input) {
        let z0 = g.ch.z;
        frame(g, i, &mut self.t);
        let (a, f) = self.at(g);
        let z = g.ch.z;
        let d = self.depth(a, f, z + 2.0);
        self.steps = self.steps.max((z - z0).abs());
        let door = |a: f64, f: f64, slack: f64| a > self.sh.door.0 + slack && a < self.sh.door.1 - slack && f > 0.0 || a.abs() < self.sh.back - slack && f < 0.0;
        if d > -9.0 && d < self.sh.t + 9.0 && !(door(a, f, 9.0) && z < self.floor(0) + 12.0) {
            self.walls += 1;
            self.t.note("figure in a wall", a, f, z - self.floor(0));
        }
        let (ca, cf) = housewalk::to_local(&self.spec, g.cam.x, g.cam.y);
        let cz = g.cam.alt;
        let c = self.depth(ca, cf, cz);
        let in_door = door(ca, cf, 0.0) && cz < self.floor(0) + 145.0;
        self.out = if d > self.sh.t + 48.0 && c < 0.0 { self.out + 1 } else { 0 };
        if (c > 0.0 && c < self.sh.t && !in_door && cz < self.top()) || self.out > 45 {
            self.cam += 1;
            self.t.note("camera in or beyond a wall", ca, cf, cz - self.floor(0));
        }
    }

    fn top(&self) -> f64 {
        self.floor(0) + if self.spec.civic == CONTROL { 1000.0 } else if self.spec.civic == HANGAR { 194.0 } else if self.spec.civic == BARN { 200.0 } else { 56.0 }
    }

    // Walks to a point of its frame. False if it gets stuck.
    fn go(&mut self, g: &mut Game, a: f64, f: f64) -> bool {
        let (x, y) = housewalk::to_world(&self.spec, a, f);
        let mut best = 1.0e12;
        let mut since = 0;
        loop {
            let (dx, dy) = (x - g.ch.x, y - g.ch.y);
            let d = (dx * dx + dy * dy).sqrt();
            if d < 7.0 {
                return true;
            }
            if d < best - 1.0 {
                best = d;
                since = 0;
            }
            since += 1;
            if since > 150 {
                let p = self.at(g);
                self.t.note("stuck", p.0, p.1, g.ch.z - self.floor(0));
                return false;
            }
            let want = atan2(-dx as f32, -dy as f32);
            let mut i = input(KEY_UP | KEY_THRUST);
            i.dx = (-wrap_angle(want - g.boom.yaw) / MOUSE_SENS).round() as i32;
            self.step(g, &i);
        }
    }

    // Walks a while straight towards a point, whatever is in the way.
    fn press(&mut self, g: &mut Game, a: f64, f: f64, frames: u32) {
        for _n in 0..frames {
            let (x, y) = housewalk::to_world(&self.spec, a, f);
            let want = atan2((g.ch.x - x) as f32, (g.ch.y - y) as f32);
            let mut i = input(KEY_UP);
            i.dx = (-wrap_angle(want - g.boom.yaw) / MOUSE_SENS).round() as i32;
            self.step(g, &i);
        }
    }

    fn on(&self, g: &Game, k: usize) -> bool {
        (g.ch.z - self.floor(k)).abs() < 1.5
    }

    fn done(&self, rep: &mut Report, what: &str) {
        for n in 0..self.t.first.len() {
            println!("{}", self.t.first[n]);
        }
        rep.line(self.walls == 0 && self.cam == 0, &format!("{}: figure in a wall in {} of {} frames, camera in or beyond one in {}", what, self.walls, self.t.frames, self.cam));
    }
}

fn walk_of<'a>(g: &'a Game, s: &HouseSpec) -> Option<&'a HouseWalk> {
    for i in 0..g.world.slots.len() {
        let c = &g.world.slots[i];
        for k in 0..c.open.len() {
            if c.live && c.open[k].spec.civic == s.civic && c.open[k].spec.lcx == s.lcx && c.open[k].spec.lcy == s.lcy {
                return Some(&c.open[k]);
            }
        }
    }
    None
}

// Before the door, on foot, with the rooms there.
fn stand(g: &mut Game, w: &mut Walker, out: f64) -> bool {
    let s = w.spec;
    let mid = (w.sh.door.0 + w.sh.door.1) * 0.5;
    let (x, y) = housewalk::to_world(&s, mid, s.front_b + out);
    g.teleport(x, y, 0.0);
    let yaw = atan2(s.fx as f32, s.fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.footing(x, y);
    g.boom = Boom::new(yaw);
    let mut n = 0;
    while n < 400 && (walk_of(g, &s).is_none() || n < 5) {
        frame(g, &input(0), &mut w.t);
        n += 1;
    }
    walk_of(g, &s).is_some()
}

// The nearest tower and hangar: in the chunks round the airfields one gets to from town to town.
fn find(g: &mut Game, code: u8) -> Option<HouseSpec> {
    let towns = g.towns_near();
    for n in 0..towns.len() {
        g.teleport(towns[n].1, towns[n].2, 0.0);
        if !g.teleport_airfield() {
            continue;
        }
        for _i in 0..60 {
            g.update(&input(0));
        }
        for i in 0..g.world.slots.len() {
            let c = &g.world.slots[i];
            for k in 0..c.lots.len() {
                if c.live && c.lots[k].civic == code {
                    return Some(c.lots[k]);
                }
            }
        }
    }
    None
}

// The box obstacle of a building, which cars and the aeroplane go by, stays as big as the building.
fn boxed(g: &Game, s: &HouseSpec) -> bool {
    for i in 0..g.world.slots.len() {
        for o in g.world.slots[i].obs.iter() {
            if g.world.slots[i].live && o.house && o.civic == s.civic && o.lot_x == s.lcx && o.lot_y == s.lcy {
                return o.hu.max(o.hv) >= s.w.max(s.d) * 0.5 - 0.1 && g.world.opened(o);
            }
        }
    }
    false
}

fn sees(g: &Game, s: &HouseSpec, p: (f64, f64, f64), q: (f64, f64, f64)) -> bool {
    let a = housewalk::to_world(s, p.0, p.1);
    let b = housewalk::to_world(s, q.0, q.1);
    let mut scratch = Vec::new();
    g.world.sight_blocked([a.0, a.1, p.2], [b.0, b.1, q.2], &mut scratch).is_none()
}

// In at a tower's door, up its nine flights, round the cab and down again.
fn check_tower(rep: &mut Report, rich: bool) {
    let mut g = new_game(false, true);
    g.world.set_rich(rich);
    println!("-- the control tower, {} look", if rich { "rich" } else { "plain" });
    let s = match find(&mut g, CONTROL) {
        Some(s) => s,
        None => return rep.line(false, "a control tower was found"),
    };
    let mut w = Walker::new(&s);
    let there = stand(&mut g, &mut w, 120.0);
    rep.line(there && boxed(&g, &s), "it has its rooms, and is still one box to a car and an aeroplane");
    let mut flights: Vec<((f64, f64), (f64, f64))> = Vec::new();
    if let Some(h) = walk_of(&g, &s) {
        for k in 0..9 {
            for n in 0..h.stairs.len() {
                let q = h.stairs[n];
                if q.floor == k {
                    let mid = (q.b.a0 + q.b.a1) * 0.5;
                    // even flights climb to the back, odd ones to the front
                    flights.push(if k % 2 == 0 { ((mid, q.b.f1 + 22.0), (mid, q.b.f0 - 24.0)) } else { ((mid, q.b.f0 - 22.0), (mid, q.b.f1 + 24.0)) });
                }
            }
        }
    }
    rep.line(flights.len() == 9, &format!("nine flights of stairs ({})", flights.len()));
    let mut ok = w.go(&mut g, 0.0, s.front_b - 40.0) && w.on(&g, 0);
    rep.line(ok, "in at the door");
    for k in 0..flights.len() {
        ok = ok && w.go(&mut g, (flights[k].0).0, (flights[k].0).1) && w.on(&g, k);
        ok = ok && w.go(&mut g, (flights[k].1).0, (flights[k].1).1) && w.on(&g, k + 1);
    }
    rep.line(ok, &format!("up to the cab ({} above the ground floor)", (g.ch.z - w.floor(0)).round() as i64));
    // against each side of the cab, over the shaft's own walls
    let mut kept = ok;
    for to in [(-400.0, 0.0), (-400.0, -400.0), (400.0, -400.0), (400.0, 0.0), (400.0, 400.0), (-400.0, 400.0)] {
        w.press(&mut g, to.0, to.1, 110);
        kept = kept && w.on(&g, 9);
    }
    let p = w.at(&g);
    rep.line(kept && p.0.abs() < 197.0 && p.1.abs() < 197.0, "its walls hold on every side");
    let eye = w.floor(9) + 55.0;
    let mut clear = 0;
    let mut shut = 0;
    for side in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let from = (side.0 * 150.0, side.1 * 150.0);
        let to = (side.0 * 900.0, side.1 * 900.0);
        clear += if sees(&g, &s, (from.0, from.1, eye), (to.0, to.1, eye)) { 1 } else { 0 };
        shut += if sees(&g, &s, (from.0, from.1, eye - 40.0), (to.0, to.1, eye - 40.0)) { 0 } else { 1 };
        shut += if sees(&g, &s, (from.0 * 0.8, from.1 * 0.8, w.floor(4) + 40.0), (to.0, to.1, w.floor(4) + 40.0)) { 0 } else { 1 };
    }
    rep.line(clear == 4 && shut == 8, &format!("one sees out over the field on {} sides, and not through the walls below ({} of 8)", clear, shut));
    // back over the free side of the cab to the last flight
    ok = ok && w.go(&mut g, 0.0, -150.0);
    for n in 0..flights.len() {
        let k = flights.len() - 1 - n;
        ok = ok && w.go(&mut g, (flights[k].1).0, (flights[k].1).1) && w.on(&g, k + 1);
        ok = ok && w.go(&mut g, (flights[k].0).0, (flights[k].0).1) && w.on(&g, k);
    }
    // round the open leaf of the front door
    ok = ok && w.go(&mut g, 0.0, s.front_b - 80.0) && w.go(&mut g, 0.0, s.front_b + 120.0);
    rep.line(ok && w.steps < 12.0, &format!("down again and out (at most {} up or down in a frame)", w.steps.round() as i64));
    w.done(rep, "the tower");
}

fn check_hangar(rep: &mut Report, rich: bool) {
    let mut g = new_game(false, true);
    g.world.set_rich(rich);
    println!("-- the hangar, {} look", if rich { "rich" } else { "plain" });
    let s = match find(&mut g, HANGAR) {
        Some(s) => s,
        None => return rep.line(false, "a hangar was found"),
    };
    let mut w = Walker::new(&s);
    let there = stand(&mut g, &mut w, 200.0);
    rep.line(there && boxed(&g, &s), "it has its rooms, and is still one box to a car and an aeroplane");
    let mut ok = w.go(&mut g, -130.0, 460.0) && w.go(&mut g, -130.0, 300.0) && w.go(&mut g, 0.0, 0.0) && w.on(&g, 0);
    rep.line(ok, "in through the big door");
    for to in [(-900.0, 0.0), (-900.0, -900.0), (900.0, -900.0), (900.0, 900.0), (450.0, 900.0)] {
        w.press(&mut g, to.0, to.1, 420);
        ok = ok && w.on(&g, 0);
    }
    let p = w.at(&g);
    rep.line(ok && p.0.abs() < 539.0 && p.1.abs() < 389.0, "its walls hold on every side");
    let z = w.floor(0) + 45.0;
    rep.line(sees(&g, &s, (0.0, 0.0, z), (0.0, 700.0, z)) && !sees(&g, &s, (300.0, 0.0, z), (300.0, 700.0, z)) && !sees(&g, &s, (0.0, 0.0, z), (0.0, 0.0, z + 500.0)), "one sees out at the door, not through a leaf or the roof");
    ok = ok && w.go(&mut g, 130.0, 300.0) && w.go(&mut g, 130.0, 460.0) && w.go(&mut g, 0.0, 520.0);
    // and against a leaf from outside
    ok = ok && w.go(&mut g, 400.0, 460.0);
    w.press(&mut g, 400.0, 0.0, 90);
    rep.line(ok && w.at(&g).1 > 409.0, "out again, and its wall holds from outside");
    w.done(rep, "the hangar");
}

// From the yard of a farm of the island in through the big door, round the barn and out at the back.
fn check_barn(rep: &mut Report, rich: bool) {
    let mut g = Game::with_options(6, true, true, true);
    g.world.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.enable_houses();
    g.world.set_rich(rich);
    println!("-- a barn, {} look", if rich { "rich" } else { "plain" });
    // one with a field beside it
    let seed = g.world.seed;
    let mut cache = worldgen::terrain::Cache::new();
    cache.air.on = true;
    cache.towns.organic = true;
    cache.ready_isle(&seed);
    let lot = match cache.laid(&seed).and_then(|net| net.lots.iter().find(|l| l.civic == BARN && l.ty % 4 != 0)) {
        Some(l) => *l,
        None => return rep.line(false, "a barn was found"),
    };
    g.teleport(lot.x, lot.y, 0.0);
    for _i in 0..300 {
        g.update(&input(0));
    }
    let s = match g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.lots.iter()).find(|s| s.civic == BARN && s.lcx == lot.x && s.lcy == lot.y) {
        Some(s) => *s,
        None => return rep.line(false, "the barn stands where its lot is"),
    };
    let mut w = Walker::new(&s);
    let (ha, hf) = (w.sh.ha, w.sh.hf);
    // (on the yard's gravel before the door)
    let there = stand(&mut g, &mut w, 240.0);
    rep.line(there && boxed(&g, &s), "it has its rooms, and is one box to a car and an aeroplane");
    let mut ok = w.go(&mut g, 0.0, hf + 40.0) && w.go(&mut g, 0.0, 40.0) && w.on(&g, 0);
    rep.line(ok, "from the yard in at the big door");
    for to in [(-130.0, 40.0), (-130.0, 70.0 - hf), (0.0, 75.0 - hf), (130.0, 70.0 - hf), (130.0, 40.0)] {
        ok = ok && w.go(&mut g, to.0, to.1) && w.on(&g, 0);
    }
    rep.line(ok, "round the hall, past the posts to either side of them");
    // against each side wall, and into the bales
    for to in [(-900.0, 40.0), (900.0, 40.0)] {
        w.press(&mut g, to.0, to.1, 200);
        let p = w.at(&g);
        ok = ok && w.on(&g, 0) && p.0.abs() < ha - 11.0;
        ok = ok && w.go(&mut g, 0.0, 40.0);
    }
    ok = ok && w.go(&mut g, -130.0, 75.0 - hf);
    w.press(&mut g, -ha, -hf, 200);
    let p = w.at(&g);
    let bales = !(p.0 < -ha + 84.0 && p.1 < -hf + 56.0);
    ok = ok && w.go(&mut g, -130.0, 75.0 - hf);
    rep.line(ok && bales, &format!("its walls and its bales hold (at {:.0} {:.0} against the bales)", p.0, p.1));
    ok = ok && w.go(&mut g, 0.0, 75.0 - hf) && w.go(&mut g, 0.0, -hf - 30.0) && w.go(&mut g, 0.0, -hf - 140.0);
    rep.line(ok && w.at(&g).1 < -hf - 100.0, "out at the back door");
    w.done(rep, "the barn");
}

fn check_sheds(rep: &mut Report, organic: bool) {
    let mut g = new_game(organic, true);
    g.world.set_rich(true);
    println!("-- garden sheds of the {} town", if organic { "organic" } else { "grid" });
    for _i in 0..500 {
        g.update(&input(0));
    }
    let mut sheds: Vec<HouseSpec> = Vec::new();
    let mut steep = 0;
    for i in 0..g.world.slots.len() {
        let c = &g.world.slots[i];
        for k in 0..c.open.len() {
            if c.live && c.open[k].spec.civic == SHED {
                sheds.push(c.open[k].spec);
            }
        }
        for o in c.obs.iter() {
            if c.live && c.inner && !o.house && o.hu == 48.0 && o.hv == 37.0 {
                steep += 1;
            }
        }
    }
    let mut got = 0;
    let mut blocked = 0;
    let tried = sheds.len().min(12);
    for n in 0..tried {
        let s = sheds[n];
        let mut w = Walker::new(&s);
        // from as near as its garden lets one stand
        if !stand(&mut g, &mut w, 34.0) || !boxed(&g, &s) {
            continue;
        }
        let mut ok = w.go(&mut g, 22.0, 10.0) && w.on(&g, 0) && w.go(&mut g, -20.0, 0.0) && w.on(&g, 0);
        for to in [(-26.0, 200.0), (-200.0, 0.0), (0.0, -200.0), (200.0, -26.0)] {
            w.press(&mut g, to.0, to.1, 40);
            ok = ok && w.on(&g, 0);
        }
        let p = w.at(&g);
        ok = ok && p.0.abs() < 36.0 && p.1.abs() < 25.0 && g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0);
        ok = ok && w.go(&mut g, 22.0, 8.0) && w.go(&mut g, 22.0, 70.0);
        if ok && w.walls == 0 && w.cam == 0 {
            got += 1;
        } else {
            blocked += 1;
            println!("      shed at {} {}: in and out {}", s.lcx.round() as i64, s.lcy.round() as i64, ok);
            for m in 0..w.t.first.len() {
                println!("{}", w.t.first[m]);
            }
        }
    }
    rep.line(tried >= 3 && got == tried, &format!("in at the door of {} of {} sheds, their walls hold, and out again ({} not; {} of {} here stand too steep for a floor)", got, tried, blocked, steep, steep + sheds.len()));
}

pub fn run(rep: &mut Report) {
    for rich in [false, true] {
        check_tower(rep, rich);
        check_hangar(rep, rich);
        check_barn(rep, rich);
    }
    check_sheds(rep, false);
    check_sheds(rep, true);
}

// Where the first ones stand, for tools/shot.sh.
pub fn list() {
    let mut g = new_game(false, true);
    g.world.set_rich(true);
    for _i in 0..400 {
        g.update(&input(0));
    }
    let mut all: Vec<HouseSpec> = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            if g.world.slots[i].open[k].spec.civic == SHED && all.len() < 6 {
                all.push(g.world.slots[i].open[k].spec);
            }
        }
    }
    for code in [CONTROL, HANGAR] {
        if let Some(s) = find(&mut g, code) {
            all.push(s);
        }
    }
    for n in 0..all.len() {
        let s = all[n];
        println!("code {} at {:.1} {:.1} base {:.1} front {:.3} {:.3}", s.civic, s.lcx, s.lcy, s.base, s.fx, s.fy);
    }
}
