// Doors: a house shows the same front door from afar and with its rooms; they begin shut, stop walkers and sight, and E works them;
// one does not shut on anybody; zombies that hunt somebody behind one beat it down; and all of it is kept when the house is unloaded.

use fang::batch::Batch;
use fang::host::{KEY_B, KEY_DOWN, KEY_E, KEY_UP};
use fang::math::atan2;
use survival::door;
use survival::foe;
use survival::needs::Needs;
use survival::senses::Mind;
use worldgen::colour::Look;
use worldlib::character::Boom;
use worldlib::chunk::build_with;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk};
use worldlib::survive::EventKind;
use worldlib::town::HouseSpec;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// Frames in which no zombie is about and nothing hurts.
pub fn quiet(g: &mut Game, keys: u64, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(keys, 0));
    }
}

pub fn house(g: &Game, at: DoorAt) -> &HouseWalk {
    &g.world.slots[at.slot].open[at.house]
}

// The front door of a house that has its rooms now.
pub fn front(g: &Game, spec: &HouseSpec) -> Option<DoorAt> {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if h.spec.lcx != spec.lcx || h.spec.lcy != spec.lcy {
                continue;
            }
            for n in 0..h.doors.len() {
                if h.cuts[h.doors[n].cut].front {
                    return Some(DoorAt { slot: i, house: k, n: n });
                }
            }
        }
    }
    None
}

// Sets the figure before a front door, `out` from the wall, facing the house.
pub fn stand(g: &mut Game, spec: &HouseSpec, out: f64) {
    let (x, y) = housewalk::to_world(spec, spec.door(), spec.front_b + out);
    let yaw = atan2(spec.fx as f32, spec.fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = spec.base + housewalk::GROUND_UP;
    g.boom = Boom::new(yaw);
    quiet(g, 0, 2);
}

// Inside, before the door.
fn stand_in(g: &mut Game, spec: &HouseSpec) {
    let (x, y) = housewalk::to_world(spec, spec.door(), spec.front_b - 40.0);
    let yaw = atan2(-spec.fx as f32, -spec.fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = spec.base + housewalk::GROUND_UP;
    g.boom = Boom::new(yaw);
    quiet(g, 0, 2);
}

pub fn prompt(g: &Game) -> String {
    match survival(g).use_prompt() {
        Some(s) => s,
        None => String::new(),
    }
}

// How far before the wall (above 0) or behind it the figure is.
pub fn before(g: &Game, spec: &HouseSpec) -> f64 {
    housewalk::to_local(spec, g.ch.x, g.ch.y).1 - spec.front_b
}

pub fn seen_through(g: &Game, spec: &HouseSpec) -> bool {
    let z = spec.base + housewalk::GROUND_UP + 40.0;
    let p = housewalk::to_world(spec, spec.door(), spec.front_b + 30.0);
    let q = housewalk::to_world(spec, spec.door(), spec.front_b - 30.0);
    let mut scratch = Vec::new();
    g.world.sight_blocked([p.0, p.1, z], [q.0, q.1, z], &mut scratch).is_none()
}

// What the triangles of the door's colour before a house's front wall cover: from, to along the wall; bottom, top.
pub fn door_box(b: &Batch, ox: f64, oy: f64, spec: &HouseSpec, col: fang::color::Color) -> [f64; 4] {
    let mut out: [f64; 4] = [1.0e9, -1.0e9, 1.0e9, -1.0e9];
    for t in 0..b.colors.len() {
        let mut near = b.colors[t].r == col.r && b.colors[t].g == col.g && b.colors[t].b == col.b;
        let mut p = [(0.0, 0.0); 3];
        for k in 0..3 {
            let v = b.positions[b.indices[t * 3 + k] as usize];
            let (a, f) = housewalk::to_local(spec, (v.x as f64) * 100.0 + ox, (v.z as f64) * 100.0 + oy);
            near = near && (a - spec.door()).abs() < 60.0 && (f - spec.front_b).abs() < 8.0;
            p[k] = (a, (v.y as f64) * 100.0);
        }
        if near {
            for k in 0..3 {
                out = [out[0].min(p[k].0), out[1].max(p[k].0), out[2].min(p[k].1), out[3].max(p[k].1)];
            }
        }
    }
    out
}

// The front doors of the houses with rooms round here, against those the same houses have when they are closed.
fn compare(g: &mut Game, tally: &mut (u32, u32, u32), open: bool) {
    let col = g.world.pal.door;
    let look = Look::new();
    for i in 0..g.world.slots.len() {
        if g.world.slots[i].open.is_empty() {
            continue;
        }
        let (cx, cy) = (g.world.slots[i].cx, g.world.slots[i].cy);
        let w = &mut g.world;
        let far = build_with(&w.seed, &mut w.cache, &look, &w.pal, cx, cy, true, true, false, &w.plans, &w.doors);
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            let spec = h.spec;
            if worldlib::sites::of_sites(spec.civic) {
                continue; // sites.rs here
            }
            tally.0 += 1;
            for n in 0..h.cuts.len() {
                let c = h.cuts[n];
                if c.front && ((c.lo + c.hi) * 0.5 - spec.door()).abs() < 0.5 && (c.hi - c.lo - 42.0).abs() < 0.01 {
                    tally.1 += 1;
                }
            }
            let mut near = Batch::new();
            g.world.draw_doors(h.cx, h.cy, spec.lcx, spec.lcy, &mut near);
            let a = door_box(&near, spec.lcx, spec.lcy, &spec, col);
            let b = door_box(&far.land, (cx as f64) * 1000.0, (cy as f64) * 1000.0, &spec, col);
            // open, neither has a door across its doorway
            let same = if open { a[1] - a[0] < 10.0 && b[1] < b[0] } else { (0..4).all(|n| (a[n] - b[n]).abs() < 0.6) };
            if same {
                tally.2 += 1;
            } else {
                println!("      not the same: lot {:.0} {:.0}, with its rooms {:.1}..{:.1} by {:.1}..{:.1}, closed {:.1}..{:.1} by {:.1}..{:.1}", spec.lcx, spec.lcy, a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]);
            }
        }
    }
}

