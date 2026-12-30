// The sights' checks (worldlib's survive_sights.rs): the tap and what lowers the view, where the camera goes and what it looks at,
// shots from it, the field of view and the turning speed, the wheel and a reload, the way in and out, walls, the drawn gun, and the sights
// that are fitted (docs/design/arms.md, "What is fitted").

use fang::batch::Batch;
use fang::camera::Camera;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_2, KEY_C, KEY_I, KEY_R, KEY_THRUST, KEY_T, KEY_UP};
use fang::math::{atan2, cos, sin, tan, Vec3, PI};
use fang::rng::Rng;
use survival::fit;
use survival::foe;
use survival::item;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::weapon;
use worldlib::character::{Boom, LEVEL_TILT};
use worldlib::doors::DoorAt;
use worldlib::game::{Game, MOUSE_SENS};
use worldlib::housewalk::{to_local, to_world};
use worldlib::obstacle::Obstacle;
use worldlib::survive::{EventKind, CHEST};
use worldlib::survive_fight::Fight;
use worldlib::survive_held;
use worldlib::survive_hide::Hide;
use worldlib::survive_sights::{self, ZOOMS};
use worldlib::survive_window::Leap;

use crate::harness::{frame, input, new_game, seen, set_all_doors, survival, survival_mut, Check};
use crate::lens::{gap, nearest, BODY};

const GUNS: [u8; 12] = [weapon::PISTOL, weapon::SHOTGUN, weapon::SMG, weapon::RIFLE, weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER, weapon::AK, weapon::CARBINE, weapon::REVOLVER, weapon::SAWN_OFF, weapon::CROSSBOW];

fn give(g: &mut Game, what: &str) {
    let mut arg = what.to_string();
    arg.push_str(" 1");
    survival_mut(g).command("give", &arg);
}

// Fresh hands, a fresh body, nobody about, this gun loaded and in hand.
pub fn arm(g: &mut Game, w: u8) {
    let s = survival_mut(g);
    s.bag.clear();
    s.hand_from = None;
    s.needs = Needs::new();
    s.fight = Fight::new(1);
    s.foes.list.clear();
    s.sneaking = false;
    s.hide = None;
    s.leap = None;
    let name = match w {
        weapon::PISTOL => "pistol",
        weapon::SHOTGUN => "shotgun",
        weapon::RIFLE => "rifle",
        weapon::MOSIN => "mosin",
        weapon::GARAND => "garand",
        weapon::WINCHESTER => "winchester",
        weapon::SMG => "smg",
        // the newer ones: items and weapons count on from the AK's
        _ if w >= weapon::AK => item::WORDS[(item::AK + (w - weapon::AK)) as usize],
        _ => "knife",
    };
    give(g, name);
    if weapon::def(w).gun {
        survival_mut(g).fight.loaded[w as usize] = weapon::def(w).magazine;
    }
}

pub fn hold(g: &mut Game, frames: u32, keys: u64, buttons: u8) {
    for _f in 0..frames {
        for i in 0..survival(g).foes.list.len() {
            survival_mut(g).foes.list[i].stagger = 1.0;
        }
        frame(g, &input(keys, buttons));
    }
}

fn moved(g: &mut Game, dx: i32, dy: i32, wheel: i32, buttons: u8) {
    let mut i: Input = input(0, buttons);
    i.dx = dx;
    i.dy = dy;
    i.wheel = wheel;
    frame(g, &i);
}

// The button down for `frames` and let go.
fn click(g: &mut Game, frames: u32) {
    hold(g, frames, 0, BUTTON_RIGHT);
    hold(g, 1, 0, 0);
}

pub fn up(g: &Game) -> bool {
    survival(g).sights.up
}

// A new game in the street with the sights allowed, the gun in hand, having stood a moment.
pub fn fresh(w: u8) -> Game {
    let mut g = new_game();
    g.sights_on = true;
    hold(&mut g, 30, 0, 0);
    arm(&mut g, w);
    hold(&mut g, 2, 0, 0);
    g
}

// The sights up and the camera all the way there.
pub fn raise(g: &mut Game) {
    if !up(g) {
        click(g, 4);
    }
    hold(g, 30, 0, 0);
}

fn wide() -> u32 {
    Camera::new().fov_y.to_bits()
}

fn look(g: &Game) -> [f64; 3] {
    let cp = cos(g.cam.pitch) as f64;
    [-(sin(g.cam.yaw) as f64) * cp, -(cos(g.cam.yaw) as f64) * cp, sin(g.cam.pitch) as f64]
}

