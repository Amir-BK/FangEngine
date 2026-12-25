// swim - swimming (FANG_SEA=1, docs/design/water.md): in from the beach and out again, the way there and back, stamina and drowning,
// the hands that are busy, foes who stop at the shore, climbing out of lakes and a river, and the switch off. Lakes and the river are
// those of the first seed (rivercheck places).

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_C, KEY_R, KEY_THRUST, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use survival::foe;
use survival::item;
use survival::needs;
use survival::senses::Mind;
use worldgen::island;
use worldlib::character::{SWIM_DEPTH, SWIM_IN, SWIM_OUT, SWIM_SPEED};
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, new_game, survival, survival_mut, Check};

const STEP: f32 = 0.05; // seconds a frame: the long ways take a third of the frames
const LAKES: [[f64; 2]; 2] = [[19000.0, 8000.0], [8000.0, -22000.0]];
const RIVER: [f64; 4] = [-33143.8, 2502.8, -33346.0, 2258.4]; // a stretch of its middle line
const FALL: [f64; 4] = [30035.0, -128987.0, 0.634, -0.773]; // a deep spot of a river, and the way across it there

fn keys(k: u64, buttons: u8) -> Input {
    let mut i = Input::idle(STEP);
    i.keys = k;
    i.buttons = buttons;
    i
}

// The camera looks along (dx, dy), so that "up" goes there.
fn face(g: &mut Game, dx: f64, dy: f64) {
    g.boom.yaw = atan2(-(dx as f32), -(dy as f32));
}

// Frames with nobody else about.
struct Track {
    rise: f64,  // the most the feet, or what is drawn, rose or fell in a frame
    frames: i32,
}

impl Track {
    fn new() -> Track {
        Track { rise: 0.0, frames: 0 }
    }

    fn alone(&mut self, g: &mut Game, i: &Input) {
        survival_mut(g).foes.list.clear();
        let (z, d) = (g.ch.z, g.ch.drawn_z());
        frame(g, i);
        self.rise = self.rise.max((g.ch.z - z).abs()).max((g.ch.drawn_z() - d).abs());
        self.frames += 1;
    }
}

fn over(g: &Game) -> f64 {
    g.world.water_over(g.ch.x, g.ch.y)
}

fn put(g: &mut Game, x: f64, y: f64) -> bool {
    let went = g.teleport(x, y, -PI / 2.0);
    survival_mut(g).foes.list.clear();
    frame(g, &keys(0, 0));
    went
}

// Where the still water is `deep` over the bed, going east from the shore.
fn east(g: &mut Game, deep: f64) -> f64 {
    let mut x = island::shore_on_ray(&g.world.seed, 1.0, 0.0) - 200.0;
    g.world.stream((x / 1000.0).floor() as i32, 0, 2, 0);
    while g.world.water_over(x, 0.0) < deep {
        x += 10.0;
        g.world.stream((x / 1000.0).floor() as i32, 0, 2, 0);
    }
    x
}

fn switch_off(c: &mut Check) {
    let mut g = new_game();
    let shore = island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    put(&mut g, shore - 200.0, 0.0);
    let mut t = Track::new();
    face(&mut g, 1.0, 0.0);
    let mut swam = false;
    let mut low = 0.0f64;
    for _i in 0..300 {
        t.alone(&mut g, &keys(KEY_UP, 0));
        swam = swam || g.ch.swimming || g.ch.drawn_z() != g.ch.z;
        low = low.max(g.world.water(g.ch.x, g.ch.y) - g.ch.z);
    }
    c.line(!swam && low <= 25.0 && g.ch.x > shore, &format!("switch off: one wades {:.0} deep at the most and never swims", low));
}

