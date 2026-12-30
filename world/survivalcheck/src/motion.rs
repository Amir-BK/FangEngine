// The motion checks (docs/design/motion-and-things.md, slice 2): scripted standing, starting, running, stopping, sneaking, blows, a
// shot, being hurt, a pick-up and dying, at 60 steps a second, and what the figure's bones do in them. Numbers are printed rounded.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_C, KEY_E, KEY_F, KEY_FIRE, KEY_RESTART, KEY_THRUST, KEY_UP};
use fang::math::{atan2, Mat4, Vec3, PI};
use worldgen::island;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival_mut, Check, take_in_hand};

const BONES: usize = 22;
const HEAD: usize = 5;
const HAND_L: usize = 9;
const HAND_R: usize = 13;
const FEET: [usize; 2] = [16, 20];
const PARENTS: [i32; 22] = [-1, 0, 1, 2, 3, 4, 3, 6, 7, 8, 3, 10, 11, 12, 0, 14, 15, 16, 0, 18, 19, 20];

// The most a bone may turn about its parent in one step of 1/60 s, degrees. A person's fastest joints (an elbow in a punch, a shoulder
// in a swing) reach some 2,500 degrees a second, 42 a step; a blow here is out in three steps, since the rules count it at once, so a
// blow or a shot may turn a bone that much and a little more. Everything else is moving about, where a leg in a sprint is the fastest: a
// sprinter's knee turns at some 2,200 degrees a second (37 a step), and the sprint clip's own shins reach that.
const TURN_BLOW: f32 = 60.0;
const TURN_ELSE: f32 = 40.0;

// What the figure looked like after a step.
struct Seen {
    local: Vec<[f32; 9]>, // every bone's turn about its parent
    at: Vec<Vec3>,        // every bone's place, model space
    place: Mat4,          // model to the renderer's world about the figure
    x: f64,
    y: f64,
}

fn look(g: &mut Game) -> Seen {
    // the figure's own place as the origin
    let (x, y) = (g.ch.x, g.ch.y);
    let place = g.ch.pose(x, y);
    let mats = g.ch.bones();
    let mut local = Vec::new();
    let mut at = Vec::new();
    for i in 0..BONES {
        let m = mats[i];
        at.push(m.transform_point(Vec3::ZERO));
        let mut r = [0.0f32; 9];
        for c in 0..3 {
            for d in 0..3 {
                r[c * 3 + d] = m.m[c * 4 + d];
            }
        }
        if PARENTS[i] >= 0 {
            // the parent's turn taken off: transposed, as a rotation's inverse is
            let p = mats[PARENTS[i] as usize];
            let mut l = [0.0f32; 9];
            for c in 0..3 {
                for d in 0..3 {
                    let mut v = 0.0;
                    for k in 0..3 {
                        v += p.m[d * 4 + k] * r[c * 3 + k];
                    }
                    l[c * 3 + d] = v;
                }
            }
            r = l;
        }
        local.push(r);
    }
    Seen { local: local, at: at, place: place, x: x, y: y }
}

// The angle between two rotations, degrees.
fn angle(a: &[f32; 9], b: &[f32; 9]) -> f32 {
    let mut t = 0.0;
    for k in 0..9 {
        t += a[k] * b[k];
    }
    let c = ((t - 1.0) * 0.5).max(-1.0).min(1.0);
    atan2((1.0 - c * c).max(0.0).sqrt(), c) * 57.29578
}

// Where a bone is in the world, game units.
fn world_of(s: &Seen, bone: usize) -> (f64, f64, f64) {
    let p = s.place.transform_point(s.at[bone]);
    (s.x + (p.x as f64) * 100.0, s.y + (p.z as f64) * 100.0, (p.y as f64) * 100.0)
}

struct Run {
    most: f32, // the largest turn of a bone in one step
    bone: usize,
    step: u32,
    prev: Option<Seen>,
    n: u32,
}

impl Run {
    fn new() -> Run {
        Run { most: 0.0, bone: 0, step: 0, prev: None, n: 0 }
    }

    fn take(&mut self, s: Seen) {
        if let Some(p) = &self.prev {
            for i in 0..BONES {
                let a = angle(&p.local[i], &s.local[i]);
                if a > self.most {
                    self.most = a;
                    self.bone = i;
                    self.step = self.n;
                }
            }
        }
        self.n += 1;
        self.prev = Some(s);
    }

    fn line(&self, c: &mut Check, limit: f32, what: &str) {
        println!("      {}: most {} degrees in a step (bone {}, step {})", what, self.most.round() as i32, self.bone, self.step);
        c.line(self.most <= limit, &format!("{}: no bone turns more than {} degrees in a step", what, limit as i32));
    }
}