// What the middle of the frame is on (Survival::aim's ray): from abreast the figure to a wall, the ground or 2800 along.
fn target(g: &mut Game) -> [f64; 3] {
    let l = look(g);
    let e = [g.cam.x, g.cam.y, g.cam.alt];
    let c = [g.ch.x, g.ch.y, g.ch.z + CHEST];
    let along = ((c[0] - e[0]) * l[0] + (c[1] - e[1]) * l[1] + (c[2] - e[2]) * l[2]).max(0.0);
    let from = [e[0] + l[0] * along, e[1] + l[1] * along, e[2] + l[2] * along];
    let far = [from[0] + l[0] * 2800.0, from[1] + l[1] * 2800.0, from[2] + l[2] * 2800.0];
    let mut scratch: Vec<Obstacle> = Vec::new();
    let mut t = match g.world.sight_blocked(from, far, &mut scratch) {
        Some(t) => t,
        None => 1.0,
    };
    // to a unit: the ground the eye sees
    for i in 1..2800 {
        let s = t * (i as f64) / 2800.0;
        let p = [from[0] + (far[0] - from[0]) * s, from[1] + (far[1] - from[1]) * s, from[2] + (far[2] - from[2]) * s];
        if g.world.has((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32) && p[2] < g.world.footing(p[0], p[1]) {
            t = s;
            break;
        }
    }
    [from[0] + (far[0] - from[0]) * t, from[1] + (far[1] - from[1]) * t, from[2] + (far[2] - from[2]) * t]
}

// How far point p is from the line through the camera along its look.
fn off_middle(g: &Game, p: [f64; 3]) -> f64 {
    let l = look(g);
    let d = [p[0] - g.cam.x, p[1] - g.cam.y, p[2] - g.cam.alt];
    let a = d[0] * l[0] + d[1] * l[1] + d[2] * l[2];
    let q = [d[0] - l[0] * a, d[1] - l[1] * a, d[2] - l[2] * a];
    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt()
}

fn tapping(c: &mut Check) {
    let mut g = fresh(weapon::PISTOL);
    c.line(!up(&g) && g.fov().to_bits() == wide(), "at first the sights are down and the view is as it was");
    hold(&mut g, 1, 0, BUTTON_RIGHT);
    hold(&mut g, 1, 0, BUTTON_RIGHT);
    c.line(survival(&g).player.aiming && !up(&g), "the button down aims over the shoulder at once");
    hold(&mut g, 5, 0, BUTTON_RIGHT);
    hold(&mut g, 1, 0, 0);
    c.line(up(&g), "let go within 0.2 s: the sights are up");
    hold(&mut g, 60, 0, 0);
    c.line(up(&g) && survival(&g).player.aiming && g.boom.sights == 1.0 && !g.character_visible(), "and stay up with no button held, the figure not drawn");
    c.line(g.fov() < 1.0 && survival(&g).sights.view, "and the view is narrower, with the gun before it");
    hold(&mut g, 1, 0, BUTTON_RIGHT);
    c.line(!up(&g), "the next press takes them down at once");
    hold(&mut g, 4, 0, BUTTON_RIGHT);
    hold(&mut g, 1, 0, 0);
    c.line(!up(&g), "and is no tap of its own");
    hold(&mut g, 30, 0, 0);
    c.line(g.boom.sights == 0.0 && g.fov().to_bits() == wide() && g.character_visible(), "down again: the figure and the old view, to the bit");
    click(&mut g, 18);
    c.line(!up(&g), "a hold of 0.3 s raises nothing");
    click(&mut g, 12);
    c.line(up(&g), "one of 0.2 s does");
    // on a machine that stutters: frames of 0.1 s
    let slow = |g: &mut Game, frames: u32, buttons: u8| {
        for _f in 0..frames {
            survival_mut(g).foes.list.clear();
            let mut i = input(0, buttons);
            i.dt = 0.1;
            frame(g, &i);
        }
    };
    let mut g = fresh(weapon::PISTOL);
    slow(&mut g, 4, BUTTON_RIGHT);
    slow(&mut g, 1, 0);
    let tapped = up(&g);
    let mut g = fresh(weapon::PISTOL);
    slow(&mut g, 6, BUTTON_RIGHT);
    slow(&mut g, 1, 0);
    c.line(tapped && !up(&g), "in frames of 0.1 s four are still a tap, and six are not");
    let mut g = fresh(weapon::KNIFE);
    raise(&mut g);
    c.line(!up(&g), "without a gun there are no sights");
    let mut g = fresh(weapon::PISTOL);
    g.sights_on = false;
    hold(&mut g, 2, 0, 0);
    raise(&mut g);
    c.line(!up(&g) && g.boom.sights == 0.0 && g.fov().to_bits() == wide() && !survival(&g).player.aiming, "switched off a tap does nothing");
}

// Every way down: raised, then `what` for a moment.
fn lowers(c: &mut Check, name: &str, what: &dyn Fn(&mut Game)) {
    let mut g = fresh(weapon::PISTOL);
    give(&mut g, "rifle");
    survival_mut(&mut g).bag.bind(1, survival::item::RIFLE); // (only the first weapon takes a key by itself)
    raise(&mut g);
    let was = up(&g);
    what(&mut g);
    let down = !up(&g);
    hold(&mut g, 30, 0, 0);
    let ok = was && down && !up(&g) && g.boom.sights == 0.0 && g.fov().to_bits() == wide() && !survival(&g).sights.view;
    if !ok {
        println!("      was up {} down {} sights {} view {}", was, down, g.boom.sights, survival(&g).sights.view);
    }
    c.line(ok, name);
}

fn lowering(c: &mut Check) {
    lowers(c, "running lowers them", &|g| hold(g, 20, KEY_UP | KEY_THRUST, 0));
    lowers(c, "another weapon from a key", &|g| hold(g, 2, KEY_2, 0));
    lowers(c, "another weapon from the wheel, in iron sights", &|g| {
        moved(g, 0, 0, 1, 0);
        hold(g, 2, 0, 0);
    });
    lowers(c, "the bag window", &|g| {
        hold(g, 1, KEY_I, 0);
        hold(g, 1, 0, 0);
    });
    lowers(c, "the console or the map", &|g| {
        g.pointer.console = true;
        hold(g, 2, 0, 0);
        g.pointer.console = false;
    });
    lowers(c, "a wardrobe", &|g| {
        let (x, y, z, yaw) = (g.ch.x, g.ch.y, g.ch.z, g.ch.yaw);
        survival_mut(g).hide = Some(Hide { x: x, y: y, z: z, yaw: yaw, from: (x, y), seconds: 0.0, found: false });
        hold(g, 1, 0, 0);
        survival_mut(g).hide = None;
    });
    lowers(c, "a leap out of a window", &|g| {
        let p = [g.ch.x, g.ch.y, g.ch.z];
        survival_mut(g).leap = Some(Leap { from: p, to: p, t: 0.0, sill: None, glass: true, into: false });
        hold(g, 1, 0, 0);
    });
    lowers(c, "building with cubes", &|g| hold(g, 2, KEY_T, 0));
    lowers(c, "death", &|g| {
        survival_mut(g).needs.health = 0.0;
        survival_mut(g).needs.end = survival::needs::End::Killed;
        hold(g, 3, 0, 0);
    });
    lowers(c, "a car", &|g| {
        g.enable_cars();
        g.spawn_vehicle(0, 0, 0);
        hold(g, 3, 0, 0);
    });
    lowers(c, "water", &|g| {
        g.teleport(19000.0, 8000.0, 0.0);
        hold(g, 20, 0, 0);
    });
    let mut g = fresh(weapon::PISTOL);
    hold(&mut g, 2, KEY_T, 0);
    let builds = survival(&g).building.on;
    raise(&mut g);
    c.line(builds && !up(&g), "and while one builds a tap is the builder's");
    let mut g = fresh(weapon::PISTOL);
    raise(&mut g);
    hold(&mut g, 20, KEY_THRUST, 0);
    c.line(up(&g), "the sprint key held while standing leaves them up");
    let (x, y) = (g.ch.x, g.ch.y);
    hold(&mut g, 60, KEY_UP, 0);
    let far = ((g.ch.x - x) * (g.ch.x - x) + (g.ch.y - y) * (g.ch.y - y)).sqrt();
    c.line(up(&g) && far > 25.0 && far < 60.0, "one walks in them, and does not run");
    hold(&mut g, 1, KEY_C, 0);
    hold(&mut g, 30, 0, 0);
    c.line(up(&g) && survival(&g).player.sneaking && g.cam.alt - g.ch.z < 45.0, "C still crouches, and the eye goes down");
    hold(&mut g, 30, KEY_UP | KEY_THRUST, 0);
    c.line(up(&g), "crouched the sprint key runs nowhere and lowers nothing");
}

// Turned and tilted so that the middle of the frame goes through p.
pub fn point_at(g: &mut Game, p: [f64; 3], buttons: u8) {
    for _f in 0..60 {
        let (dx, dy, dz) = (p[0] - g.cam.x, p[1] - g.cam.y, p[2] - g.cam.alt);
        let yaw = atan2(-(dx as f32), -(dy as f32));
        let pitch = atan2(dz as f32, (dx * dx + dy * dy).sqrt() as f32);
        let mut turn = yaw - g.boom.yaw;
        while turn > PI {
            turn -= 2.0 * PI;
        }
        while turn < -PI {
            turn += 2.0 * PI;
        }
        g.boom.yaw += turn * 0.7;
        g.boom.tilt -= (pitch - g.cam.pitch) * 0.5;
        hold(g, 1, 0, buttons);
    }
}

fn same_point(c: &mut Check) {
    let mut g = fresh(weapon::PISTOL);
    let start = g.boom.yaw;
    for &want in [100.0f64, 500.0, 2000.0].iter() {
        // a way and a tilt at which the cross-hair is on something so far off
        let mut best = (1.0e9, 0.0f32, 0.0f32);
        for k in 0..16 {
            for t in 0..40 {
                let (yaw, tilt) = (start + (k as f32) * PI / 8.0, -0.45 + 0.02 * (t as f32));
                g.boom.yaw = yaw;
                g.boom.tilt = tilt;
                g.boom.zoom = 1.0;
                hold(&mut g, 2, 0, BUTTON_RIGHT);
                let at = target(&mut g);
                let d = ((at[0] - g.ch.x) * (at[0] - g.ch.x) + (at[1] - g.ch.y) * (at[1] - g.ch.y)).sqrt();
                if (d - want).abs() < best.0 {
                    best = ((d - want).abs(), yaw, tilt);
                }
            }
        }
        hold(&mut g, 2, 0, 0);
        g.boom.yaw = best.1;
        g.boom.tilt = best.2;
        hold(&mut g, 30, 0, BUTTON_RIGHT);
        hold(&mut g, 1, 0, 0);
        // held too long to be a tap: again, over in a moment
        g.boom.zoom = 1.0;
        hold(&mut g, 4, 0, BUTTON_RIGHT);
        let at = target(&mut g);
        hold(&mut g, 1, 0, 0);
        let at_release = target(&mut g);
        hold(&mut g, 40, 0, 0);
        let off = off_middle(&g, at_release);
        let d = ((at[0] - g.ch.x) * (at[0] - g.ch.x) + (at[1] - g.ch.y) * (at[1] - g.ch.y)).sqrt();
        println!("      {:.0} off: the point the cross-hair was on is {:.2} from the sights' middle", d, off);
        c.line(up(&g) && (d - want).abs() < want * 0.35 && off <= d.max(100.0) / 100.0, &format!("raised at something about {:.0} off they look at the same point", want));
        hold(&mut g, 1, 0, BUTTON_RIGHT);
        hold(&mut g, 30, 0, 0);
    }
}

// ---- fitted sights -------------------------------------------------------------------------------------------------------

// The gun in hand with the switch on, nobody about, and `part` fitted to it by the console.
fn fitted(w: u8, part: &str) -> Game {
    let mut g = fresh(w);
    g.arms_on = true;
    hold(&mut g, 2, 0, 0);
    command(&mut g, part);
    hold(&mut g, 2, 0, 0);
    g
}

fn command(g: &mut Game, part: &str) -> String {
    survival_mut(g).command("fit", part).unwrap_or(String::new())
}

// Does a ray from the camera through the point (ahead, up, right) of the held gun's space meet anything the fight draws?
fn meets(g: &Game, batch: &Batch, at: (f32, f32, f32)) -> bool {
    let h = match survival(g).fight.held {
        Some(h) => h,
        None => return true,
    };
    let f = h.forward.normalized();
    let u = (h.up - f * h.up.dot(f)).normalized();
    let d = f * at.0 + u * at.1 + f.cross(u) * at.2;
    let eye = Vec3::new(((g.cam.x - g.ox) * 0.01) as f32, (g.cam.alt * 0.01) as f32, ((g.cam.y - g.oy) * 0.01) as f32);
    let to = Vec3::new(((h.at[0] - g.ox) * 0.01) as f32, (h.at[2] * 0.01) as f32, ((h.at[1] - g.oy) * 0.01) as f32) + d * 0.01;
    let way = (to - eye).normalized();
    for t in 0..batch.triangle_count() {
        let a = batch.positions[batch.indices[3 * t] as usize];
        let e1 = batch.positions[batch.indices[3 * t + 1] as usize] - a;
        let e2 = batch.positions[batch.indices[3 * t + 2] as usize] - a;
        let p = way.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1.0e-12 {
            continue;
        }
        let from = eye - a;
        let s = from.dot(p) / det;
        let q = from.cross(e1);
        let r = way.dot(q) / det;
        if s >= 0.0 && r >= 0.0 && s + r <= 1.0 && e2.dot(q) / det > 0.0 {
            return true;
        }
    }
    false
}

// The middle of the eyepiece's back of a fitted scope, in the gun's own space: its axis.
fn eyepiece(w: u8) -> (f32, f32) {
    let mut on = [None; fit::SLOTS];
    on[fit::SIGHT] = Some(item::SCOPE);
    let mut b = Batch::new();
    survive_held::build_parts(&mut b, w, Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), on, false, 100.0);
    // (the tube is what is high over the receiver)
    let high = survive_sights::gun_fitted(w, Some(item::SCOPE)).line - 0.75;
    let back = b.positions.iter().filter(|v| v.y > high).fold(1.0e9f32, |m, v| m.min(v.x));
    let (mut lo, mut hi) = ((1.0e9f32, 1.0e9f32), (-1.0e9f32, -1.0e9f32));
    for v in b.positions.iter().filter(|v| v.y > high && v.x < back + 0.01) {
        lo = (lo.0.min(v.y), lo.1.min(v.z));
        hi = (hi.0.max(v.y), hi.1.max(v.z));
    }
    ((lo.0 + hi.0) * 0.5, (lo.1 + hi.1) * 0.5)
}