fn check_same(c: &mut Check) {
    for organic in [false, true] {
        for rich in [false, true] {
            let mut g = new_game();
            g.world.set_organic(organic);
            g.world.set_rich(rich);
            let mut t = (0, 0, 0);
            let mut o = (0, 0, 0);
            quiet(&mut g, 0, 900);
            compare(&mut g, &mut t, false);
            crate::harness::set_all_doors(&mut g, true);
            quiet(&mut g, 0, 30);
            compare(&mut g, &mut o, true);
            println!("      {} town, {} look: {} houses, front door in its place {}, looks the same shut {}, open {}", if organic { "organic" } else { "grid" }, if rich { "rich" } else { "plain" }, t.0, t.1, t.2, o.2);
            c.line(t.0 >= 5 && t.1 == t.0 && t.2 == t.0 && o.2 == o.0, "a closed house has the front door it has with its rooms, shut and open");
        }
    }
}

// One house, all the way through.
fn check_use(c: &mut Check) {
    let mut g = Game::with_options(9, true, true, false); // it sees farther than the houses keep their rooms
    g.enable_survival();
    g.world.radius = 8;
    quiet(&mut g, 0, 900);
    let mut specs: Vec<HouseSpec> = Vec::new();
    let mut shut = true;
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            specs.push(h.spec);
            for n in 0..h.doors.len() {
                shut = shut && !h.doors[n].open && h.doors[n].swing == 0.0;
            }
        }
    }
    c.line(specs.len() >= 5 && shut, "a life begins with every door shut");
    let mut found: Option<HouseSpec> = None;
    let mut offered = 0;
    for n in 0..specs.len() {
        stand(&mut g, &specs[n], 40.0);
        if prompt(&g) == "Open door" {
            offered += 1;
            if found.is_none() {
                found = Some(specs[n]);
            }
        }
    }
    println!("      E offers to open the front door at {} of {}", offered, specs.len());
    c.line(offered == specs.len(), "before a front door E offers to open it");
    let spec = match found {
        Some(s) => s,
        None => return,
    };
    stand(&mut g, &spec, 40.0);
    c.line(!seen_through(&g, &spec), "a shut door stops sight");
    quiet(&mut g, KEY_UP, 90);
    c.line(before(&g, &spec) > 5.0, "and whoever walks into it");
    stand(&mut g, &spec, 40.0);
    quiet(&mut g, KEY_E, 1);
    let told = seen(&g, EventKind::Door) == 1;
    quiet(&mut g, 0, 25);
    let at = match front(&g, &spec) {
        Some(a) => a,
        None => return,
    };
    let d = house(&g, at).doors[at.n];
    c.line(told && d.open && d.swing == 1.0 && prompt(&g) == "Close door" && seen_through(&g, &spec), "E opens it");
    quiet(&mut g, KEY_UP, 60);
    let inside = before(&g, &spec);
    c.line(inside < -30.0 && survival(&g).player.indoors, "one walks in");
    // E held down for a while, as a finger does
    stand(&mut g, &spec, 40.0);
    let mut turns = 0;
    for _n in 0..15 {
        quiet(&mut g, KEY_E, 1);
        turns += seen(&g, EventKind::Door);
    }
    quiet(&mut g, 0, 1);
    let once = turns == 1 && !house(&g, at).doors[at.n].open;
    quiet(&mut g, KEY_E, 15);
    c.line(once && house(&g, at).doors[at.n].open, "E held down works it once");
    // a zombie in the doorway
    stand(&mut g, &spec, 40.0);
    let (zx, zy) = housewalk::to_world(&spec, spec.door(), spec.front_b - 6.0);
    survival_mut(&mut g).foes.spawn(foe::WALKER, zx, zy, spec.base + housewalk::GROUND_UP, 0.0, Mind::Wander, false);
    frame(&mut g, &input(0, 0));
    let blocked = prompt(&g) == "Doorway blocked";
    frame(&mut g, &input(KEY_E, 0));
    c.line(blocked && house(&g, at).doors[at.n].open, "it does not shut on somebody in the doorway");
    // from the inside, with the zombie gone
    stand(&mut g, &spec, 40.0);
    quiet(&mut g, KEY_E, 1);
    quiet(&mut g, 0, 25);
    let d = house(&g, at).doors[at.n];
    c.line(!d.open && d.swing == 0.0 && !seen_through(&g, &spec), "E shuts it");
    check_gaze(c, &mut g, &spec);
    check_bars(c, &mut g, &spec);
    check_bash(c, &mut g, &spec);
}

