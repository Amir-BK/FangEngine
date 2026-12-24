// The control tower, the hangar and the garden sheds (worldlib/sites.rs) and a farm's barn (barn.rs): their doors begin shut and E works
// them as it does a house's, they show the same door from afar, and a hunter follows somebody in: up to the tower's cab, across the
// hangar, into the shed, under the barn's loft; with the door shut it beats it down first.

use fang::batch::Batch;
use fang::host::{KEY_E, KEY_UP};
use survival::needs::Needs;
use survival::senses::Mind;
use worldgen::civic::{BARN, LODGE};
use worldgen::colour::Look;
use worldlib::chunk::build_with;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{self, GROUND_UP};
use worldlib::sites::{self, CONTROL, HANGAR, SHED};
use worldlib::survive::EventKind;
use worldlib::town::HouseSpec;

use crate::doors::{before, door_box, front, house, prompt, quiet, seen_through, stand};
use crate::foes::{find, flat, spawn};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

fn name(code: u8) -> &'static str {
    if code == CONTROL {
        "the control tower"
    } else if code == HANGAR {
        "the hangar"
    } else if code == BARN {
        "a barn"
    } else if code == LODGE {
        "the ski lodge"
    } else {
        "a garden shed"
    }
}

// One of the kind with its rooms, the figure before it.
fn bring(g: &mut Game, code: u8) -> Option<HouseSpec> {
    let towns = g.towns_near();
    for n in 0..towns.len() {
        g.teleport(towns[n].1, towns[n].2, 0.0);
        if code != SHED && !g.teleport_airfield() {
            continue;
        }
        quiet(g, 0, 400);
        let mut got: Option<HouseSpec> = None;
        for i in 0..g.world.slots.len() {
            let c = &g.world.slots[i];
            for k in 0..c.lots.len() {
                if c.live && c.lots[k].civic == code {
                    got = Some(c.lots[k]);
                }
            }
            for k in 0..c.open.len() {
                if c.live && c.open[k].spec.civic == code {
                    got = Some(c.open[k].spec);
                }
            }
        }
        if let Some(s) = got {
            let p = housewalk::to_world(&s, s.door(), s.front_b + 40.0);
            g.teleport(p.0, p.1, 0.0);
            quiet(g, 0, 400);
            if front(g, &s).is_some() {
                return Some(s);
            }
        }
    }
    None
}

// A game on the island with its roads, and one of its barns, or its ski lodge, with its rooms, the figure before it.
fn bring_lot(code: u8) -> Option<(Game, HouseSpec)> {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.enable_survival();
    let lot = *g.world.cache.roads.as_ref()?.lots.iter().find(|l| l.civic == code)?;
    g.teleport(lot.x + lot.fx * (lot.d * 0.5 + 40.0), lot.y + lot.fy * (lot.d * 0.5 + 40.0), 0.0);
    quiet(&mut g, 0, 400);
    let s = *g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.lots.iter()).find(|s| s.civic == code && s.lcx == lot.x && s.lcy == lot.y)?;
    front(&g, &s)?;
    Some((g, s))
}

// The door with the rooms there and from afar.
fn alike(g: &mut Game, s: &HouseSpec, at: DoorAt) -> bool {
    let look = Look::new();
    let col = sites::wood(&g.world.pal, s);
    let (cx, cy) = (g.world.slots[at.slot].cx, g.world.slots[at.slot].cy);
    let w = &mut g.world;
    let far = build_with(&w.seed, &mut w.cache, &look, &w.pal, cx, cy, true, true, false, &w.plans, &w.doors);
    let mut near = Batch::new();
    g.world.draw_doors(s.lcx, s.lcy, s.lcx, s.lcy, &mut near);
    let a = door_box(&near, s.lcx, s.lcy, s, col);
    let b = door_box(&far.land, (cx as f64) * 1000.0, (cy as f64) * 1000.0, s, col);
    let both_gone = a[1] - a[0] < 10.0 && b[1] - b[0] < 10.0;
    let same = both_gone || (0..4).all(|n| (a[n] - b[n]).abs() < 1.6);
    if !same {
        println!("      not the same: near {:.1}..{:.1} by {:.1}..{:.1}, far {:.1}..{:.1} by {:.1}..{:.1}", a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]);
    }
    same && far.ajar == if house(g, at).doors[at.n].open { 1 } else { 0 }
}

fn check_door(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    let what = name(s.civic);
    let at = match front(g, s) {
        Some(a) => a,
        None => return c.line(false, "it has a door"),
    };
    stand(g, s, 40.0);
    let shut = !house(g, at).doors[at.n].open && prompt(g) == "Open door" && !seen_through(g, s) && alike(g, s, at);
    quiet(g, KEY_UP, 90);
    c.line(shut && before(g, s) > 5.0, &format!("{}: its door begins shut, stops sight and walkers, and looks the same from afar", what));
    stand(g, s, 40.0);
    quiet(g, KEY_E, 1);
    quiet(g, 0, 30);
    let open = house(g, at).doors[at.n].open && prompt(g) == "Close door" && seen_through(g, s) && alike(g, s, at);
    quiet(g, KEY_UP, 60);
    c.line(open && before(g, s) < -20.0 && survival(g).player.indoors, &format!("{}: E opens it and one walks in", what));
    // and from the inside, turned round to the door
    let deep = if s.civic == SHED { 40.0 } else { 45.0 };
    let (x, y) = housewalk::to_world(s, s.door(), s.front_b - deep);
    let yaw = fang::math::atan2(-(s.fx as f32), -(s.fy as f32));
    g.ch.place(x, y, yaw);
    g.ch.z = s.base + GROUND_UP;
    g.boom = worldlib::character::Boom::new(yaw);
    quiet(g, 0, 2);
    let offered = prompt(g) == "Close door";
    quiet(g, KEY_E, 1);
    quiet(g, 0, 30);
    c.line(offered && !house(g, at).doors[at.n].open && !seen_through(g, s), &format!("{}: E shuts it from the inside", what));
}