fn fitted_sights(c: &mut Check) {
    let base = Camera::new().fov_y;
    for &w in GUNS.iter() {
        for (part, what) in [("red_dot", item::RED_DOT), ("scope", item::SCOPE)] {
            if !fit::fits(w, what) {
                continue;
            }
            let mut g = fitted(w, part);
            raise(&mut g);
            let dot = what == item::RED_DOT;
            let gun = survive_sights::gun_fitted(w, Some(what));
            let want = if dot { 50.0 * PI / 180.0 } else { 2.0 * atan2(tan(base * 0.5) / ZOOMS[0], 1.0) };
            let s = survival(&g);
            let seen_as = (g.fov() - want).abs() < 1.0e-6 && s.sights.dotted() == dot && s.sights.scoped() != dot;
            let h = match s.fight.held {
                Some(h) => h,
                None => {
                    c.line(false, "the gun is held");
                    continue;
                }
            };
            let f = h.forward.normalized();
            let u = (h.up - f * h.up.dot(f)).normalized();
            let mut worst = 0.0f64;
            for &x in [0.0f32, 30.0].iter() {
                let d = f * x + u * gun.line;
                worst = worst.max(off_middle(&g, [h.at[0] + d.x as f64, h.at[1] + d.z as f64, h.at[2] + d.y as f64]));
            }
            let name = weapon::def(w).name;
            c.line(seen_as && worst <= 0.05, &format!("{} with {}: its view, and the line of sight in the middle of the frame", name, part));
            if dot {
                // through the window: nothing in the middle, the ring all round it
                let mut batch = Batch::new();
                survival(&g).fight_props(g.ox, g.oy, &mut batch);
                let x = survive_held::sight_place(w).map_or(0.0, |p| p.x);
                let (inner, outer) = survive_held::dot_window(w);
                let mut clear = true;
                let mut ring = 0;
                for k in 0..9 {
                    let a = 2.0 * PI * (k as f32) / 8.0;
                    let r = if k == 8 { 0.0 } else { 0.15 };
                    clear = clear && !meets(&g, &batch, (x, gun.line + r * sin(a), r * cos(a)));
                    let r = (inner + outer) * 0.5;
                    if k < 8 && meets(&g, &batch, (x, gun.line + r * sin(a), r * cos(a))) {
                        ring += 1;
                    }
                }
                c.line(clear && ring == 8, &format!("{} with {}: one sees through the middle of its window, the ring all round", name, part));
                c.line(batch.triangle_count() > 100 && near_cut(&g) == 0, &format!("{} with {}: nothing in view is cut", name, part));
            } else {
                let (y, z) = eyepiece(w);
                let mut batch = Batch::new();
                survival(&g).fight_props(g.ox, g.oy, &mut batch);
                c.line((y - gun.line).abs() < 0.02 && z.abs() < 0.02 && batch.triangle_count() == 256, &format!("{} with {}: the line of sight is its tube's axis, and only the ring is drawn", name, part));
            }
        }
    }
    // the hunting rifle's distances come with a scope, and go with it
    let mut g = fitted(weapon::AK, "scope");
    let scoped = survival(&g).zero_of(weapon::AK);
    command(&mut g, "none");
    let bare = survival(&g).zero_of(weapon::AK);
    let bow = fitted(weapon::CROSSBOW, "scope");
    let bolts = survival(&bow).distances(weapon::CROSSBOW).to_vec();
    c.line(scoped == 75.0 && bare == 50.0 && bolts == vec![10.0, 20.0, 30.0, 50.0], "a fitted scope has the hunting rifle's distances, one on the crossbow the bolt's");
    // fitted or taken off while one looks through: down, and no zoom left over
    let mut g = fitted(weapon::AK, "scope");
    raise(&mut g);
    for _k in 0..3 {
        moved(&mut g, 0, 0, 1, 0);
    }
    let zoomed = survival(&g).sights.zoom == 2 && up(&g);
    command(&mut g, "none");
    hold(&mut g, 2, 0, 0);
    let down = !up(&g) && survival(&g).sights.zoom == 0;
    raise(&mut g);
    let iron = (g.fov() - 46.0 * PI / 180.0).abs() < 1.0e-6 && !survival(&g).sights.scoped();
    command(&mut g, "red_dot");
    hold(&mut g, 2, 0, 0);
    let fitted_down = !up(&g);
    raise(&mut g);
    c.line(zoomed && down && iron, "a scope taken off lowers the sights, and its zoom is not left on the irons");
    c.line(fitted_down && (g.fov() - 50.0 * PI / 180.0).abs() < 1.0e-6, "a red dot fitted lowers them, and they go up through it");
    // the console's words
    let mut g = fitted(weapon::SHOTGUN, "red_dot");
    let had = survival(&g).bag.count(item::FOREGRIP);
    let no = command(&mut g, "foregrip") == fit::no_fit_words(weapon::SHOTGUN) && survival(&g).bag.count(item::FOREGRIP) == had;
    let off = command(&mut g, "none") == "nothing is fitted" && survival(&g).bag.count(item::RED_DOT) == 1;
    c.line(no && off, "fit: what does not go on says so and makes nothing; fit none puts what was on into the bag");
}

