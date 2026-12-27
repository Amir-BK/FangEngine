// balance - how hard the nights are: `survivalcheck balance PLACE` plays nights 1, 2, 3 and 5 from 19:50 until dawn with a simple
// player at one of PLACES, in each of the ways of WAYS, and prints a line for each. Not a check: it passes nothing and fails nothing.
// Who has "made fast" barred every outer door and put two planks over every window of the ground floor before the night, and mends in
// the lulls of a siege.
// The player is no expert on purpose: it looks for the nearest zombie it can see four times a second, turns at 5 radians a second,
// does not lead its shots and does not know what comes from behind. tools/survival-balance.sh runs all places and adds them up.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_DOWN, KEY_UP};
use fang::math::{atan2, PI};
use survival::item;
use survival::needs::SWING_COST;
use survival::weapon;
use worldlib::character::{wrap_angle, LEVEL_TILT};
use worldlib::game::Game;
use worldlib::housewalk;
use worldlib::survive::{Action, EventKind};
use worldlib::survive_fortify::Fort;
use worldlib::housewalk::Cut;
use worldlib::town::HouseSpec;
use survival::siege;
use survival::structure::{self, MAX_PARTS};

use survival::bag::Cell;
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, DT, take_in_hand};

const PLACES: [(f64, f64); 8] = [(0.0, 0.0), (1500.0, 600.0), (-1700.0, 1300.0), (900.0, -2300.0), (2600.0, 2100.0), (-2500.0, -900.0), (3400.0, -700.0), (-600.0, 3300.0)];
const WAYS: [&str; 7] = ["idle outside", "idle indoors", "bat outside", "bat indoors", "pistol outside", "in a parked car", "bat, made fast"];
const MEND: f32 = 8.0; // seconds of a lull for one piece
const TURN: f32 = 5.0;

pub struct Player {
    think: f32,
    target: Option<u32>,
    resting: bool,
}

impl Player {
    pub fn new() -> Player {
        Player { think: 0.0, target: None, resting: false }
    }
}

// Puts the player on the ground floor of the nearest walk-in house, away from its walls.
fn go_inside(g: &mut Game) -> bool {
    let (px, py) = (g.ch.x, g.ch.y);
    let mut best = 1.0e12;
    let mut at = None;
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            for a in 1..8 {
                for f in 1..8 {
                    let (x, y) = housewalk::to_world(&h.spec, h.a0 + h.spec.w * (a as f64) / 8.0, h.f0 + h.spec.d * (f as f64) / 8.0);
                    let z = h.floor_z(0);
                    let (mut x1, mut y1) = (x, y);
                    let d = (x - px) * (x - px) + (y - py) * (y - py);
                    if d < best && h.indoors(x, y, z + 5.0) && !g.world.push_houses(&mut x1, &mut y1, 24.0, z) && (g.world.stand(x, y, z) - z).abs() < 1.0 {
                        best = d;
                        at = Some((x, y, z));
                    }
                }
            }
        }
    }
    if let Some((x, y, z)) = at {
        g.ch.x = x;
        g.ch.y = y;
        g.ch.z = z;
        return true;
    }
    false
}

fn pocket(g: &Game, what: item::ItemId) -> Option<Cell> {
    survival(g).bag.find(what)
}