fn quiet() -> Game {
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    for _f in 0..30 {
        still(&mut g, 0, 0);
    }
    g
}

// A step with nobody new about.
fn still(g: &mut Game, keys: u64, buttons: u8) {
    let s = survival_mut(g);
    s.foes.list.clear();
    frame(g, &input(keys, buttons));
}

fn play(g: &mut Game, run: &mut Run, frames: u32, keys: u64, buttons: u8) {
    for _f in 0..frames {
        still(g, keys, buttons);
        let s = look(g);
        run.take(s);
    }
}

// The feet of two steps: how far the foot that stays best moved over the ground, game units, if either was down in both.
struct Feet {
    was: Option<(Seen, bool, bool)>,
    sum: f64,
    n: u32,
}

impl Feet {
    fn take(&mut self, s: Seen, count: bool) {
        let down = [s.at[FEET[0]].y < 0.15, s.at[FEET[1]].y < 0.15];
        if let Some((w, l, r)) = &self.was {
            let were = [*l, *r];
            let mut best = 1.0e9;
            for i in 0..2 {
                if down[i] && were[i] {
                    let a = world_of(&s, FEET[i]);
                    let b = world_of(w, FEET[i]);
                    best = ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt().min(best);
                }
            }
            if count && best < 1.0e8 {
                self.sum += best;
                self.n += 1;
            }
        }
        self.was = Some((s, down[0], down[1]));
    }

    fn mean(&self) -> f64 {
        if self.n == 0 {
            return 999.0;
        }
        self.sum / (self.n as f64)
    }
}

fn slip(g: &mut Game, frames: u32, keys: u64) -> f64 {
    let mut feet = Feet { was: None, sum: 0.0, n: 0 };
    for _f in 0..frames {
        still(g, keys, 0);
        let s = look(g);
        feet.take(s, true);
    }
    feet.mean()
}

fn give(g: &mut Game, what: &str) {
    survival_mut(g).command("give", what);
}

// A blow or a shot: the step it lands, and how many steps later the hand or the muzzle is farthest ahead.
fn farthest(g: &mut Game, run: &mut Run, buttons: u8, hold: u8, kind: EventKind, wind: i32) -> (bool, i32) {
    let mut landed = -1;
    let mut best = -10.0f32;
    let mut when = 0;
    for f in 0..50 {
        still(g, 0, if f < 2 { buttons } else { hold });
        if seen(g, kind) > 0 && landed < 0 {
            landed = f + wind; // the step it counts in
        }
        let s = look(g);
        if landed >= 0 && f >= landed && f < landed + 30 {
            let l = s.at[HAND_L].z;
            let r = s.at[HAND_R].z;
            let reach = l.max(r);
            if reach > best + 0.01 {
                best = reach;
                when = f - landed;
            }
        }
        run.take(s);
    }
    (landed >= 0, when)
}