// A way from the player along which the next `far` units are free and level (fight.rs's).
pub fn clear_way(g: &mut Game, far: f64) -> Option<f32> {
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let mut scratch: Vec<Obstacle> = Vec::new();
    for k in 0..64 {
        let yaw = (k as f32) * PI / 32.0;
        let fx = -(sin(yaw) as f64);
        let fy = -(cos(yaw) as f64);
        let rx = cos(yaw) as f64;
        let ry = -(sin(yaw) as f64);
        let mut free = true;
        for side in 0..3 {
            let off = ((side as f64) - 1.0) * 20.0;
            for &high in [20.0, CHEST].iter() {
                let a = [x + rx * off, y + ry * off, z + high];
                let b = [x + rx * off + fx * far, y + ry * off + fy * far, z + high];
                free = free && g.world.sight_blocked(a, b, &mut scratch).is_none();
            }
        }
        for step in 1..17 {
            let d = far * (step as f64) / 16.0;
            free = free && (g.world.footing(x + fx * d, y + fy * d) - z).abs() < 14.0;
        }
        if free {
            return Some(yaw);
        }
    }
    None
}

fn shots(c: &mut Check) {
    let mut g = fresh(weapon::PISTOL);
    let places: [[f64; 2]; 5] = [[0.0, 0.0], [600.0, 0.0], [0.0, 600.0], [-900.0, -300.0], [1500.0, 900.0]];
    let start = (g.ch.x, g.ch.y);
    for &far in [100.0f64, 400.0, 900.0, 1500.0].iter() {
        let mut way = None;
        for p in places.iter() {
            g.teleport(start.0 + p[0], start.1 + p[1], 0.0);
            hold(&mut g, 30, 0, 0);
            way = clear_way(&mut g, far + 40.0);
            if way.is_some() {
                break;
            }
        }
        let yaw = match way {
            Some(y) => y,
            None => {
                c.line(false, &format!("a clear way of {:.0}", far));
                continue;
            }
        };
        for &(w, part) in [(weapon::PISTOL, ""), (weapon::RIFLE, ""), (weapon::SHOTGUN, ""), (weapon::PISTOL, "red_dot"), (weapon::AK, "red_dot"), (weapon::AK, "scope"), (weapon::MOSIN, "scope")].iter() {
            if far > weapon::flight(w) {
                continue; // its bullets do not get that far
            }
            let mut hit = [false; 2];
            for side in 0..2 {
                arm(&mut g, w);
                g.arms_on = part != "";
                if part != "" {
                    hold(&mut g, 2, 0, 0);
                    command(&mut g, part);
                }
                g.boom.yaw = yaw;
                g.boom.tilt = LEVEL_TILT;
                hold(&mut g, 40, 0, 0);
                raise(&mut g);
                let x = g.ch.x - (sin(yaw) as f64) * far;
                let y = g.ch.y - (cos(yaw) as f64) * far;
                let z = g.world.footing(x, y);
                survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, yaw + PI, Mind::Idle, false);
                // on its chest, then well over its head
                point_at(&mut g, [x, y, z + if side == 0 { 36.0 } else { 36.0 + 60.0 + far * 0.03 }], 0);
                survival_mut(&mut g).fight.rng = Rng::new(5);
                hold(&mut g, 1, 0, BUTTON_LEFT);
                hit[side] = seen(&g, EventKind::Shot) == 1 && seen(&g, EventKind::Hit) > 0;
                if side == 1 {
                    hit[side] = seen(&g, EventKind::Shot) != 1 || seen(&g, EventKind::Hit) > 0;
                }
                hold(&mut g, 40, 0, 0);
            }
            let with = if part == "" { String::new() } else { format!(" with {}", part) };
            c.line(up(&g) && hit[0] && !hit[1], &format!("{}{}: from the sights at {:.0} the shot hits what the middle is on, and nothing over its head", weapon::def(w).name, with, far));
            if part != "" {
                command(&mut g, "none");
                g.arms_on = false;
            }
        }
    }
}