fn beach(c: &mut Check) {
    let mut g = new_game();
    g.set_sea(true);
    let shore = island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    let dry = put(&mut g, shore - 200.0, 0.0);
    c.line(dry && !g.ch.swimming && over(&g) < 0.0, "the beach: dry ground");
    face(&mut g, 1.0, 0.0);
    let mut t = Track::new();
    let mut at = 0.0;
    let mut slow = true;
    let mut pace = [0.0f32; 3]; // wading in ankle, knee and chest deep water
    while !g.ch.swimming && t.frames < 2000 {
        t.alone(&mut g, &keys(KEY_UP, 0));
        at = over(&g);
        let d = at;
        for k in 0..3 {
            if d > 4.0 + 16.0 * (k as f64) && d < 10.0 + 16.0 * (k as f64) {
                pace[k] = g.ch.speed;
            }
        }
        slow = slow && (!g.ch.swimming || d > SWIM_IN);
    }
    c.line(g.ch.swimming && slow && at > SWIM_IN && at < SWIM_IN + 3.0, &format!("walking in, one swims from {:.1} deep", at));
    c.line(pace[0] > pace[1] && pace[1] > pace[2], &format!("and wades slower the deeper: {:.0}, {:.0}, {:.0} a second", pace[0], pace[1], pace[2]));
    for _i in 0..100 {
        t.alone(&mut g, &keys(KEY_UP, 0));
    }
    let surface = g.world.water(g.ch.x, g.ch.y);
    let below = surface - g.ch.drawn_z();
    c.line(g.ch.swimming && (surface - g.ch.z - SWIM_DEPTH).abs() < 0.01 && below > 20.0 && below < 60.0, &format!("the feet {:.0} under the still water, drawn {:.0} under it", surface - g.ch.z, below));
    c.line((g.ch.speed - SWIM_SPEED).abs() < 0.5, &format!("swimming at {:.0} a second", g.ch.speed));
    c.line(t.rise < 8.0, &format!("no more than {:.1} up or down in a frame on the way in", t.rise));
    face(&mut g, -1.0, 0.0);
    let mut out = Track::new();
    let mut left = 0.0;
    while g.ch.x > shore - 100.0 && out.frames < 2000 {
        let was = g.ch.swimming;
        out.alone(&mut g, &keys(KEY_UP, 0));
        if was && !g.ch.swimming {
            left = over(&g);
        }
    }
    c.line(!g.ch.swimming && left < SWIM_OUT && left > SWIM_OUT - 3.0, &format!("walking out, one stands from {:.1} deep", left));
    c.line(over(&g) < 0.0 && out.rise < 8.0 && g.ch.drawn_z() == g.ch.z, &format!("and is dry again, at most {:.1} up or down in a frame", out.rise));
}

fn far(c: &mut Check) {
    let mut g = new_game();
    g.set_sea(true);
    let start = east(&mut g, 60.0);
    let went = put(&mut g, start, 0.0);
    c.line(went && g.ch.swimming && g.ch.x == start && g.world.water(start, 0.0) - g.ch.drawn_z() < 60.0, "put into deep water, one swims at once");
    let mut t = Track::new();
    face(&mut g, 1.0, 0.0);
    while g.ch.x < start + 10000.0 && t.frames < 8000 {
        t.alone(&mut g, &keys(KEY_UP, 0));
    }
    let out = g.ch.x - start;
    face(&mut g, -1.0, 0.0);
    while g.ch.x > start && t.frames < 16000 {
        t.alone(&mut g, &keys(KEY_UP, 0));
    }
    let n = survival(&g).needs;
    c.line(out >= 10000.0 && g.ch.x <= start && g.ch.swimming, &format!("300 m out and back in {:.0} s", (t.frames as f32) * STEP));
    c.line(n.health == 100.0 && n.stamina == 100.0 && t.rise < 8.0, &format!("easy strokes cost nothing, and at most {:.1} up or down in a frame", t.rise));

    // fast: stamina, then slow, then water
    face(&mut g, 1.0, 0.0);
    let mut top = 0.0f32;
    for _i in 0..80 {
        t.alone(&mut g, &keys(KEY_UP | KEY_THRUST, 0));
        top = top.max(g.ch.speed);
    }
    let after = survival(&g).needs.stamina;
    c.line(top > 80.0 && (after - (100.0 - needs::SWIM_DRAIN * 4.0)).abs() < 1.0, &format!("fast is {:.0} a second and 4 s of it leave {:.0} stamina", top, after));
    let mut frames = 0;
    while survival(&g).needs.stamina > 0.0 && frames < 400 {
        t.alone(&mut g, &keys(KEY_UP | KEY_THRUST, 0));
        frames += 1;
    }
    let mut quiet = 0.0;
    while survival(&g).needs.health == 100.0 && quiet < 30.0 {
        t.alone(&mut g, &keys(KEY_UP | KEY_THRUST, 0));
        quiet += STEP as f64;
    }
    c.line(g.ch.speed < SWIM_SPEED + 1.0 && quiet > needs::DROWN_AFTER && quiet < needs::DROWN_AFTER + 2.0, &format!("with none one goes at {:.0}, and takes water only after {:.1} s", g.ch.speed, quiet));
    for _i in 0..200 {
        t.alone(&mut g, &keys(0, 0));
    }
    let n = survival(&g).needs;
    c.line(n.health > 60.0 && n.health <= 70.0 && n.stamina == 0.0, &format!("10 s on: health {:.0}, no stamina yet", n.health));
    let beach = island::shore_on_ray(&g.world.seed, 1.0, 0.0) - 200.0;
    put(&mut g, beach, 0.0);
    let had = survival(&g).needs.health;
    for _i in 0..200 {
        t.alone(&mut g, &keys(0, 0));
    }
    let n = survival(&g).needs;
    c.line(n.health == had && n.stamina > 99.0, "ashore it stops and the stamina comes back");
}