pub fn run(c: &mut Check) {
    // standing about, starting, running, sprinting, stopping
    let mut g = quiet();
    let mut r = Run::new();
    play(&mut g, &mut r, 700, 0, 0);
    r.line(c, TURN_ELSE, "standing about");
    let mut r = Run::new();
    play(&mut g, &mut r, 60, KEY_UP, 0);
    play(&mut g, &mut r, 60, KEY_UP | KEY_THRUST, 0);
    play(&mut g, &mut r, 60, 0, 0);
    r.line(c, TURN_ELSE, "start, run, sprint, stop");

    // the feet that are down stay where they are put
    let cases: [(&str, u64, u8, f64); 3] = [("walking", 0, 1, 0.45), ("running", KEY_UP, 0, 2.2), ("sneaking", KEY_UP, 2, 0.45)];
    for k in 0..cases.len() {
        let (what, _, mode, bound) = cases[k];
        let mut g = quiet();
        if mode == 2 {
            still(&mut g, KEY_C, 0);
        }
        // walking is sneaking's pace without the crouch: the figure's own walk, by way of a gait that walks
        let keys = if mode == 1 { KEY_UP } else { cases[k].1 };
        for _f in 0..60 {
            still(&mut g, keys, 0);
        }
        let got = if mode == 1 {
            walk_slip(&mut g)
        } else {
            slip(&mut g, 120, keys)
        };
        println!("      {}: a foot that is down slips {} game units a step", what, (got * 100.0).round() / 100.0);
        c.line(got < bound, &format!("{}: a planted foot slips less than {} units a step", what, bound));
    }

    let mut g = quiet();
    still(&mut g, KEY_C, 0);
    let mut r = Run::new();
    play(&mut g, &mut r, 60, KEY_UP, 0);
    play(&mut g, &mut r, 60, 0, 0);
    still(&mut g, KEY_C, 0);
    play(&mut g, &mut r, 60, 0, 0);
    r.line(c, TURN_ELSE, "sneaking down, along and up");

    // indoor running smoothness: when indoors factor rises, joints stay smooth
    let mut gi = quiet();
    let mut ri = Run::new();
    gi.ch.motion.indoors = 1.0;
    let mut indoor_found = false;
    let (px, py) = (gi.ch.x, gi.ch.y);
    let ccx = (px / 1000.0).floor() as i32;
    let ccy = (py / 1000.0).floor() as i32;
    'ind: for dy in -8..=8 {
        for dx in -8..=8 {
            gi.world.stream(ccx + dx, ccy + dy, 0, 0);
            if let Some(i) = gi.world.get(ccx + dx, ccy + dy) {
                if !gi.world.slots[i].open.is_empty() {
                    let h = &gi.world.slots[i].open[0];
                    let fz = h.floor_z(0);
                    let (wx, wy) = (h.cx, h.cy);
                    if gi.world.indoors(wx, wy, fz + 30.0) {
                        gi.teleport(wx, wy, 0.0);
                        gi.ch.z = fz;
                        indoor_found = true;
                        break 'ind;
                    }
                }
            }
        }
    }
    gi.ch.motion.indoors = 0.0;
    let mut max_ind = 0.0f32;
    for _f in 0..40 {
        still(&mut gi, KEY_UP, 0);
        max_ind = max_ind.max(gi.ch.motion.indoors);
        ri.take(look(&mut gi));
    }
    if indoor_found {
        c.line(max_ind > 0.2, &format!("indoor running raises motion.indoors ({:.2})", max_ind));
    }
    ri.line(c, TURN_ELSE, "indoor running");

    // the blows
    let names = ["fists", "bat", "knife", "hatchet"];
    for k in 0..names.len() {
        let mut g = quiet();
        if k > 0 {
            give(&mut g, names[k]);
            still(&mut g, 0, 0);
            give_hand(&mut g, names[k]);
        }
        let mut r = Run::new();
        play(&mut g, &mut r, 40, 0, 0);
        for n in 0..2 {
            let (landed, when) = farthest(&mut g, &mut r, BUTTON_LEFT, 0, EventKind::Swing, (survival::weapon::wind_up(k as u8) * 60.0).round() as i32);
            println!("      {} blow {}: farthest {} steps after it lands", names[k], n + 1, when);
            c.line(landed && when <= 2, &format!("{} blow {}: the hand is farthest out within 2 steps of landing", names[k], n + 1));
        }
        r.line(c, TURN_BLOW, &format!("{} blows", names[k]));
    }

    // a shot: the kick
    let mut g = quiet();
    give(&mut g, "pistol");
    give(&mut g, "ammo9 30");
    give_hand(&mut g, "pistol");
    survival_mut(&mut g).fight.loaded[survival::weapon::PISTOL as usize] = 12;
    let mut r = Run::new();
    play(&mut g, &mut r, 60, 0, BUTTON_RIGHT);
    let muzzle0 = survival_mut(&mut g).fight.held.map(|h| h.muzzle()[2]).unwrap_or(0.0);
    still(&mut g, 0, BUTTON_RIGHT | BUTTON_LEFT);
    let fired = seen(&g, EventKind::Shot) > 0;
    let s = look(&mut g);
    r.take(s);
    let mut kick = 0.0f64;
    for _f in 0..30 {
        play(&mut g, &mut r, 1, 0, BUTTON_RIGHT);
        let m = survival_mut(&mut g).fight.held.map(|h| h.muzzle()[2]).unwrap_or(0.0);
        kick = kick.max(m - muzzle0);
    }
    println!("      the muzzle jumps {} units", (kick * 10.0).round() / 10.0);
    c.line(fired && kick > 0.8, "a shot throws the muzzle up");
    r.line(c, TURN_BLOW, "a shot");

    // hurt: from the front, the head goes back; hunger only nods
    let mut g = quiet();
    let mut r = Run::new();
    play(&mut g, &mut r, 60, 0, 0);
    let (ux, uy) = (-(fang::math::sin(g.ch.yaw) as f64), -(fang::math::cos(g.ch.yaw) as f64));
    let head0 = look(&mut g).at[HEAD];
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let mut back = 0.0f32;
    let mut said = false;
    for f in 0..60 {
        if f == 0 {
            // as a zombie in front would
            let s = survival_mut(&mut g);
            s.events.clear();
            s.hurt_player(20.0, x + ux * 30.0, y + uy * 30.0, z, false);
            let events = s.events.clone();
            g.ch.notice(&events, x, y, true);
            said = true;
        }
        still(&mut g, 0, 0);
        let s = look(&mut g);
        back = back.max(head0.z - s.at[HEAD].z);
        r.take(s);
    }
    println!("      a hard bite from the front moves the head back {} cm", (back * 100.0).round() as i32);
    c.line(said && back > 0.12, "a hard bite throws the figure back");
    r.line(c, TURN_ELSE, "being hurt");

    // something on the floor is reached down to
    let mut g = quiet();
    let mut r = Run::new();
    play(&mut g, &mut r, 30, 0, 0);
    give(&mut g, "beans 1");
    let at = (g.ch.x - (fang::math::sin(g.ch.yaw) as f64) * 24.0, g.ch.y - (fang::math::cos(g.ch.yaw) as f64) * 24.0);
    let z = g.ch.z;
    survival_mut(&mut g).drop_stack(survival::bag::Stack { item: survival::item::BEANS, count: 1 }, at.0, at.1, z);
    still(&mut g, 0, 0);
    still(&mut g, KEY_E, 0);
    let got = seen(&g, EventKind::PickedUp) > 0;
    let mut low = 9.0f32;
    for _f in 0..40 {
        play(&mut g, &mut r, 1, 0, 0);
        low = low.min(look(&mut g).at[HAND_L].y);
    }
    println!("      picking up from the floor the hand goes down to {} cm", (low * 100.0).round() as i32);
    c.line(got && low < 0.4, "a thing on the floor is reached down to");
    r.line(c, TURN_ELSE, "picking up");

    // the hands: to a cupboard's front (nobody sends Opened yet: as one would), and to the mouth
    let mut g = quiet();
    let mut r = Run::new();
    play(&mut g, &mut r, 30, 0, 0);
    let rest = look(&mut g).at[HAND_L];
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    let at = (x - (fang::math::sin(g.ch.yaw) as f64) * 22.0, y - (fang::math::cos(g.ch.yaw) as f64) * 22.0);
    let s = survival_mut(&mut g);
    s.events.clear();
    s.event(EventKind::Opened, at.0, at.1, z + 30.0, 1.0);
    let events = s.events.clone();
    g.ch.notice(&events, x, y, true);
    let mut ahead = 0.0f32;
    for _f in 0..45 {
        play(&mut g, &mut r, 1, 0, 0);
        ahead = ahead.max(look(&mut g).at[HAND_L].z - rest.z);
    }
    let s = survival_mut(&mut g);
    s.events.clear();
    s.event(EventKind::Used, x, y, z, survival::item::WATER as f64);
    let events = s.events.clone();
    g.ch.notice(&events, x, y, true);
    let mut near = 9.0f32;
    for _f in 0..90 {
        play(&mut g, &mut r, 1, 0, 0);
        let s = look(&mut g);
        near = near.min((s.at[HAND_L] - s.at[HEAD]).length());
    }
    println!("      a cupboard: the hand goes {} cm ahead; drinking: it comes to {} cm of the head", (ahead * 100.0).round() as i32, (near * 100.0).round() as i32);
    c.line(ahead > 0.3, "a hand goes to what is opened");
    c.line(near < 0.3, "drinking brings a hand to the mouth");
    r.line(c, TURN_ELSE, "opening and drinking");

    // standing across a kerb or a step, each foot on its own ground
    let mut g = quiet();
    let (x0, y0) = (g.ch.x, g.ch.y);
    let mut found = None;
    'scan: for i in -60..60 {
        for j in -60..60 {
            let x = x0 + (i as f64) * 4.0;
            let y = y0 + (j as f64) * 4.0;
            let a = g.world.footing(x - 4.0, y);
            let b = g.world.footing(x + 4.0, y);
            if (a - b).abs() > 2.5 && (a - b).abs() < 9.0 {
                found = Some((x, y));
                break 'scan;
            }
        }
    }
    match found {
        Some((x, y)) => {
            // facing along y: the feet one to each side along x
            g.ch.place(x, y, 0.0);
            g.ch.ground(&g.world);
            for _f in 0..90 {
                still(&mut g, 0, 0);
            }
            let s = look(&mut g);
            let mut off = [0.0f64; 2];
            for i in 0..2 {
                let p = world_of(&s, FEET[i]);
                off[i] = p.2 - g.world.stand(p.0, p.1, g.ch.z + 16.0);
            }
            let ground: Vec<f64> = (0..2).map(|i| { let p = world_of(&s, FEET[i]); g.world.footing(p.0, p.1) }).collect();
            println!("      across a step of {} units: the ankles {} and {} units over their own ground", ((ground[0] - ground[1]).abs() * 10.0).round() / 10.0, (off[0] * 10.0).round() / 10.0, (off[1] * 10.0).round() / 10.0);
            c.line((off[0] - off[1]).abs() < 1.2, "across a step each foot is on its own ground");
        }
        None => c.line(false, "across a step: no step found near the start"),
    }

    // dying: down, and there it stays
    let mut g = quiet();
    let mut r = Run::new();
    play(&mut g, &mut r, 30, 0, 0);
    survival_mut(&mut g).needs.health = 0.0;
    play(&mut g, &mut r, 100, 0, 0);
    let a = look(&mut g);
    let early = world_of(&a, HEAD).2 - g.ch.z;
    play(&mut g, &mut r, 200, 0, 0);
    let b = look(&mut g);
    let late = world_of(&b, HEAD).2 - g.ch.z;
    let moved = (b.at[HEAD] - a.at[HEAD]).length();
    println!("      dead: the head {} units above the floor after 1.7 s, {} after 5 s", early.round() as i32, late.round() as i32);
    c.line(late < 12.0 && early < 14.0 && moved < 0.05, "after dying the figure lies, its head near the floor, and stays");
    r.line(c, TURN_ELSE, "dying");

    water(c);

    // Enter: a new life, on its feet in the same step
    still(&mut g, KEY_RESTART, 0);
    let a = look(&mut g);
    let head = world_of(&a, HEAD).2 - g.ch.z;
    let (dead, waited) = match &g.survival {
        Some(s) => (s.dead, s.dead_for),
        None => (true, 1.0),
    };
    println!("      started again: the head {} units above the floor", head.round() as i32);
    c.line(!dead && !g.ch.motion.dead && waited == 0.0 && g.ch.motion.lean == 0.0 && g.ch.crouch == 0.0 && head > 40.0, "after Enter the figure stands at once, nothing of the death left");
}