fn steadiness(c: &mut Check) {
    let mut g = fresh(weapon::SMG);
    hold(&mut g, 30, 0, BUTTON_RIGHT);
    hold(&mut g, 60, 0, BUTTON_RIGHT | BUTTON_LEFT);
    let shoulder = survival(&g).fight.spread_now();
    arm(&mut g, weapon::SMG);
    hold(&mut g, 90, 0, 0);
    raise(&mut g);
    hold(&mut g, 60, 0, BUTTON_LEFT);
    let sighted = survival(&g).fight.spread_now();
    println!("      a burst's spread over the shoulder {:.4}, down the sights {:.4}", shoulder, sighted);
    c.line(up(&g) && sighted > 0.0 && (sighted - 0.5 * shoulder).abs() < 1.0e-6, "down the sights a burst blooms half as much");
}

fn turning(g: &mut Game) -> f32 {
    hold(g, 5, 0, 0);
    let before = g.boom.yaw;
    moved(g, 100, 0, 0, 0);
    let mut d = before - g.boom.yaw;
    while d < -PI {
        d += 2.0 * PI;
    }
    while d > PI {
        d -= 2.0 * PI;
    }
    d / (100.0 * MOUSE_SENS)
}

fn views(c: &mut Check) {
    let base = Camera::new().fov_y;
    let mut g = fresh(weapon::PISTOL);
    let plain = turning(&mut g);
    raise(&mut g);
    let fov = g.fov();
    let share = turning(&mut g);
    c.line((fov - 46.0 * PI / 180.0).abs() < 1.0e-6, "iron sights: a view of 46 degrees");
    c.line((plain - 1.0).abs() < 0.001 && (share - tan(fov * 0.5) / tan(base * 0.5)).abs() < 0.001, "and the mouse turns as much slower");
    let mut g = fresh(weapon::RIFLE);
    give(&mut g, "pistol");
    raise(&mut g);
    let mut ok = true;
    for k in 0..4 {
        let z = k.min(ZOOMS.len() - 1);
        let want = 2.0 * atan2(tan(base * 0.5) / ZOOMS[z], 1.0);
        let share = turning(&mut g);
        ok = ok && (g.fov() - want).abs() < 1.0e-6 && (share - 1.0 / ZOOMS[z]).abs() < 0.001 && survival(&g).weapon() == weapon::RIFLE && survival(&g).sights.scoped();
        moved(&mut g, 0, 0, 1, 0);
        hold(&mut g, 1, 0, 0);
    }
    c.line(ok, "the scope magnifies 4, 6 and 8 times by the wheel, which keeps the rifle, and the mouse turns as much slower");
    for _k in 0..3 {
        moved(&mut g, 0, 0, -1, 0);
    }
    c.line(survival(&g).sights.zoom == 0 && up(&g), "and back to 4");
    let mut batch = Batch::new();
    survival(&g).fight_props(g.ox, g.oy, &mut batch);
    c.line(batch.triangle_count() == 256, "through the scope only its ring is drawn, no gun and no hand");
    let (turned, holes, inside) = ring(&g, &batch);
    println!("      the ring: {} triangles turned from the eye, {} points outside the circle left open, {} inside it covered", turned, holes, inside);
    c.line(turned == 0 && holes == 0 && inside == 0, "it faces the eye, is black out to the corners of a 21:9 frame and leaves the circle clear");
    survival_mut(&mut g).fight.loaded[weapon::RIFLE as usize] = 3;
    survival_mut(&mut g).bag.add(weapon::def(weapon::RIFLE).ammo, 30);
    hold(&mut g, 1, KEY_R, 0);
    hold(&mut g, 30, 0, 0);
    let reloading = survival(&g).fight.reload_left > 0.0;
    c.line(reloading && up(&g) && g.boom.sights == 0.0 && g.fov().to_bits() == wide() && g.character_visible(), "a reload brings the view back to the boom");
    let mut n = 0;
    while survival(&g).fight.reload_left > 0.0 && n < 600 {
        hold(&mut g, 1, 0, 0);
        n += 1;
    }
    hold(&mut g, 30, 0, 0);
    c.line(reloading && (up(&g) && g.boom.sights == 1.0 && g.fov() < base * 0.5), "and it goes up again by itself");
}