fn hands(c: &mut Check) {
    let mut g = new_game();
    g.set_sea(true);
    let start = east(&mut g, 100.0);
    put(&mut g, start, 0.0);
    {
        let s = survival_mut(&mut g);
        s.bag.add(item::PISTOL, 1);
        s.bag.add(item::AMMO_9, 20);
        for i in 0..s.bag.slots.len() {
            if let Some(k) = s.bag.slot(i) {
                if k.item == item::PISTOL {
                    s.hand = i;
                }
            }
        }
        s.needs.food = 50.0;
    }
    let mut t = Track::new();
    let mut used = 0;
    let mut posed = false;
    let mut crouched = 0.0f32;
    for i in 0..120 {
        let mut k = if i % 10 == 0 { KEY_R } else { 0 };
        if i == 5 {
            k |= KEY_C;
        }
        let b = if i % 2 == 0 { BUTTON_LEFT | BUTTON_RIGHT } else { 0 };
        t.alone(&mut g, &keys(k, b));
        for e in survival(&g).events.iter() {
            if e.kind == EventKind::Shot || e.kind == EventKind::Swing || e.kind == EventKind::Reload || e.kind == EventKind::Dry {
                used += 1;
            }
        }
        posed = posed || g.ch.arms.on || survival(&g).fight.held.is_some() || g.boom.zoom > 0.001;
        crouched = crouched.max(g.ch.crouch);
    }
    c.line(used == 0 && !posed && crouched == 0.0, &format!("swimming: {} shots, blows or reloads, nothing in hand, no aim, no crouch", used));
    let slot = survival(&g).bag.hotbar(0);
    let beans = {
        let s = survival_mut(&mut g);
        match slot {
            Some(i) => {
                s.bag.take(i);
            }
            None => {}
        }
        s.bag.add(item::BEANS, 1);
        s.bag.hotbar(0).is_some()
    };
    let food = survival(&g).needs.food;
    t.alone(&mut g, &keys(KEY_1, 0));
    c.line(beans && survival(&g).needs.food > food, "the hotbar still feeds");
    // what is dropped goes ashore
    let n = survival(&g).loot.ground.len();
    let mut slot = 0;
    {
        let s = survival_mut(&mut g);
        s.bag.add(item::BANDAGE, 1);
        for i in 0..s.bag.slots.len() {
            if let Some(k) = s.bag.slot(i) {
                if k.item == item::BANDAGE {
                    slot = i;
                }
            }
        }
    }
    survival_mut(&mut g).act(worldlib::survive::Action::Drop(slot));
    t.alone(&mut g, &keys(0, 0));
    let dry = {
        let s = survival(&g);
        s.loot.ground.len() > n && g.world.water_over(s.loot.ground[n].x, s.loot.ground[n].y) <= 0.0
    };
    c.line(dry, "what a swimmer lets go of lies on dry ground");
    // and dead, one floats
    survival_mut(&mut g).needs.health = 0.0;
    for _i in 0..60 {
        t.alone(&mut g, &keys(KEY_UP, 0));
    }
    let under = g.world.water(g.ch.x, g.ch.y) - g.ch.drawn_z();
    c.line(survival(&g).dead && g.ch.limp && under > 15.0 && under < 55.0, &format!("dead in the water, one floats {:.0} under the still level", under));
}