// The keys and buttons of the next frame; turns the camera itself.
pub fn play(g: &mut Game, p: &mut Player, inside: bool) -> (u64, u8) {
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    p.think -= DT;
    if p.think <= 0.0 {
        p.think = 0.25;
        p.target = None;
        let mut near = 900.0;
        let mut scratch = Vec::new();
        for i in 0..survival(g).foes.list.len() {
            let z = survival(g).foes.list[i];
            let d = ((z.x - px) * (z.x - px) + (z.y - py) * (z.y - py)).sqrt();
            if z.alive() && d < near && g.world.sight_blocked([px, py, pz + 42.0], [z.x, z.y, z.z + 40.0], &mut scratch).is_none() {
                near = d;
                p.target = Some(z.id);
            }
        }
        if survival(g).needs.bleeding > 0 {
            if let Some(i) = pocket(g, item::BANDAGE) {
                survival_mut(g).act(Action::Use(i));
            }
        }
        // the pistol while it has rounds, then the bat
        let gun = match pocket(g, item::PISTOL) {
            Some(_) => survival(g).fight.loaded[weapon::PISTOL as usize] > 0 || survival(g).bag.count(item::AMMO_9) > 0,
            None => false,
        };
        let held = if gun { item::PISTOL } else { item::BAT };
        let _ = take_in_hand(survival_mut(g), held);
    }
    let id = match p.target {
        Some(id) => id,
        None => return (0, 0),
    };
    let mut z = None;
    for i in 0..survival(g).foes.list.len() {
        if survival(g).foes.list[i].id == id && survival(g).foes.list[i].alive() {
            z = Some(survival(g).foes.list[i]);
        }
    }
    let z = match z {
        Some(z) => z,
        None => return (0, 0),
    };
    let w = survival(g).weapon();
    let gun = weapon::def(w).gun;
    // a gun is laid from the camera, which stands to the side of the figure
    let (ex, ey) = if gun { (g.cam.x, g.cam.y) } else { (px, py) };
    let d = ((z.x - px) * (z.x - px) + (z.y - py) * (z.y - py)).sqrt();
    let stamina = survival(g).needs.stamina;
    if stamina < 16.0 {
        p.resting = true;
    } else if stamina > 70.0 {
        p.resting = false;
    }
    let away = p.resting && !inside && !gun && d < 300.0;
    let mut want = atan2(-((z.x - ex) as f32), -((z.y - ey) as f32));
    if away {
        want += PI;
    }
    let off = wrap_angle(want - g.boom.yaw);
    g.boom.yaw = wrap_angle(g.boom.yaw + off.max(-TURN * DT).min(TURN * DT));
    if away {
        return (KEY_UP, 0);
    }
    let left = wrap_angle(want - g.boom.yaw).abs();
    let mut keys = 0;
    let mut buttons = 0;
    if gun {
        buttons |= BUTTON_RIGHT;
        let far = ((z.x - ex) * (z.x - ex) + (z.y - ey) * (z.y - ey)).sqrt();
        let pitch = atan2((z.z + 38.0 - g.cam.alt) as f32, far as f32);
        g.boom.tilt -= (pitch - g.cam.pitch) * 0.2;
        if d < 550.0 && (left as f64) < 12.0 / d.max(30.0) && ((pitch - g.cam.pitch) as f64).abs() < 15.0 / far.max(30.0) {
            buttons |= BUTTON_LEFT;
        }
        if d < 170.0 && !inside {
            keys |= KEY_DOWN;
        }
    } else {
        g.boom.tilt = LEVEL_TILT;
        let def = weapon::def(w);
        let ready = survival(g).fight.cooldown <= 0.0 && stamina >= SWING_COST * def.stamina;
        if ready && d < def.reach * 0.95 && left < 0.4 {
            buttons |= BUTTON_LEFT;
        } else if d < 130.0 && !inside {
            keys |= KEY_DOWN;
        }
    }
    (keys, buttons)
}

// A piece on the outer face of an opening of the house whose lot is `lot`.
fn put_up(g: &mut Game, spec: &HouseSpec, q: &Cut, kind: u8) {
    let low = q.side == 0 || q.side == 2;
    let (u, v) = ((q.lo + q.hi) * 0.5, if low { q.t0 } else { q.t1 });
    let at = if q.along_i { housewalk::to_world(spec, u, v) } else { housewalk::to_world(spec, v, u) };
    let hp = structure::strength(kind, 2);
    g.world.add_fort(Fort { id: 0, lot_x: spec.lcx, lot_y: spec.lcy, kind: kind, cut: *q, low: low, stage: 2, hp: hp, whole: hp, planned: false, filled: [0; MAX_PARTS], progress: 0.0, on: kind == structure::BAR, x: at.0, y: at.1, z: (q.z0 + q.z1) * 0.5 });
}

// The house the player stands in, and what of it is to be made fast: the outer doors (a beam behind each) and the windows of the ground floor.
fn openings(g: &Game) -> Option<(usize, usize, Vec<Cut>)> {
    for (i, slot) in g.world.slots.iter().enumerate() {
        for (k, h) in slot.open.iter().enumerate() {
            if h.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) {
                let cuts = h.cuts.iter().filter(|q| q.side >= 0 && (q.door || q.floor == 0)).copied().collect();
                return Some((i, k, cuts));
            }
        }
    }
    None
}