// The camera turned about while the figure stands: E works what is looked at.
fn check_gaze(c: &mut Check, g: &mut Game, spec: &HouseSpec) {
    stand(g, spec, 40.0);
    let yaw = g.ch.yaw;
    g.ch.yaw = yaw + 3.1;
    g.boom = Boom::new(yaw);
    quiet(g, 0, 1);
    let looked = prompt(g) == "Open door" && (g.ch.yaw - yaw - 3.1).abs() < 0.01;
    g.boom = Boom::new(yaw + 3.1);
    quiet(g, 0, 1);
    c.line(looked && prompt(g) == "", "E works the door the camera looks at, whichever way the figure stands");
}

// B bars a shut door: it takes two seconds of standing still, E takes the bars off, and struck they give out before the door.
fn check_bars(c: &mut Check, g: &mut Game, spec: &HouseSpec) {
    let at = match front(g, spec) {
        Some(a) => a,
        None => return,
    };
    stand(g, spec, 40.0);
    let outside = survival(g).bar_prompt();
    stand_in(g, spec);
    let offered = !outside && survival(g).bar_prompt();
    quiet(g, KEY_B, 1);
    quiet(g, 0, 60);
    let begun = survival(g).bar_progress().is_some() && house(g, at).doors[at.n].hp == door::HP;
    quiet(g, KEY_DOWN, 30);
    c.line(offered && begun && survival(g).bar_progress().is_none() && house(g, at).doors[at.n].hp == door::HP, "walking off ends barring a door");
    g.world.set_door(at, true);
    stand_in(g, spec);
    let open = house(g, at).doors[at.n].open && survival(g).bar_prompt();
    quiet(g, KEY_B, 1);
    quiet(g, 0, 130);
    let d = house(g, at).doors[at.n];
    c.line(open && !d.open && d.barred, "B at an open door shuts it and bars it");
    c.line(d.barred && d.hp == door::HP + door::BARS && !survival(g).bar_prompt() && prompt(g) == "Take the bars off", "B bars a shut door in two seconds");
    quiet(g, KEY_E, 1);
    quiet(g, 0, 1);
    let d = house(g, at).doors[at.n];
    c.line(!d.open && d.hp == door::HP && !d.barred && prompt(g) == "Open door", "E takes the bars off and leaves it shut");
    quiet(g, KEY_B, 1);
    quiet(g, 0, 130);
    g.world.hit_door(at, 1.0);
    quiet(g, 0, 1);
    quiet(g, KEY_E, 1);
    quiet(g, 0, 1);
    let d = house(g, at).doors[at.n];
    c.line(d.hp == door::HP && d.barred && !survival(g).bar_prompt(), "bars that have been struck cannot be used again");
    g.world.reset_doors();
    stand_in(g, spec);
    let at = match front(g, spec) {
        Some(a) => a,
        None => return,
    };
    quiet(g, KEY_B, 1);
    quiet(g, 0, 130);
    let mut worn = true;
    let mut held = Vec::new();
    for _n in 0..4 {
        g.world.hit_door(at, 5.0);
        quiet(g, 0, 1);
        worn = worn && (survival(g).bar_prompt() || held.len() == 3);
        quiet(g, KEY_B, 1);
        quiet(g, 0, 130);
        held.push(house(g, at).doors[at.n].hp);
    }
    println!("      a barred door struck for 5 and nailed up again, four times: {:?}", held);
    let whole = door::HP + door::BARS;
    c.line(worn && held == [whole - 1.0, whole - 2.0, whole - 3.0, whole - 8.0], "B nails a struck door up again, three times");
    // from the doorway itself, looking out and looking in
    let mut good = 0;
    for (n, key) in [(0, KEY_B), (1, KEY_B), (0, KEY_E), (1, KEY_E)] {
        g.world.reset_doors();
        g.world.set_door(at, true);
        stand(g, spec, -5.0);
        if n == 1 {
            let yaw = g.ch.yaw + 3.14159;
            g.boom = Boom::new(yaw);
            g.ch.yaw = yaw;
        }
        quiet(g, 0, 30);
        quiet(g, key, 1);
        quiet(g, 0, 150);
        let d = house(g, at).doors[at.n];
        let inside = before(g, spec) < -20.0;
        if !d.open && (key == KEY_E || (d.barred && inside)) {
            good += 1;
        } else {
            println!("      from the doorway, way {} key {}: open {} barred {} at {:.0}", n, key == KEY_B, d.open, d.barred, before(g, spec));
        }
    }
    c.line(good == 4, "E and B in the doorway step out of it first");
    // from the step before the door: in, shut and barred
    g.world.reset_doors();
    g.world.set_door(at, true);
    stand(g, spec, 32.0);
    quiet(g, 0, 30);
    let offered = survival(g).bar_prompt() && !survival(g).player.indoors;
    quiet(g, KEY_B, 1);
    quiet(g, 0, 170);
    let d = house(g, at).doors[at.n];
    println!("      from the step: offered {}, open {}, barred {}, at {:.0}", offered, d.open, d.barred, before(g, spec));
    c.line(offered && !d.open && d.barred && before(g, spec) < -20.0, "B on the step gets in and bars the door");
    g.world.reset_doors();
}

