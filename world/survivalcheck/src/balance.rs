// balance - how hard the nights are: `survivalcheck balance PLACE` plays nights 1, 2, 3 and 5 from 19:50 until dawn with a simple
// player at one of PLACES, in each of the ways of WAYS, and prints a line for each. Not a check: it passes nothing and fails nothing.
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

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, DT};

const PLACES: [(f64, f64); 8] = [(0.0, 0.0), (1500.0, 600.0), (-1700.0, 1300.0), (900.0, -2300.0), (2600.0, 2100.0), (-2500.0, -900.0), (3400.0, -700.0), (-600.0, 3300.0)];
const WAYS: [&str; 6] = ["idle outside", "idle indoors", "bat outside", "bat indoors", "pistol outside", "in a parked car"];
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

fn pocket(g: &Game, what: item::ItemId) -> Option<usize> {
    let s = survival(g);
    for i in 0..s.bag.slots.len() {
        if let Some(k) = s.bag.slot(i) {
            if k.item == what {
                return Some(i);
            }
        }
    }
    None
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
            Some(i) if survival(g).fight.loaded[weapon::PISTOL as usize] > 0 || survival(g).bag.count(item::AMMO_9) > 0 => Some(i),
            _ => None,
        };
        if let Some(i) = if gun.is_some() { gun } else { pocket(g, item::BAT) } {
            survival_mut(g).hand = i;
        }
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

fn night(place: usize, way: usize, n: u32) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    let (sx, sy) = g.start_place();
    g.teleport(sx + PLACES[place].0, sy + PLACES[place].1, 0.0);
    for _f in 0..200 {
        g.update(&input(0, 0));
    }
    let inside = way == 1 || way == 3;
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
    let mut p = Player::new();
    let mut low = 100.0f64;
    let mut blows = 0;
    let mut frames = 0;
    let mut shots = 0;
    let mut hits = 0;
    while !survival(&g).dead && survival(&g).night.lived == 0 && frames < 60000 {
        let (keys, buttons) = if way < 2 || way == 5 { (0, 0) } else { play(&mut g, &mut p, inside) };
        frame(&mut g, &input(keys, buttons));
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
        "BALANCE {} {} {} {} low {} end {} kills {} hurt {} swings {} hits {} at {}",
        place, way, n, if s.dead { "died" } else { "lived" }, low.ceil() as i64, s.needs.health.ceil() as i64, s.kills, blows, shots, hits, s.clock.label()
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
