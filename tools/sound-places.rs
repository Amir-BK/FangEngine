// sound-places - real places of the island as the rays hear them, for the page on which shots are compared (tools/sound-bench.html): what the walls round an
// ear give back in a room, a hall, a street and at a house wall, and how a sound from the next room and from outside gets to it with the door open and shut.
// One line of JSON a place, to stdout; tools/build-sound-bench.sh puts them into the page. `list`: every house looked at, to choose from.
#[path = "../world/worldvk/src/echoes.rs"]
mod echoes;

use fangecho::{Tracer, Ways};
use worldlib::doors::DoorAt;
use worldlib::flight::GU;
use worldlib::game::Game;
use worldlib::hearing;
use worldlib::housewalk::{to_local, to_world, HouseWalk};

const EAR: f64 = 50.0; // game units above the feet

fn look(g: &Game, ear: [f64; 3]) -> (hearing::Around, fangecho::Answer) {
    let a = hearing::around(&g.world, ear);
    let s = echoes::scene(&a);
    let mut t = Tracer::new(2400);
    t.begin([0.0; 3]);
    while !t.step(&s, 400) {}
    let answer = t.answer();
    (a, answer)
}

// `land` and `echo` lines as tools/sound-bench.rs reads them.
fn said(name: &str, g: &Game, ear: [f64; 3], more: &str) {
    let (_, a) = look(g, ear);
    let (t, from) = echoes::traced(&a, 1);
    let l = worldlib::sounding::lie(&g.world, ear[0], ear[1], ear[2]);
    let mut s = format!("traced {:.4} {:.4} {:.3} {:.0}", t.rest, t.after, t.long, t.damp);
    for i in 0..t.count {
        s.push_str(&format!(" {:.4} {:.4} {:.2} {:.0}", t.taps[i].late, t.taps[i].gain, from[i][0], t.taps[i].hz));
    }
    println!("{{\"id\":\"{}\",\"land\":\"{:.2} {:.2} {:.2} {:.2} {:.2}\",\"sky\":{:.2},\"traced\":\"{}\"{}}}", name, l[0], l[1], l[2], l[3], l[4], a.open, s, more);
}

// The houses about open their rooms as the game runs; nobody else is there.
fn settle(g: &mut Game) {
    for _ in 0..150 {
        if let Some(s) = g.survival.as_mut() {
            s.foes.list.clear();
        }
        let i = fang::host::Input::idle(1.0 / 60.0);
        g.update(&i);
    }
}

// The roomiest place of storey 0: (x, y), and how far its nearest wall is.
fn middle(h: &HouseWalk) -> (f64, f64, f64) {
    let mut best = (0.0, 0.0, 0.0);
    for i in 1..24 {
        for j in 1..24 {
            let a = h.a0 + (h.a1 - h.a0) * (i as f64) / 24.0;
            let f = h.f0 + (h.f1 - h.f0) * (j as f64) / 24.0;
            let mut d = 1.0e9f64;
            for w in &h.walls {
                if w.floor == 0 {
                    let x = (w.b.a0 - a).max(a - w.b.a1).max(0.0);
                    let y = (w.b.f0 - f).max(f - w.b.f1).max(0.0);
                    d = d.min((x * x + y * y).sqrt());
                }
            }
            if d > best.2 {
                best = (a, f, d);
            }
        }
    }
    let (x, y) = to_world(&h.spec, best.0, best.1);
    (x, y, best.2)
}