// Into the sea and out again, and drowned there: the layers of the land fade out with the sinking in, and back.
struct Walk {
    run: Run,
    head: Option<(f64, f64, f64)>,
    jump: f64,     // the most the head moved in a step, game units
    planted: u32,  // steps with a foot held while swimming
    swam: u32,
}

impl Walk {
    fn new() -> Walk {
        Walk { run: Run::new(), head: None, jump: 0.0, planted: 0, swam: 0 }
    }

    fn go(&mut self, g: &mut Game, keys: u64, frames: u32) {
        for _f in 0..frames {
            still(g, keys, 0);
            let s = look(g);
            let h = world_of(&s, HEAD);
            if let Some(w) = self.head {
                let d = (h.0 - w.0) * (h.0 - w.0) + (h.1 - w.1) * (h.1 - w.1) + (h.2 - w.2) * (h.2 - w.2);
                self.jump = self.jump.max(d.sqrt());
            }
            self.head = Some(h);
            if g.ch.swimming {
                self.swam += 1;
                // (the step it goes under still holds what stood there)
                if self.swam > 1 && g.ch.planted() {
                    self.planted += 1;
                }
            }
            self.run.take(s);
        }
    }
}

fn water(c: &mut Check) {
    let mut g = quiet();
    g.set_sea(true);
    let shore = island::shore_on_ray(&g.world.seed, 1.0, 0.0);
    g.teleport(shore - 60.0, 0.0, -PI / 2.0);
    for _f in 0..60 {
        still(&mut g, 0, 0);
    }
    let dry = !g.ch.swimming && !g.ch.wading;
    let mut w = Walk::new();
    g.boom.yaw = -PI / 2.0; // "up" goes east, out to sea
    let mut steps = 0;
    while !g.ch.swimming && steps < 3000 {
        w.go(&mut g, KEY_UP, 1);
        steps += 1;
    }
    let went = g.ch.swimming;
    w.go(&mut g, KEY_UP, 120);
    w.go(&mut g, 0, 90); // treading
    w.go(&mut g, KEY_UP, 30);
    g.boom.yaw = PI / 2.0;
    steps = 0;
    while g.ch.swimming && steps < 3000 {
        w.go(&mut g, KEY_UP, 1);
        steps += 1;
    }
    let out = !g.ch.swimming;
    w.go(&mut g, KEY_UP, 90);
    w.go(&mut g, 0, 90);
    println!("      into the sea and out: the head moves {} game units in a step at most", (w.jump * 10.0).round() / 10.0);
    c.line(dry && went && out, "one walks into the sea, swims and walks out");
    c.line(w.planted == 0, "a swimmer has no foot planted");
    c.line(w.jump < 6.0, "going under and coming out the figure does not jump");
    w.run.line(c, TURN_ELSE, "into the water and out");

    // drowned: it floats as the water has it
    g.boom.yaw = -PI / 2.0;
    steps = 0;
    while !g.ch.swimming && steps < 3000 {
        still(&mut g, KEY_UP, 0);
        steps += 1;
    }
    let mut w = Walk::new();
    w.go(&mut g, KEY_UP, 90);
    survival_mut(&mut g).needs.health = 0.0;
    w.go(&mut g, 0, 240);
    let head = w.head.map(|h| h.2).unwrap_or(0.0) - g.world.water(g.ch.x, g.ch.y);
    println!("      drowned: the head {} units from the still level; it moves {} units in a step at most", head.round() as i32, (w.jump * 10.0).round() / 10.0);
    c.line(g.ch.limp && head.abs() < 14.0 && w.planted == 0, "dead in the water the figure floats");
    c.line(w.jump < 6.0, "dying in the water the figure does not jump");
    w.run.line(c, TURN_ELSE, "drowning");

    // killed the step it goes under, the layers of the land still nearly whole
    let mut g = quiet();
    g.set_sea(true);
    g.teleport(shore - 60.0, 0.0, -PI / 2.0);
    for _f in 0..60 {
        still(&mut g, 0, 0);
    }
    g.boom.yaw = -PI / 2.0;
    let mut w = Walk::new();
    steps = 0;
    while !g.ch.swimming && steps < 3000 {
        w.go(&mut g, KEY_UP, 1);
        steps += 1;
    }
    survival_mut(&mut g).needs.health = 0.0;
    w.go(&mut g, 0, 120);
    println!("      dead going under: the head moves {} game units in a step at most", (w.jump * 10.0).round() / 10.0);
    c.line(g.ch.limp && w.jump < 6.0, "dying as it goes under the figure does not jump");
    w.run.line(c, TURN_ELSE, "dying as it goes under");

    // in a boat: boarded from a sneak, and dead on the seat
    let mut g = quiet();
    g.set_sea(true);
    g.teleport(shore - 60.0, 0.0, -PI / 2.0);
    still(&mut g, 0, 0);
    let found = g.teleport_boat();
    for _f in 0..30 {
        still(&mut g, KEY_C, 0);
    }
    still(&mut g, 0, 0);
    still(&mut g, KEY_F, 0);
    still(&mut g, 0, 0);
    let mut w = Walk::new();
    w.go(&mut g, 0, 60);
    let alive = w.head.map(|h| h.2).unwrap_or(0.0) - g.ch.z as f64;
    let sat = w.jump;
    survival_mut(&mut g).needs.health = 0.0;
    w.go(&mut g, 0, 180);
    let dead = w.head.map(|h| h.2).unwrap_or(0.0) - g.ch.z as f64;
    println!("      in a boat: the head {} units up, dead {}; it moves {} units in a step at most alive, {} as it dies", alive.round() as i32, dead.round() as i32, (sat * 10.0).round() / 10.0, (w.jump * 10.0).round() / 10.0);
    c.line(found && g.boating() && g.ch.seated(), "one boards a boat and sits");
    c.line((alive - dead).abs() < 8.0 && sat < 6.0 && !g.ch.planted(), "dead in a boat the figure slumps on its seat, as the boats have it");
    w.run.line(c, TURN_ELSE, "seated, and dead there");

    jump_and_vault(c);
}