// A walker outside, the player in the hall behind the shut front door.
fn check_bash(c: &mut Check, g: &mut Game, spec: &HouseSpec) {
    let at = match front(g, spec) {
        Some(a) => a,
        None => return,
    };
    let hall = housewalk::to_world(spec, spec.door(), spec.front_b - 45.0);
    let porch = housewalk::to_world(spec, spec.door(), spec.front_b + 30.0);
    let floor = spec.base + housewalk::GROUND_UP;
    let mut hits = [0, 0];
    let mut took = 0.0;
    for turn in 0..2 {
        // first one that only wanders, then a hunter
        survival_mut(g).foes.list.clear();
        g.ch.place(hall.0, hall.1, 0.0);
        g.ch.z = floor;
        frame(g, &input(0, 0));
        let mind = if turn == 0 { Mind::Wander } else { Mind::Hunt };
        survival_mut(g).foes.spawn(foe::WALKER, porch.0, porch.1, floor, atan2(spec.fx as f32, spec.fy as f32), mind, turn == 1);
        for t in 0..1500 {
            survival_mut(g).needs = Needs::new();
            frame(g, &input(0, 0));
            hits[turn] += seen(g, EventKind::DoorHit);
            if seen(g, EventKind::DoorBroken) > 0 {
                took = (t as f64) / 60.0;
                break;
            }
            if turn == 0 && t > 600 {
                break;
            }
        }
    }
    println!("      blows on the door: {} from a wanderer, {} from a hunter, down after {:.1} s", hits[0], hits[1], took);
    c.line(hits[0] == 0, "a zombie that hunts nobody leaves a door alone");
    c.line(hits[1] == 6 && took > 10.5 && took < 14.0 && house(g, at).doors[at.n].hp <= 0.0, "a hunter beats it down: six blows, one every 2 s");
    c.line(seen_through(g, spec), "a broken door stops nothing");
    stand(g, spec, 40.0);
    c.line(prompt(g) == "", "and there is nothing left to work");
    // away, until the house is a closed one, and back
    quiet(g, 0, 1);
    let home = (g.ch.x, g.ch.y);
    let slot = (spec.lcx / 1000.0).floor() as i32;
    let row = (spec.lcy / 1000.0).floor() as i32;
    g.teleport(home.0 + 5700.0, home.1, 0.0);
    quiet(g, 0, 420);
    // (its chunk: a house at a curved street may have its middle in the next one)
    let far = (0..9).any(|k| match g.world.get(slot + k % 3 - 1, row + k / 3 - 1) {
        Some(i) => g.world.slots[i].open.is_empty() && g.world.slots[i].ajar == 1,
        None => false,
    });
    c.line(far, "from afar the closed house shows it gone");
    g.teleport(home.0, home.1, 0.0);
    quiet(g, 0, 420);
    let back = match front(g, spec) {
        Some(a) => house(g, a).doors[a.n].hp <= 0.0,
        None => false,
    };
    c.line(back, "and it still is on coming back");
    g.teleport(home.0 + 5700.0, home.1, 0.0);
    quiet(g, 0, 420);
    survival_mut(g).dead = true;
    frame(g, &input(fang::host::KEY_RESTART, 0));
    quiet(g, 0, 900);
    let mut ajar = 0;
    let mut open = 0;
    for i in 0..g.world.slots.len() {
        ajar += g.world.slots[i].ajar;
        for k in 0..g.world.slots[i].open.len() {
            for n in 0..g.world.slots[i].open[k].doors.len() {
                let d = &g.world.slots[i].open[k].doors[n];
                if d.open || d.hp < door::HP {
                    open += 1;
                }
            }
        }
    }
    c.line(!survival(g).dead && g.world.doors.list.is_empty() && ajar == 0 && open == 0, "a new life begins with every door whole and shut again");
}