// The scope's ring as the frame shows it (in halves of the frame's height about its middle): how many of its triangles show the
// eye their backs (both renderers leave those out), and points of a 21:9 frame that are wrong, open outside the circle or covered inside.
fn ring(g: &Game, batch: &Batch) -> (u32, u32, u32) {
    let l = look(g);
    let f = Vec3::new(l[0] as f32, l[2] as f32, l[1] as f32);
    let r = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let u = r.cross(f);
    let e = survival(g).sights.eye;
    let eye = Vec3::new(((e[0] - g.ox) * 0.01) as f32, (e[2] * 0.01) as f32, ((e[1] - g.oy) * 0.01) as f32);
    let t = tan(g.fov() * 0.5);
    let flat: Vec<(f32, f32)> = batch.positions.iter().map(|p| {
        let d = *p - eye;
        (d.dot(r) / (d.dot(f) * t), d.dot(u) / (d.dot(f) * t))
    }).collect();
    let mut turned = 0;
    for i in 0..batch.triangle_count() {
        if batch.normals[i].dot(eye - batch.positions[batch.indices[i * 3] as usize]) <= 0.0 {
            turned += 1;
        }
    }
    let (mut holes, mut inside) = (0, 0);
    for row in 0..41 {
        for col in 0..95 {
            let (x, y) = (((col - 47) as f32) * 0.05, ((row - 20) as f32) * 0.05);
            let far = x * x + y * y;
            let mut covered = false;
            for i in 0..batch.triangle_count() {
                let p: [(f32, f32); 3] = [flat[batch.indices[i * 3] as usize], flat[batch.indices[i * 3 + 1] as usize], flat[batch.indices[i * 3 + 2] as usize]];
                let side = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
                let (s0, s1, s2) = (side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0]));
                if (s0 >= -1.0e-6 && s1 >= -1.0e-6 && s2 >= -1.0e-6) || (s0 <= 1.0e-6 && s1 <= 1.0e-6 && s2 <= 1.0e-6) {
                    covered = true;
                    break;
                }
            }
            if !covered && far > 0.94 * 0.94 {
                holes += 1;
            }
            if covered && far < 0.90 * 0.90 {
                inside += 1;
            }
        }
    }
    (turned, holes, inside)
}

// Without the sights one looks as far up as with them, and a shot goes where the cross-hair is there too.
fn high(c: &mut Check) {
    let mut g = fresh(weapon::PISTOL);
    for &(buttons, how) in [(0u8, "from the hip"), (BUTTON_RIGHT, "over the shoulder")].iter() {
        for &tilt in [-0.6f32, -0.8, -0.95, -1.1, -1.235].iter() {
            arm(&mut g, weapon::PISTOL);
            g.boom.tilt = LEVEL_TILT;
            hold(&mut g, 60, 0, buttons);
            for _f in 0..60 {
                let dy = ((tilt - g.boom.tilt) / MOUSE_SENS).max(-40.0) as i32;
                moved(&mut g, 0, dy, 0, buttons);
            }
            // somebody in the air there, the cross-hair on the chest
            let l = look(&g);
            let at = [g.cam.x + l[0] * 420.0, g.cam.y + l[1] * 420.0, g.cam.alt + l[2] * 420.0 - 36.0];
            let yaw = g.cam.yaw;
            survival_mut(&mut g).foes.spawn(foe::WALKER, at[0], at[1], at[2], yaw + PI, Mind::Idle, false);
            survival_mut(&mut g).fight.rng = Rng::new(5);
            hold(&mut g, 1, 0, buttons | BUTTON_LEFT);
            let hit = seen(&g, EventKind::Shot) == 1 && seen(&g, EventKind::Hit) > 0;
            let off = ((g.cam.x - g.ch.x) * (g.cam.x - g.ch.x) + (g.cam.y - g.ch.y) * (g.cam.y - g.ch.y)).sqrt();
            println!("      {} at tilt {:.2}: pitch {:.2}, the camera {:.0} away and {:.0} up", how, g.boom.tilt, g.cam.pitch, off, g.cam.alt - g.ch.z);
            c.line(!up(&g) && (g.cam.pitch + 0.1853 + tilt).abs() < 0.12, &format!("{} one looks up as far as down the sights (tilt {:.2})", how, tilt));
            c.line(hit, &format!("{} the shot hits what the cross-hair is on up there (tilt {:.2})", how, tilt));
        }
    }
}