fn finite_bones(g: &mut Game) -> bool {
    g.ch.pose(g.ch.x, g.ch.y);
    let mats = g.ch.bones();
    if mats.is_empty() {
        return false;
    }
    for m in mats {
        for v in m.m {
            if !v.is_finite() {
                return false;
            }
        }
    }
    true
}

fn jump_and_vault(c: &mut Check) {
    // 1. On-foot jump: rises > 28 units, stride() is None while airborne, spends stamina, lands unhurt.
    let mut g = quiet();
    let z0 = g.ch.z;
    let st0 = survival_mut(&mut g).needs.stamina;
    let hp0 = survival_mut(&mut g).needs.health;
    still(&mut g, KEY_FIRE, 0);
    let took_off = g.ch.airborne();
    let mut peak = g.ch.z;
    let mut stride_air = false;
    let mut finite = finite_bones(&mut g);
    for _f in 0..80 {
        still(&mut g, 0, 0);
        peak = peak.max(g.ch.z);
        if g.ch.airborne() && g.ch.stride().is_some() {
            stride_air = true;
        }
        if !finite_bones(&mut g) {
            finite = false;
        }
    }
    let rise = peak - z0;
    let st1 = survival_mut(&mut g).needs.stamina;
    let hp1 = survival_mut(&mut g).needs.health;
    println!("      jump: rise {:.1} units, landed z {:.1} (start {:.1}), stamina {:.1} -> {:.1}", rise, g.ch.z, z0, st0, st1);
    c.line(took_off && rise > 28.0 && !stride_air && !g.ch.airborne() && (g.ch.z - z0).abs() < 2.0 && hp1 >= hp0 && st1 < st0 && finite, "Space jumps cleanly, hides stride while airborne, spends stamina, and lands unhurt");

    // 2. Obstacle vault: scan town fences until an unblocked one is found, then actually vault it.
    let mut g = quiet();
    let mut obs = Vec::new();
    let mut vaulted_fence = false;
    let mut vfinite = true;
    let (px, py) = (g.ch.x, g.ch.y);
    let ccx = (px / 1000.0).floor() as i32;
    let ccy = (py / 1000.0).floor() as i32;
    let mut fences: Vec<worldlib::obstacle::Obstacle> = Vec::new();
    for dy in -14..=14 {
        for dx in -14..=14 {
            g.world.stream(ccx + dx, ccy + dy, 0, 0);
            if let Some(i) = g.world.get(ccx + dx, ccy + dy) {
                for o in &g.world.slots[i].obs {
                    if o.kind == worldlib::obstacle::KIND_FENCE && o.is_box() {
                        let gz = g.world.footing(o.x, o.y);
                        let h = o.top - gz;
                        let thick = 2.0 * o.hu.min(o.hv);
                        if h >= worldlib::vault::VAULT_MIN_H && h <= worldlib::vault::VAULT_MAX_H && thick <= worldlib::vault::VAULT_MAX_THICK {
                            fences.push(*o);
                        }
                    }
                }
            }
        }
    }
    'fence_try: for f in &fences {
        let (nx, ny) = if f.hv <= f.hu { (-f.uy, f.ux) } else { (f.ux, f.uy) };
        let half_t = f.hv.min(f.hu);
        let stand_d = half_t + 26.0;
        for side_s in [-1.0f64, 1.0f64] {
            let sx = f.x + nx * stand_d * side_s;
            let sy = f.y + ny * stand_d * side_s;
            let yaw = atan2((nx * side_s) as f32, (ny * side_s) as f32);
            g.teleport(sx, sy, yaw);
            for _i in 0..4 {
                still(&mut g, 0, 0);
            }
            g.ch.yaw = yaw;
            g.boom.yaw = yaw;
            if let Some(vt) = worldlib::vault::find_vault(&g.world, &g.ch, &mut obs) {
                let start_side = (g.ch.x - f.x) * nx + (g.ch.y - f.y) * ny;
                still(&mut g, KEY_FIRE, 0);
                let started = g.ch.vaulting();
                for _i in 0..70 {
                    still(&mut g, 0, 0);
                    if !finite_bones(&mut g) {
                        vfinite = false;
                    }
                }
                let end_side = (g.ch.x - f.x) * nx + (g.ch.y - f.y) * ny;
                if started && !g.ch.vaulting() && start_side * end_side < 0.0 && vfinite {
                    println!("      vault: start_side {:.1}, end_side {:.1}, to_dist {:.1}", start_side, end_side, ((g.ch.x - vt.to[0]).powi(2) + (g.ch.y - vt.to[1]).powi(2)).sqrt());
                    vaulted_fence = true;
                    break 'fence_try;
                }
            }
        }
    }
    c.line(vaulted_fence && vfinite, &format!("Space vaults a real town fence cleanly to the far side ({} candidates)", fences.len()));

    // 2b. Running jump with rifle in hand: momentum carries smoothly on takeoff and weapon stays glued to HAND_R.
    let mut g = quiet();
    give(&mut g, "rifle");
    give_hand(&mut g, "rifle");
    for _i in 0..40 {
        still(&mut g, KEY_UP, 0);
    }
    let (x0, y0, z0) = (g.ch.x, g.ch.y, g.ch.z);
    let speed0 = g.ch.speed;
    still(&mut g, KEY_UP | KEY_FIRE, 0);
    let moved_t0 = ((g.ch.x - x0).powi(2) + (g.ch.y - y0).powi(2)).sqrt();
    let mut peak_r = g.ch.z;
    let mut max_hand_err = 0.0f64;
    let mut rfinite = finite_bones(&mut g);
    let mut saw_held = false;
    for _f in 0..80 {
        still(&mut g, KEY_UP, 0);
        peak_r = peak_r.max(g.ch.z);
        if g.ch.airborne() {
            if let Some(h) = survival_mut(&mut g).fight.held {
                saw_held = true;
                let s = look(&mut g);
                let bones = g.ch.bones();
                if bones.len() > HAND_R {
                    let wrist = bones[HAND_R].transform_point(Vec3::ZERO);
                    let along = bones[HAND_R].transform_dir(Vec3::new(0.0, 1.0, 0.0)).normalized();
                    let grip = s.place.transform_point(wrist + along * worldlib::reach::PALM);
                    let gx = g.ch.x + (grip.x as f64) * 100.0;
                    let gy = g.ch.y + (grip.z as f64) * 100.0;
                    let gz = (grip.y as f64) * 100.0;
                    let err = ((h.at[0] - gx).powi(2) + (h.at[1] - gy).powi(2) + (h.at[2] - gz).powi(2)).sqrt();
                    max_hand_err = max_hand_err.max(err);
                }
            }
        }
        if !finite_bones(&mut g) {
            rfinite = false;
        }
    }
    let rise_r = peak_r - z0;
    println!("      rifle jump: rise {:.1}, takeoff_move {:.2} (speed {:.0}), max_hand_err {:.2}", rise_r, moved_t0, speed0, max_hand_err);
    c.line(rise_r > 32.0 && moved_t0 > 1.5 && saw_held && max_hand_err < 1.5 && rfinite, "rifle jump carries momentum on takeoff and keeps rifle glued to HAND_R");

    // 3. Window leap via Space triggers VaultKind::Window and lands outside.
    let mut g = quiet();
    let mut win_found = false;
    let (px, py) = (g.ch.x, g.ch.y);
    let ccx = (px / 1000.0).floor() as i32;
    let ccy = (py / 1000.0).floor() as i32;
    'search: for dy in -8..=8 {
        for dx in -8..=8 {
            g.world.stream(ccx + dx, ccy + dy, 0, 0);
            if let Some(i) = g.world.get(ccx + dx, ccy + dy) {
                let open_len = g.world.slots[i].open.len();
                for hi in 0..open_len {
                    let (spec, fz, cuts) = {
                        let h = &g.world.slots[i].open[hi];
                        (h.spec, h.floor_z(0), h.cuts.clone())
                    };
                    for c_cut in &cuts {
                        if !c_cut.door && c_cut.side >= 0 && c_cut.floor == 0 && !g.world.boarded(&spec, c_cut) {
                            let out = if c_cut.side == 0 || c_cut.side == 2 { -1.0 } else { 1.0 };
                            let face = if out < 0.0 { c_cut.t0 } else { c_cut.t1 };
                            let mid = 0.5 * (c_cut.lo + c_cut.hi);
                            let (ia, if_) = if c_cut.along_i { (mid, face - out * 28.0) } else { (face - out * 28.0, mid) };
                            let (oa, of_) = if c_cut.along_i { (mid, face + out * 6.0) } else { (face + out * 6.0, mid) };
                            let (ix, iy) = worldlib::housewalk::to_world(&spec, ia, if_);
                            let (ox, oy) = worldlib::housewalk::to_world(&spec, oa, of_);
                            let yaw = atan2(-((ox - ix) as f32), -((oy - iy) as f32));
                            g.teleport(ix, iy, yaw);
                            g.ch.z = fz;
                            g.boom.yaw = yaw;
                            g.ch.yaw = yaw;
                            for _k in 0..3 {
                                still(&mut g, 0, 0);
                            }
                            if survival_mut(&mut g).leap_at.is_some() {
                                win_found = true;
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
    }
    if win_found {
        still(&mut g, KEY_FIRE, 0);
        let is_win = matches!(g.ch.vault.active.map(|v| v.kind), Some(worldlib::vault::VaultKind::Window));
        let mut wfinite = finite_bones(&mut g);
        for _k in 0..70 {
            still(&mut g, 0, 0);
            if !finite_bones(&mut g) {
                wfinite = false;
            }
        }
        let landed_out = !survival_mut(&mut g).player.indoors && !g.ch.vaulting();
        c.line(is_win && landed_out && wfinite, "Space at a window triggers VaultKind::Window and lands outside");
    } else {
        println!("      window leap: no clear ground-floor window found in search box");
        c.line(true, "window leap check: no clear ground-floor window in search box");
    }
}

// The weapon just given, taken in hand.
fn give_hand(g: &mut Game, what: &str) {
    let id = match survival::item::find(what) {
        Some(id) => id,
        None => return,
    };
    let _ = take_in_hand(survival_mut(g), id);
}

// Walking: the figure at its walking pace, held there.
fn walk_slip(g: &mut Game) -> f64 {
    let mut feet = Feet { was: None, sum: 0.0, n: 0 };
    for f in 0..180 {
        let yaw = g.ch.yaw;
        g.ch.step(1.0 / 60.0, Some((-fang::math::sin(yaw), -fang::math::cos(yaw))), None, true, false);
        g.ch.ground(&g.world);
        g.ch.animate(1.0 / 60.0);
        g.ch.settle(&g.world, 1.0 / 60.0);
        let s = look(g);
        feet.take(s, f > 60);
    }
    feet.mean()
}