// Puts up again the first of them that has been struck or is gone; where a door was, boards. True: there was one.
fn mend(g: &mut Game, (slot, k, cuts): &(usize, usize, Vec<Cut>)) -> bool {
    let spec = g.world.slots[*slot].open[*k].spec;
    let full = g.world.doors.full;
    for q in cuts.iter() {
        let gone = q.door && {
            let h = &g.world.slots[*slot].open[*k];
            h.doors.iter().any(|d| d.hp <= 0.0 && h.cuts[d.cut].lo == q.lo && h.cuts[d.cut].side == q.side && h.cuts[d.cut].floor == q.floor)
        };
        let kind = if gone { structure::PATCH } else if q.door { structure::BAR } else { structure::PLANKS };
        if q.door && !gone {
            let h = &mut g.world.slots[*slot].open[*k];
            let cuts = &h.cuts;
            match h.doors.iter_mut().find(|d| cuts[d.cut].lo == q.lo && cuts[d.cut].side == q.side && cuts[d.cut].floor == q.floor) {
                Some(d) if d.hp > 0.0 => {
                    d.open = false;
                    d.hp = d.hp.max(full);
                }
                _ => continue,
            }
        }
        let same = |f: &Fort| f.kind == kind && f.lot_x == spec.lcx && f.lot_y == spec.lcy && f.cut.side == q.side && f.cut.lo == q.lo && f.cut.floor == q.floor;
        match g.world.doors.forts.iter_mut().find(|f| same(f)) {
            Some(f) if f.hp >= f.whole => {}
            Some(f) => {
                f.hp = f.whole;
                f.stage = 2;
                return true;
            }
            None => {
                put_up(g, &spec, q, kind);
                return true;
            }
        }
    }
    false
}

fn night(place: usize, way: usize, n: u32) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    let (sx, sy) = g.start_place();
    g.teleport(sx + PLACES[place].0, sy + PLACES[place].1, 0.0);
    for _f in 0..200 {
        g.update(&input(0, 0));
    }
    let inside = way == 1 || way == 3 || way == 6;
    if inside && !go_inside(&mut g) {
        println!("BALANCE {} {} {} nohouse", place, way, n);
        return;
    }
    if let Some(s) = g.survival.as_mut() {
        s.set_clock(Some("19:50".to_string()), None);
        s.night.nights = n - 1;
        s.command("give", "bandage 3");
        if way >= 2 {
            s.command("give", "bat");
        }
        if way == 5 {
            s.bag.clear();
        }
        if way == 4 {
            s.command("give", "pistol");
            s.command("give", "ammo9 30");
        }
    }
    if way == 5 {
        let (x, y) = (g.ch.x, g.ch.y);
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, x, y, 0.0, 0, 0);
        }
    }
    let fast = if way == 6 { openings(&g) } else { None };
    if let Some(o) = &fast {
        let spec = g.world.slots[o.0].open[o.1].spec;
        for q in o.2.iter() {
            if q.door {
                for d in g.world.slots[o.0].open[o.1].doors.iter_mut() {
                    d.open = false;
                }
            }
            put_up(&mut g, &spec, q, if q.door { structure::BAR } else { structure::PLANKS });
        }
    }
    let mut mending = 0.0;
    let (mut sieges, mut ends) = (0, String::new());
    let mut p = Player::new();
    let mut low = 100.0f64;
    let mut blows = 0;
    let mut frames = 0;
    let mut shots = 0;
    let mut hits = 0;
    while !survival(&g).dead && survival(&g).night.lived == 0 && frames < 60000 {
        let (keys, buttons) = if way < 2 || way == 5 { (0, 0) } else { play(&mut g, &mut p, inside) };
        frame(&mut g, &input(keys, buttons));
        sieges += seen(&g, EventKind::SiegeBegins);
        for e in survival(&g).events.iter().filter(|e| e.kind == EventKind::SiegeOver) {
            ends.push_str(&format!(" {}", e.amount));
        }
        if let Some(o) = &fast {
            if survival(&g).course.as_ref().map_or(false, |c| c.rules.phase == siege::LULL) {
                mending += DT;
                if mending >= MEND {
                    mending = 0.0;
                    mend(&mut g, o);
                }
            } else {
                mending = 0.0;
            }
        }
        // food and water are another matter
        survival_mut(&mut g).needs.food = 80.0;
        survival_mut(&mut g).needs.water = 80.0;
        low = low.min(survival(&g).needs.health);
        blows += seen(&g, EventKind::Hurt);
        shots += seen(&g, EventKind::Shot) + seen(&g, EventKind::Swing);
        hits += seen(&g, EventKind::Hit);
        frames += 1;
    }
    let s = survival(&g);
    println!(
        "BALANCE {} {} {} {} low {} end {} kills {} hurt {} swings {} hits {} at {} sieges {} ends{}",
        place, way, n, if s.dead { "died" } else { "lived" }, low.ceil() as i64, s.needs.health.ceil() as i64, s.kills, blows, shots, hits, s.clock.label(), sieges, ends
    );
}

// Answers true when `balance` was asked for, and done.
pub fn asked() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 || args[1] != "balance" {
        return false;
    }
    let place = if args.len() > 2 { args[2].parse::<usize>().unwrap_or(0).min(PLACES.len() - 1) } else { 0 };
    for way in 0..WAYS.len() {
        println!("way {}: {}", way, WAYS[way]);
        for n in [1, 2, 3, 5] {
            night(place, way, n);
        }
    }
    true
}