// Where somebody hides in it: the cab, the far end of the hangar, the shed's other half.
fn den(s: &HouseSpec) -> (f64, f64, f64) {
    let floor = s.base + GROUND_UP;
    let (a, f, z) = if s.civic == CONTROL { (150.0, 0.0, floor + 810.0) } else if s.civic == HANGAR { (-380.0, -200.0, floor) } else if s.civic == BARN { (-40.0, 70.0 - s.d * 0.5, floor) } else if s.civic == LODGE { (32.0, 60.0 - s.d * 0.5, floor) } else { (-28.0, 0.0, floor) };
    let p = housewalk::to_world(s, a, f);
    (p.0, p.1, z)
}

fn check_hunt(c: &mut Check, g: &mut Game, s: &HouseSpec, shut: bool) {
    let at = match front(g, s) {
        Some(a) => a,
        None => return,
    };
    g.world.set_door(at, !shut);
    quiet(g, 0, 40);
    let d = den(s);
    g.ch.place(d.0, d.1, 0.0);
    g.ch.z = d.2;
    quiet(g, 0, 2);
    let there = g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) && (g.ch.z - d.2).abs() < 2.0;
    let (x, y) = housewalk::to_world(s, s.door() - 20.0, s.front_b + if s.civic == SHED { 60.0 } else { 160.0 });
    let id = spawn(g, x, y, 0.0, Mind::Hunt, true);
    let mut hits = 0;
    let mut broken = 0;
    let mut got = -1;
    let mut last = (0.0, 0.0, 0.0);
    for t in 0..(if s.civic == CONTROL { 9000 } else { 3600 }) {
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
        survival_mut(g).dead = false;
        g.ch.x = d.0;
        g.ch.y = d.1;
        hits += seen(g, EventKind::DoorHit);
        broken += seen(g, EventKind::DoorBroken);
        if let Some(z) = find(g, id) {
            last = (z.x, z.y, z.z);
            if (z.z - d.2).abs() < 20.0 && flat(z.x, z.y, d.0, d.1) < 60.0 && g.world.indoors(z.x, z.y, z.z + 30.0) {
                got = t;
                break;
            }
        }
    }
    let p = housewalk::to_local(s, last.0, last.1);
    println!("      {}, door {}: {} blows, caught after {} s, zombie at {:.0} {:.0}, {:.0} up", name(s.civic), if shut { "shut" } else { "open" }, hits, if got < 0 { -1 } else { got / 60 }, p.0, p.1, last.2 - s.base - GROUND_UP);
    c.line(there && got >= 0 && (broken == 1) == shut, &format!("{}: a hunter {} somebody inside", name(s.civic), if shut { "beats the shut door down and gets to" } else { "follows" }));
}

// And out again: it stands in the hall, and somebody goes out to the yard behind.
fn check_way_out(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    let at = match front(g, s) {
        Some(a) => a,
        None => return,
    };
    g.world.set_door(at, true);
    quiet(g, 0, 40);
    let out = housewalk::to_world(s, 0.0, -s.d * 0.5 - 130.0);
    let z = g.world.footing(out.0, out.1);
    g.ch.place(out.0, out.1, 0.0);
    g.ch.z = z;
    quiet(g, 0, 2);
    let d = den(s);
    let id = spawn(g, d.0, d.1, 0.0, Mind::Hunt, true);
    survival_mut(g).foes.list.iter_mut().filter(|q| q.id == id).for_each(|q| q.z = d.2);
    let mut got = -1;
    for t in 0..3600 {
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
        survival_mut(g).dead = false;
        g.ch.x = out.0;
        g.ch.y = out.1;
        if let Some(q) = find(g, id) {
            if flat(q.x, q.y, out.0, out.1) < 60.0 && !g.world.indoors(q.x, q.y, q.z + 30.0) {
                got = t;
                break;
            }
        }
    }
    c.line(got >= 0, &format!("{}: a hunter follows somebody out of it (after {} s)", name(s.civic), if got < 0 { -1 } else { got / 60 }));
}

pub fn run(c: &mut Check) {
    for code in [CONTROL, HANGAR, SHED] {
        let mut g = new_game();
        if code == SHED {
            g.world.set_rich(true);
        }
        let s = match bring(&mut g, code) {
            Some(s) => s,
            None => {
                c.line(false, &format!("{} was found", name(code)));
                continue;
            }
        };
        check_door(c, &mut g, &s);
        check_hunt(c, &mut g, &s, false);
        check_hunt(c, &mut g, &s, true);
    }
    match bring_lot(BARN) {
        Some((mut g, s)) => {
            check_door(c, &mut g, &s);
            check_hunt(c, &mut g, &s, false);
            check_hunt(c, &mut g, &s, true);
            check_way_out(c, &mut g, &s);
        }
        None => c.line(false, "a barn was found"),
    }
}

// The ski lodge (lodge.rs): somebody hides behind the stair, by the back door (no inner door is on the way).
pub fn run_lodge(c: &mut Check) {
    match bring_lot(LODGE) {
        Some((mut g, s)) => {
            check_door(c, &mut g, &s);
            check_hunt(c, &mut g, &s, false);
            check_hunt(c, &mut g, &s, true);
            check_way_out(c, &mut g, &s);
        }
        None => c.line(false, "the ski lodge was found"),
    }
}