fn foes(c: &mut Check, kind: foe::FoeKind) {
    let mut g = new_game();
    g.set_sea(true);
    let edge = east(&mut g, SWIM_IN);
    put(&mut g, edge + 120.0, 0.0);
    {
        let z0 = g.world.footing(edge - 250.0, 0.0);
        let s = survival_mut(&mut g);
        for i in 0..4 {
            let y = -60.0 + 40.0 * (i as f64);
            s.foes.spawn(kind, edge - 250.0, y, z0, -PI / 2.0, Mind::Chase, false);
        }
    }
    let ids: Vec<u32> = survival(&g).foes.list.iter().map(|z| z.id).collect();
    let mut deepest = -1000.0f64;
    let mut under = 0.0f64;
    let mut nearest = 1.0e9f64;
    let mut head = 1.0e9f64; // the lowest any head (52 up, by its size) is over the still water
    let mut idle = [false; 4];
    let mut alive = 0;
    let mut bitten = false;
    for _i in 0..800 {
        frame(&mut g, &keys(0, 0));
        alive = 0;
        for z in survival(&g).foes.list.iter() {
            for k in 0..ids.len() {
                if z.id == ids[k] && z.alive() {
                    alive += 1;
                    deepest = deepest.max(g.world.water_over(z.x, z.y));
                    under = under.max(g.world.water(z.x, z.y) - z.z);
                    head = head.min(z.z + 52.0 * foe::def(z.kind).scale - g.world.water(z.x, z.y));
                    nearest = nearest.min(edge - z.x);
                    idle[k] = idle[k] || (z.rest > 0.0 && (z.mind == Mind::Idle || z.mind == Mind::Wander));
                }
            }
        }
        bitten = bitten || survival(&g).needs.health < 100.0;
    }
    let most = SWIM_IN * foe::def(kind).scale.min(1.0);
    c.line(alive == 4 && nearest < 350.0, &format!("four {}s come to within {:.0} of where swimming begins", foe::def(kind).name, nearest));
    c.line(deepest <= most + 0.01 && under <= most + 0.01 && head > 0.0 && !bitten, &format!("and no deeper than {:.1}: {:.1} at the most, heads {:.1} or more out, nobody bitten", most, deepest, head));
    c.line(idle[0] && idle[1] && idle[2] && idle[3], "in 40 s each has lost interest");
}

// From deep water at (x, y), straight along (dx, dy) until dry. The frames it took (0: it did not get out), the most up or down.
fn climb(g: &mut Game, x: f64, y: f64, dx: f64, dy: f64) -> (i32, f64) {
    // from near the shore on this side
    let mut d = 0.0;
    g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 3, 0);
    while g.world.water_over(x + dx * (d + 100.0), y + dy * (d + 100.0)) > 70.0 && d < 8000.0 {
        d += 100.0;
        g.world.stream(((x + dx * d) / 1000.0).floor() as i32, ((y + dy * d) / 1000.0).floor() as i32, 2, 0);
    }
    if !put(g, x + dx * d, y + dy * d) || !g.ch.swimming {
        return (0, 0.0);
    }
    face(g, dx, dy);
    let mut t = Track::new();
    while (g.ch.swimming || over(g) > 0.0) && t.frames < 1500 {
        t.alone(g, &keys(KEY_UP, 0));
    }
    (if t.frames < 1500 { t.frames } else { 0 }, t.rise)
}