// Down the sights one looks up and down; the way in and out has no jump.
fn way(c: &mut Check) {
    let mut g = fresh(weapon::PISTOL);
    raise(&mut g);
    for _f in 0..20 {
        moved(&mut g, 0, -60, 0, 0);
    }
    let high = g.cam.pitch;
    for _f in 0..30 {
        moved(&mut g, 0, 60, 0, 0);
    }
    let low = g.cam.pitch;
    println!("      one looks from {:.2} to {:.2} radians", low, high);
    c.line((high - 1.05).abs() < 0.001 && (low + 1.4).abs() < 0.001, "in the sights one looks far up and down");
    for _f in 0..30 {
        moved(&mut g, 0, -60, 0, 0);
    }
    hold(&mut g, 1, 0, BUTTON_RIGHT);
    let (mut steps, was) = ((0.0f64, 0.0f32), g.cam.pitch);
    for _f in 0..30 {
        let (p, a) = ([g.cam.x, g.cam.y, g.cam.alt], look(&g));
        moved(&mut g, 0, -1, 0, 0);
        let b = look(&g);
        let d = ((g.cam.x - p[0]) * (g.cam.x - p[0]) + (g.cam.y - p[1]) * (g.cam.y - p[1]) + (g.cam.alt - p[2]) * (g.cam.alt - p[2])).sqrt();
        let cosine = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).min(1.0) as f32;
        steps = (steps.0.max(d), steps.1.max(atan2((1.0 - cosine * cosine).max(0.0).sqrt(), cosine)));
    }
    println!("      lowered while looking up: at most {:.1} units and {:.3} radians a frame, pitch {:.3} to {:.3}", steps.0, steps.1, was, g.cam.pitch);
    c.line(steps.0 < 22.0 && steps.1 < 0.14 && (g.cam.pitch - was).abs() < 0.1, "lowering them does not jump, and one still looks as far up");
    // in and out from level, with something near on the cross-hair
    for &tilt in [LEVEL_TILT, 0.3, -0.35].iter() {
        let mut g = fresh(weapon::PISTOL);
        g.boom.tilt = tilt;
        hold(&mut g, 30, 0, 0);
        let mut steps = (0.0f64, 0.0f32);
        for f in 0..80 {
            let (p, a) = ([g.cam.x, g.cam.y, g.cam.alt], look(&g));
            let buttons = if f < 4 || f == 40 { BUTTON_RIGHT } else { 0 };
            hold(&mut g, 1, 0, buttons);
            let b = look(&g);
            let d = ((g.cam.x - p[0]) * (g.cam.x - p[0]) + (g.cam.y - p[1]) * (g.cam.y - p[1]) + (g.cam.alt - p[2]) * (g.cam.alt - p[2])).sqrt();
            let cosine = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).min(1.0) as f32;
            steps = (steps.0.max(d), steps.1.max(atan2((1.0 - cosine * cosine).max(0.0).sqrt(), cosine)));
        }
        println!("      in and out at tilt {:.2}: at most {:.1} units and {:.3} radians a frame", tilt, steps.0, steps.1);
        c.line(steps.0 < 22.0 && steps.1 < 0.1, "the camera's way in and out has no jump");
    }
}

// The drawn gun: its line of sight is the middle of the frame, and the near plane cuts nothing of it that would be seen.
fn drawn(c: &mut Check) {
    for &w in GUNS.iter() {
        let mut g = fresh(w);
        raise(&mut g);
        let gun = survive_sights::gun(w);
        let mut worst = 0.0f64;
        let mut cut = 0;
        for k in 0..4 {
            for _f in 0..12 {
                moved(&mut g, 37 * (k - 1), 23 * (2 - k), 0, 0);
            }
            hold(&mut g, 20, 0, 0);
            let h = match survival(&g).fight.held {
                Some(h) => h,
                None => {
                    worst = 1.0e9;
                    continue;
                }
            };
            let f = h.forward.normalized();
            let u = (h.up - f * h.up.dot(f)).normalized();
            // two points of the gun's sight line: at the sights' rear and far down the barrel
            for &x in [0.0f32, 30.0].iter() {
                let d = f * x + u * gun.line;
                worst = worst.max(off_middle(&g, [h.at[0] + d.x as f64, h.at[1] + d.z as f64, h.at[2] + d.y as f64]));
            }
            if !gun.scope {
                cut += near_cut(&g);
                // and as the shot kicks it
                survival_mut(&mut g).fight.loaded[w as usize] = weapon::def(w).magazine;
                hold(&mut g, 1, 0, BUTTON_LEFT);
                cut += near_cut(&g);
                hold(&mut g, 90, 0, 0);
            }
        }
        println!("      {}: the sight line passes {:.4} from the eye's; {} points of it cut by the near plane", weapon::def(w).name, worst, cut);
        c.line(worst <= 0.05 && cut == 0, &format!("{}: its sights are in the middle of the frame and nothing in view is cut", weapon::def(w).name));
    }
}