// A hunter on the porch and the player at a front window, where it sees them: it still comes in by the door.
fn check_window(c: &mut Check) {
    let mut g = new_game();
    quiet(&mut g, 0, 900);
    let mut specs: Vec<(HouseSpec, f64)> = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            let mut best = 1.0e9;
            for n in 0..h.cuts.len() {
                let w = &h.cuts[n];
                let mid = (w.lo + w.hi) * 0.5;
                if !w.door && w.floor == 0 && w.side == 1 && (mid - h.spec.door()).abs() < (best - h.spec.door()).abs() {
                    best = mid;
                }
            }
            if best < 1.0e8 {
                specs.push((h.spec, best));
            }
        }
    }
    let mut tried = 0;
    let mut struck = 0;
    let mut saw = 0;
    for n in 0..specs.len().min(6) {
        let (spec, at) = specs[n];
        let floor = spec.base + housewalk::GROUND_UP;
        let (mut px, mut py) = housewalk::to_world(&spec, at, spec.front_b - 40.0);
        g.world.push_houses(&mut px, &mut py, 14.0, floor);
        survival_mut(&mut g).foes.list.clear();
        g.ch.place(px, py, 0.0);
        g.ch.z = floor;
        frame(&mut g, &input(0, 0));
        let porch = housewalk::to_world(&spec, spec.door(), spec.front_b + 30.0);
        survival_mut(&mut g).foes.spawn(foe::WALKER, porch.0, porch.1, floor, atan2(spec.fx as f32, spec.fy as f32), Mind::Hunt, true);
        tried += 1;
        let mut looked = false;
        for _t in 0..1200 {
            survival_mut(&mut g).needs = Needs::new();
            frame(&mut g, &input(0, 0));
            let s = survival(&g);
            looked = looked || (s.foes.list.len() > 0 && s.foes.list[0].sees);
            if seen(&g, EventKind::DoorHit) > 0 {
                struck += 1;
                break;
            }
        }
        if looked {
            saw += 1;
        }
    }
    println!("      somebody at a front window: {} of {} hunters on the porch beat on the door, {} saw them", struck, tried, saw);
    c.line(tried >= 5 && struck * 4 >= tried * 3, "a hunter at the door beats on it though somebody is at the window");
}