fn shores(c: &mut Check) {
    let mut g = new_game();
    g.set_sea(true);
    g.world.set_relief(true);
    g.set_rivers(true);
    let ways: [[f64; 2]; 8] = [[1.0, 0.0], [0.7071, 0.7071], [0.0, 1.0], [-0.7071, 0.7071], [-1.0, 0.0], [-0.7071, -0.7071], [0.0, -1.0], [0.7071, -0.7071]];
    for k in 0..LAKES.len() {
        let (x, y) = (LAKES[k][0], LAKES[k][1]);
        let mut out = 0;
        let mut rise = 0.0f64;
        for w in 0..ways.len() {
            let r = climb(&mut g, x, y, ways[w][0], ways[w][1]);
            if r.0 > 0 {
                out += 1;
            }
            rise = rise.max(r.1);
        }
        c.line(out == 8 && rise < 8.0, &format!("lake at {:.0} {:.0}: {} of 8 shores climbed, at most {:.1} up or down in a frame", x, y, out, rise));
    }
    // most of a river is just shallow enough to stand in (45): waded over, from bank to bank
    let (x, y) = ((RIVER[0] + RIVER[2]) / 2.0, (RIVER[1] + RIVER[3]) / 2.0);
    let len = ((RIVER[2] - RIVER[0]) * (RIVER[2] - RIVER[0]) + (RIVER[3] - RIVER[1]) * (RIVER[3] - RIVER[1])).sqrt();
    let (ax, ay) = (-(RIVER[3] - RIVER[1]) / len, (RIVER[2] - RIVER[0]) / len); // across
    put(&mut g, x - ax * 600.0, y - ay * 600.0);
    face(&mut g, ax, ay);
    let mut t = Track::new();
    let mut deep = 0.0f64;
    let mut swam = false;
    while (g.ch.x - x) * ax + (g.ch.y - y) * ay < 600.0 && t.frames < 1500 {
        t.alone(&mut g, &keys(KEY_UP, 0));
        deep = deep.max(over(&g));
        swam = swam || g.ch.swimming;
    }
    c.line(t.frames < 1500 && !swam && deep > 40.0 && deep <= SWIM_IN && t.rise < 8.0, &format!("a river {:.0} deep is waded across, at most {:.1} up or down in a frame", deep, t.rise));
    // (12 a frame: one stands long before the edge there and runs up a bank as steep as 45 degrees)
    // where its level falls it is a little deeper in places, and there one swims; out on both banks
    let (x, y) = (FALL[0], FALL[1]);
    g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 2, 0);
    let deep = g.world.water_over(x, y);
    let a = climb(&mut g, x, y, FALL[2], FALL[3]);
    let b = climb(&mut g, x, y, -FALL[2], -FALL[3]);
    c.line(deep > SWIM_IN && a.0 > 0 && b.0 > 0 && a.1 < 12.0 && b.1 < 12.0, &format!("a river {:.1} deep in a spot: swum there and climbed out on both banks, at most {:.1} up or down in a frame", deep, a.1.max(b.1)));
    // the pools below the falls (flow.md): those that are deep enough are swum in, and left on both sides
    let mut falls: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    if let Some(net) = g.world.cache.network(&g.world.seed) {
        for s in net.segs.iter() {
            if s.lip > 0.0 {
                let (p, d) = s.brink();
                falls.push((p, d, s.brink_half()));
            }
        }
    }
    let (mut pools, mut looked, mut out, mut ways_out) = (0, 0, 0, 0);
    let mut rise = 0.0f64;
    for k in 0..falls.len() {
        if k % 5 != 0 {
            continue;
        }
        looked += 1;
        let (p, d, half) = falls[k];
        g.world.stream((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32, 2, 0);
        // the deepest place across it
        let mut best = (0.0f64, 0.0, 0.0);
        for a in 0..4 {
            for s in -8..9 {
                let (a, s) = (50.0 + 30.0 * (a as f64), (s as f64) / 8.0 * half);
                let (x, y) = (p[0] + a * d[0] - s * d[1], p[1] + a * d[1] + s * d[0]);
                let deep = g.world.water_over(x, y);
                if deep > best.0 {
                    best = (deep, x, y);
                }
            }
        }
        if best.0 <= SWIM_IN + 5.0 {
            continue;
        }
        pools += 1;
        // (30 a frame: the bank beside a ledge rises by the whole fall over one of the ground's cells)
        // straight at both banks, where rocks may lie, and slanting down the river
        let q = 0.7071;
        let ways = [[-d[1], d[0]], [d[1], -d[0]], [q * (d[0] - d[1]), q * (d[1] + d[0])], [q * (d[0] + d[1]), q * (d[1] - d[0])]];
        let mut ok = 0;
        for w in ways {
            survival_mut(&mut g).needs = survival::needs::Needs::new(); // (rested: so many pools would drown anybody)
            let r = climb(&mut g, best.1, best.2, w[0], w[1]);
            ok += (r.0 > 0) as i32;
            rise = rise.max(r.1);
        }
        ways_out += ok;
        out += (ok > 0) as i32;
        if ok == 0 {
            println!("      no way out of the pool at {:.0} {:.0}, {:.0} deep", best.1, best.2, best.0);
        }
    }
    c.line(pools * 3 >= looked && out == pools && ways_out * 3 >= pools * 8 && rise < 30.0, &format!("of {} falls {} have a pool to swim in, and one gets out of {}, by {} of {} ways tried, at most {:.1} up or down in a frame", looked, pools, out, ways_out, pools * 4, rise));
}

fn edge(c: &mut Check) {
    let mut g = new_game();
    g.set_sea(true);
    let mut x = island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    while island::sea_end(&g.world.seed, x, 0.0) < -300.0 {
        x += 100.0;
    }
    let went = put(&mut g, x, 0.0);
    face(&mut g, 1.0, 0.0);
    let mut t = Track::new();
    let mut most = -1.0e9f64;
    for _i in 0..300 {
        t.alone(&mut g, &keys(KEY_UP, 0));
        most = most.max(island::sea_end(&g.world.seed, g.ch.x, g.ch.y));
    }
    let r = (g.ch.x * g.ch.x + g.ch.y * g.ch.y).sqrt();
    let outward = (-(sin(g.ch.yaw) as f64) * g.ch.x - (cos(g.ch.yaw) as f64) * g.ch.y) / r;
    c.line(went && g.ch.swimming && most < -100.0 && outward < 0.1, &format!("at the end of the sea one is turned aside, {:.0} short of it, with the key still held", -most));
}

pub fn run(c: &mut Check) {
    switch_off(c);
    beach(c);
    far(c);
    hands(c);
    foes(c, foe::WALKER);
    foes(c, foe::FERAL);
    shores(c);
    edge(c);
}