// How many points of what the fight draws are in view and nearer than the near plane (5), with a little to spare.
fn near_cut(g: &Game) -> u32 {
    let mut batch = Batch::new();
    survival(g).fight_props(g.ox, g.oy, &mut batch);
    let l = look(g);
    let f = Vec3::new(l[0] as f32, l[2] as f32, l[1] as f32);
    let r = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let u = r.cross(f).normalized();
    let eye = Vec3::new(((g.cam.x - g.ox) * 0.01) as f32, (g.cam.alt * 0.01) as f32, ((g.cam.y - g.oy) * 0.01) as f32);
    let up = tan(g.fov() * 0.5);
    let side = up * 16.0 / 9.0;
    let mut n = 0;
    for t in 0..batch.triangle_count() {
        let p = [batch.positions[batch.indices[3 * t] as usize], batch.positions[batch.indices[3 * t + 1] as usize], batch.positions[batch.indices[3 * t + 2] as usize]];
        for i in 0..13 {
            for j in 0..(13 - i) {
                let (a, b) = (i as f32 / 12.0, j as f32 / 12.0);
                let q = p[0] + (p[1] - p[0]) * a + (p[2] - p[0]) * b - eye;
                let d = q.dot(f) * 100.0;
                if d > 0.0 && d < 5.5 && (q.dot(u) * 100.0).abs() < d * up && (q.dot(r) * 100.0).abs() < d * side {
                    n += 1;
                }
            }
        }
    }
    n
}

// In and round the houses, the camera at the eye and on its way there is never in a wall, a door or a piece of furniture.
fn walls(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    for _n in 0..240 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    let mut obs: Vec<Obstacle> = Vec::new();
    let (mut looks, mut bad) = (0u32, 0u32);
    for open in [false, true] {
        set_all_doors(&mut g, open);
        for i in 0..g.world.slots.len() {
            for k in 0..g.world.slots[i].open.len() {
                let spec = g.world.slots[i].open[k].spec;
                let z = g.world.slots[i].open[k].floor_z(0);
                let mut places: Vec<(f64, f64)> = Vec::new();
                {
                    let h = &g.world.slots[i].open[k];
                    let (a0, a1, f0, f1) = (h.a0 - 40.0, h.a1 + 40.0, h.f0 - 40.0, h.f1 + 40.0);
                    let (na, nf) = (((a1 - a0) / 44.0) as i32, ((f1 - f0) / 44.0) as i32);
                    for n in 0..(na * nf) {
                        places.push(to_world(&spec, a0 + 44.0 * ((n % na) as f64 + 0.5), f0 + 44.0 * ((n / na) as f64 + 0.5)));
                    }
                }
                // and in every doorway and at both sides of it
                for n in 0..g.world.slots[i].open[k].doors.len() {
                    let p = g.world.door_place(DoorAt { slot: i, house: k, n: n });
                    for d in [(0.0, 0.0), (16.0, 0.0), (-16.0, 0.0), (0.0, 16.0), (0.0, -16.0)] {
                        places.push((p.0 + d.0, p.1 + d.1));
                    }
                }
                for n in 0..places.len() {
                    let (mut x, mut y) = places[n];
                    let (a, f) = to_local(&spec, x, y);
                    let within = {
                        let h = &g.world.slots[i].open[k];
                        a > h.a0 && a < h.a1 && f > h.f0 && f < h.f1
                    };
                    let feet = if within { z } else { g.world.footing(x, y) };
                    g.world.push_houses(&mut x, &mut y, BODY, feet);
                    g.world.collide_circle(&mut x, &mut y, BODY, feet, &mut obs);
                    let (pa, pf) = to_local(&spec, x, y);
                    {
                        let h = &g.world.slots[i].open[k];
                        if h.solid.iter().chain(h.pieces.iter()).any(|b| gap(b, pa, pf, feet + 30.0) < BODY - 1.0) {
                            continue;
                        }
                    }
                    g.ch.place(x, y, 0.0);
                    g.ch.z = feet;
                    for m in 0..64 {
                        let (turn, tilt, share) = (m % 16, m / 16, [1.0f32, 0.75, 0.5][(m % 3) as usize]);
                        let mut boom = Boom::new(PI * (turn as f32) / 8.0);
                        boom.shoulder = true;
                        boom.zoom = 1.0;
                        boom.look(0.0, [LEVEL_TILT, 0.5, -0.45, -1.1][tilt as usize]);
                        boom.raise = true;
                        boom.sights = share;
                        let v = boom.update(&g.world, &g.ch, 0.0, true, 0.0, true, &mut obs);
                        let h = &g.world.slots[i].open[k];
                        let (ca, cf) = to_local(&spec, v.x, v.y);
                        let (sy, cy, sp, cp) = (sin(v.yaw) as f64, cos(v.yaw) as f64, sin(v.pitch) as f64, cos(v.pitch) as f64);
                        // the near plane's corners in a view of 60 degrees, more than the sights have
                        let mut d = nearest(h, ca, cf, v.alt).0;
                        for corner in 0..4 {
                            let u = if corner % 2 == 0 { 5.2 } else { -5.2 };
                            let w = if corner < 2 { 2.9 } else { -2.9 };
                            let ahead = 5.0 * cp - w * sp;
                            let (qa, qf) = to_local(&spec, v.x - sy * ahead + cy * u, v.y - cy * ahead - sy * u);
                            d = d.min(nearest(h, qa, qf, v.alt + 5.0 * sp + w * cp).0);
                        }
                        looks += 1;
                        if d <= 0.0 {
                            bad += 1;
                            if bad < 9 {
                                println!("        in the wall: civic {} at a {:.0} f {:.0} yaw {} tilt {} share {}, eye z {:.0}", spec.civic, pa, pf, turn, tilt, share, v.alt - feet);
                            }
                        }
                    }
                }
            }
        }
    }
    println!("      {} looks from the sights in and round houses, doors shut and open; {} in a wall", looks, bad);
    c.line(looks > 10000 && bad == 0, "in a house, beside it and in a doorway the camera down the sights is never in a wall");
}

pub fn run(c: &mut Check) {
    tapping(c);
    lowering(c);
    same_point(c);
    shots(c);
    steadiness(c);
    views(c);
    way(c);
    high(c);
    drawn(c);
    fitted_sights(c);
    walls(c);
}