fn main() {
    let list = std::env::args().nth(1).map_or(false, |a| a == "list");
    let mut g = Game::with_options(6, true, true, true);
    g.enable_survival();
    if let Some(s) = g.survival.as_mut() {
        s.director.on = false;
    }
    let towns = g.towns_near();
    for (n, t) in towns.iter().enumerate().take(if list { 5 } else { 1 }) {
        g.teleport(t.1, t.2, 0.0);
        settle(&mut g);
        if list {
            println!("town {} at {:.0} {:.0}", n, t.1, t.2);
            for s in g.world.slots.iter() {
                for h in s.open.iter() {
                    let m = middle(h);
                    let (a, r) = look(&g, [m.0, m.1, h.floor_z(0) + EAR]);
                    println!("  civic {} storeys {} {:.0} x {:.0} m, clear {:.1} m, {} walls {} openings: open {:.2} rest {:.2} long {:.2} s damp {:.0} echoes {}", h.spec.civic, h.storeys, (h.a1 - h.a0) / GU, (h.f1 - h.f0) / GU, m.2 / GU, a.walls.len(), a.openings.len(), r.open, r.rest, r.long, r.damp, r.count);
                }
            }
            let (a, r) = look(&g, [g.ch.x, g.ch.y, g.ch.z + EAR]);
            println!("  in the street: {} walls: open {:.2} rest {:.3} long {:.2} s, echoes {}", a.walls.len(), r.open, r.rest, r.long, r.count);
            for e in r.echoes.iter().take(r.count) {
                println!("    {:.1} m {:.4} from {:.2} {:.2} {:.2} {:.0} Hz", e.late * 171.0, e.gain, e.from[0], e.from[1], e.from[2], e.hz);
            }
        }
    }
    if list {
        return;
    }
    let street = [g.ch.x, g.ch.y, g.ch.z + EAR];
    said("street", &g, street, "");
    // the roomiest hall, and the roomiest dwelling of one storey
    let (mut hall, mut room): (Option<([f64; 3], f64)>, Option<(usize, usize, f64)>) = (None, None);
    for (i, s) in g.world.slots.iter().enumerate() {
        for (k, h) in s.open.iter().enumerate() {
            let m = middle(h);
            if h.spec.civic != 0 && hall.map_or(true, |b| m.2 > b.1) {
                hall = Some(([m.0, m.1, h.floor_z(0) + EAR], m.2));
            }
            if h.spec.civic == 0 && h.storeys == 1 && room.map_or(true, |b| m.2 > b.2) && doorway(h, m).is_some() {
                room = Some((i, k, m.2));
            }
        }
    }
    if let Some((at, _)) = hall {
        said("hall", &g, at, "");
    }
    if let Some((i, k, _)) = room {
        let h = &g.world.slots[i].open[k];
        let m = middle(h);
        let z = h.floor_z(0) + EAR;
        let ear = [m.0, m.1, z];
        let (next, ahead) = match doorway(h, m) {
            Some(d) => d,
            None => return,
        };
        // from outside: three metres off the wall through which most comes (no neighbour's house in the way)
        let (a, f) = to_local(&h.spec, m.0, m.1);
        let off = 3.0 * GU;
        let scene = echoes::scene(&hearing::around(&g.world, ear));
        let (mut outside, mut most) = (ear, -1.0f32);
        for (oa, of) in [(h.a0 - off, f), (h.a1 + off, f), (a, h.f0 - off), (a, h.f1 + off)] {
            let (x, y) = to_world(&h.spec, oa, of);
            let got = scene.through([0.0; 3], [((x - ear[0]) / GU) as f32, ((y - ear[1]) / GU) as f32, 0.0]).0;
            if got > most {
                outside = [x, y, z];
                most = got;
            }
        }
        let mut more = String::new();
        for (name, open, at) in [("open", true, next), ("shut", false, next), ("outside", false, outside)] {
            for n in 0..g.world.slots[i].open[k].doors.len() {
                g.world.set_door(DoorAt { slot: i, house: k, n: n }, open);
            }
            let scene = echoes::scene(&hearing::around(&g.world, ear));
            let to = [((at[0] - ear[0]) / GU) as f32, ((at[1] - ear[1]) / GU) as f32, ((at[2] - ear[2]) / GU) as f32];
            let w = Ways::new(&scene).find(&scene, [0.0; 3], to);
            let straight = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
            let d = [to[0] / straight, to[1] / straight];
            // (turned so that the way to the door is ahead: x to the right, y ahead)
            let turn = |v: [f32; 2]| -> [f32; 2] { [-(v[0] * ahead[1] as f32 - v[1] * ahead[0] as f32), v[0] * ahead[0] as f32 + v[1] * ahead[1] as f32] };
            let (d, e) = (turn(d), turn([w.from[0], w.from[1]]));
            // today: dull and at 0.55 through an outer wall, and nothing at all is done to what is in the same house
            let (gain, hz) = if name == "outside" { (0.55, 850.0) } else { (1.0, 18000.0) };
            more.push_str(&format!(
                ",\"{}\":{{\"before\":\"{:.2} {:.2} NEAR {:.2} {:.0}\",\"traced\":\"{:.2} {:.2} NEAR {:.2} {:.0}\"}}",
                name, d[0] * straight, d[1] * straight, gain, hz, e[0] * w.long, e[1] * w.long, w.gain.sqrt(), w.hz
            ));
        }
        said("room", &g, ear, &more);
    }
    let far = towns[towns.len() - 1];
    g.teleport(far.1, far.2, 0.0);
    settle(&mut g);
    said("edge", &g, [g.ch.x, g.ch.y, g.ch.z + EAR], "");
}

// A place behind the nearest inner doorway with a door in it, out of the straight line, and the way (x, y) to the doorway.
fn doorway(h: &HouseWalk, m: (f64, f64, f64)) -> Option<([f64; 3], [f64; 2])> {
    let (a, f) = to_local(&h.spec, m.0, m.1);
    let mut best: Option<(f64, [f64; 3], [f64; 2])> = None;
    for d in &h.doors {
        let c = &h.cuts[d.cut];
        if c.side >= 0 || c.floor != 0 {
            continue;
        }
        let (along, across) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
        let (da, df) = if c.along_i { (along, across) } else { (across, along) };
        let far = ((da - a) * (da - a) + (df - f) * (df - f)).sqrt();
        if best.map_or(false, |b| b.0 <= far) {
            continue;
        }
        let beyond = if c.along_i { (df - f).signum() } else { (da - a).signum() } * 1.6 * GU;
        for aside in [1.8 * GU, -1.8 * GU, 1.2 * GU, -1.2 * GU] {
            let (pa, pf) = if c.along_i { (da + aside, df + beyond) } else { (da + beyond, df + aside) };
            let (x, y) = to_world(&h.spec, pa, pf);
            let (dx, dy) = to_world(&h.spec, da, df);
            let (p, q, z) = ([x, y, h.floor_z(0) + EAR], [dx, dy, h.floor_z(0) + EAR], h.floor_z(0) + EAR);
            // seen from the doorway, and not from the ear
            if h.inside_footprint(pa, pf) && h.sight_walls(q, p) >= 1.0 && h.sight_walls([m.0, m.1, z], p) < 1.0 && h.sight_walls([m.0, m.1, z], q) >= 0.98 {
                let l = ((dx - m.0) * (dx - m.0) + (dy - m.1) * (dy - m.1)).sqrt().max(1.0);
                best = Some((far, p, [(dx - m.0) / l, (dy - m.1) / l]));
                break;
            }
        }
    }
    best.map(|b| (b.1, b.2))
}