// Walking at a front door from outside, a little beside its middle, one gets in; without the guide many are held by the frame or a post.
fn led_in(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    for _n in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let mut tried = 0;
    let mut inside = 0;
    let mut starts = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            for n in 0..h.doors.len() {
                let cut = h.cuts[h.doors[n].cut];
                if !cut.front || starts.len() >= 40 {
                    continue;
                }
                let b = worldlib::doors::hole(&cut);
                let (ma, mf) = ((b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                let way = if cut.side == 0 || cut.side == 2 { -1.0 } else { 1.0 };
                for beside in [-22.0, 0.0, 22.0] {
                    let from = if cut.along_i { (ma + beside, mf + way * 170.0) } else { (ma + way * 170.0, mf + beside) };
                    let to = if cut.along_i { (ma + beside, mf) } else { (ma, mf + beside) };
                    let p = worldlib::housewalk::to_world(&h.spec, from.0, from.1);
                    let q = worldlib::housewalk::to_world(&h.spec, to.0, to.1);
                    starts.push((worldlib::doors::DoorAt { slot: i, house: k, n: n }, p, q));
                }
            }
        }
    }
    for i in 0..starts.len() {
        let (at, p, q) = starts[i];
        g.world.set_door(at, true);
        let yaw = fang::math::atan2(-(q.0 - p.0) as f32, -(q.1 - p.1) as f32);
        g.ch.place(p.0, p.1, yaw);
        g.boom.yaw = yaw;
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).needs.health = 100.0;
        tried += 1;
        for _n in 0..150 {
            frame(&mut g, &input(fang::host::KEY_UP, 0));
            survival_mut(&mut g).foes.list.clear();
            if g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) {
                inside += 1;
                break;
            }
        }
    }
    println!("      {} walks at front doors, up to 22 units beside the middle: {} got in", tried, inside);
    c.line(tried >= 15 && inside * 10 >= tried * 9, "one who walks at a door gets in");
}

pub fn run(c: &mut Check) {
    led_in(c);
    check_same(c);
    check_use(c);
    check_window(c);
}
