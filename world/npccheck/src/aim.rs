// aim - laying a gun (survival::npcaim): the true lay hits, and a better level hits more. No world: the Views are made here, as survive_npceyes.rs makes them,
// and the shots go by the game's own rules (survival::weapon and ballistics), with the bloom, climb and sway of a gun aimed standing.

use fang::math::{atan2, cos, sin, TWO_PI};
use fang::rng::Rng;
use survival::ballistics::{self, Hold, Round};
use survival::npc::{self, Level, Nature, Role, Skill, ALL_LEVELS, LEVELS};
use survival::npcaim::Aimer;
use survival::npcio::{wrap, Contact, Fall, View, FOE, LONG_AGO, PERSON};
use survival::weapon::{self, Target};

use crate::Tally;

const STEP: f64 = 1.0 / 30.0;
const SECONDS: f64 = 10.0; // of shooting at one target
const SEEDS: u32 = 240;
const CHEST: f64 = 42.0; // over the feet (worldlib's)
const JUDGE: f64 = 0.25; // seconds in which the eyes get how fast somebody goes (survive_npceyes.rs)
const RUN: f64 = 185.0;
const SPRINT: f64 = 290.0;
const WIND: f64 = 180.0; // units a second at most: a wind of 0.3

// What there is to shoot at.
#[derive(Clone, Copy)]
struct Scene {
    weapon: u8,
    metres: f64,
    moving: bool,  // across: every other seed runs, the others sprint, and turns about now and then
    flying: bool,
    // ---- for the true lay only: none of the above's dice
    set: bool,     // the target's way and the wind are these, and the body shakes nothing
    goes: [f64; 2], // to its left (+x here) and nearer
    wind: [f64; 2],
    height: f64,   // of its feet over the shooter's
}

fn scene(weapon: u8, metres: f64, moving: bool, flying: bool) -> Scene {
    Scene { weapon: weapon, metres: metres, moving: moving, flying: flying, set: false, goes: [0.0, 0.0], wind: [0.0, 0.0], height: 0.0 }
}

#[derive(Clone, Copy, PartialEq)]
struct Out {
    shots: u32,
    hits: u32, // of the shots: any pellet of one
    heads: u32,
    first: f64, // seconds to the first hit; SECONDS: none
}

#[derive(Clone, Copy)]
struct Flying {
    round: Round,
    shot: u32,
}

struct Range {
    target: [f64; 3], // the feet
    shots: Vec<bool>, // hit yet
    fall: Fall,
    out: Out,
}

impl Range {
    fn hit(&mut self, shot: u32, zone: u8, t: f64) {
        if !self.shots[shot as usize] {
            self.shots[shot as usize] = true;
            self.out.hits += 1;
            if zone == weapon::ZONE_HEAD {
                self.out.heads += 1;
            }
            self.out.first = self.out.first.min(t);
        }
    }

    // The round has come by at `p`: how the shooter sees it go by the chest it stands at now.
    fn fell(&mut self, p: [f64; 3], hit: bool) {
        let t = self.target;
        let aside = wrap(atan2(-(p[0] as f32), -(p[1] as f32)) - atan2(-(t[0] as f32), -(t[1] as f32)));
        let over = atan2((p[2] - CHEST) as f32, flat(p) as f32) - atan2(t[2] as f32, flat(t) as f32);
        self.fall = Fall { age: 0.0, hit: hit, aside: aside, over: over };
    }
}

fn flat(p: [f64; 3]) -> f64 {
    (p[0] * p[0] + p[1] * p[1]).sqrt()
}

fn automatic(w: u8) -> bool {
    w == weapon::SMG || w == weapon::AK || w == weapon::CARBINE
}

// One of `skill` shoots at one target for SECONDS.
fn shoot(skill: &Skill, s: Scene, seed: u32) -> Out {
    let mut rng = Rng::new(seed.wrapping_mul(7919).wrapping_add(17));
    let mut body = Rng::new(seed.wrapping_mul(104729).wrapping_add(3));
    let mut aimer = Aimer::new(seed.wrapping_mul(31).wrapping_add(5));
    let w = s.weapon;
    let def = weapon::def(w);
    let load = ballistics::load(w);
    let far = s.metres * ballistics::METRE;
    let bound = (far * 0.3).max(200.0);
    // the shooter's feet are at the origin and it looks along -y to begin with (yaw 0): its left is -x
    let none = Fall { age: LONG_AGO, hit: false, aside: 0.0, over: 0.0 };
    let mut r = Range { target: [0.0, -far, s.height], shots: Vec::new(), fall: none, out: Out { shots: 0, hits: 0, heads: 0, first: SECONDS } };
    let mut speed = [0.0, 0.0];
    let mut turns = 1.0e9;
    let mut wind = s.wind;
    if s.set {
        speed = [-s.goes[0], s.goes[1]];
    } else {
        if s.moving {
            r.target[0] = (rng.next_f32() as f64 - 0.5) * bound;
            speed = [if seed & 1 == 0 { RUN } else { SPRINT } * if rng.next_f32() < 0.5 { 1.0 } else { -1.0 }, 0.0];
            turns = 1.0 + 2.0 * rng.next_f32() as f64;
        }
        let blows = WIND * rng.next_f32() as f64;
        let to = rng.next_f32() * TWO_PI;
        if s.flying {
            wind = [blows * cos(to) as f64, blows * sin(to) as f64];
        }
    }
    let mut judged = speed;
    let mut look = atan2(-(r.target[0] as f32), -(r.target[1] as f32)) + if s.set { 0.0 } else { (rng.next_f32() - 0.5) * 1.2 };
    let mut pitch: f32 = 0.0;
    let zero = ballistics::zeros(w)[ballistics::usual(w)];
    let began = 100.0 * rng.next_f32() as f64;
    let mut loaded = def.magazine;
    let mut reload = 0.0;
    let mut wait = 0.0;
    let mut hold = if s.set { 1.0 } else { 0.0 }; // seconds until the next aimed shot, at the earliest
    let mut since = 10.0;
    let mut bloom = weapon::BLOOM_BASE;
    let mut burst = 0;
    let mut flying: Vec<Flying> = Vec::new();
    let mut view = View::new(Role::Fighter, Nature::Hostile);
    view.dt = STEP as f32;
    view.arm.weapon = w;
    view.arm.gun = true;
    view.arm.magazine = def.magazine;
    view.air.flying = s.flying;
    view.air.zero = zero as f32;
    let steps = (SECONDS / STEP) as u32;
    let mut n = 0;
    while n < steps || (flying.len() > 0 && n < steps + 120) {
        let t = n as f64 * STEP;
        // ---- the target goes its way
        if !s.set && s.moving {
            turns -= STEP;
            if turns <= 0.0 || (r.target[0] * speed[0] > 0.0 && r.target[0].abs() > bound) {
                speed[0] = -speed[0];
                turns = 1.0 + 2.0 * rng.next_f32() as f64;
            }
        }
        r.target[0] += speed[0] * STEP;
        r.target[1] += speed[1] * STEP;
        judged = [judged[0] + (speed[0] - judged[0]) * STEP / JUDGE, judged[1] + (speed[1] - judged[1]) * STEP / JUDGE];
        wait = (wait - STEP).max(0.0);
        hold = (hold - STEP).max(0.0);
        since += STEP;
        r.fall.age += STEP as f32;
        if reload > 0.0 {
            reload -= STEP;
            if reload <= 0.0 {
                loaded = def.magazine;
            }
        }
        let now = weapon::bloom_recovered(bloom, (since - def.cooldown).max(0.0));
        let cone = if s.set { 0.0 } else { weapon::cone(w, true, false, false, now) };
        // ---- what it sees, as survive_npceyes.rs has it
        let (dx, dy) = (r.target[0], r.target[1]);
        let d = flat(r.target).max(1.0);
        let (sn, cs) = (sin(look) as f64, cos(look) as f64);
        view.time = began + t;
        view.me.pitch = pitch;
        view.arm.loaded = loaded;
        view.arm.reload = reload.max(0.0) as f32;
        view.arm.wait = wait as f32;
        view.arm.cone = cone as f32;
        view.air.across = (-wind[0] * cs + wind[1] * sn) as f32;
        view.air.along = (-wind[0] * sn - wind[1] * cs) as f32;
        view.fall = r.fall;
        let mut c = Contact::none();
        c.what = PERSON;
        c.side = FOE;
        c.id = 100;
        c.bearing = wrap(atan2(-(dx as f32), -(dy as f32)) - look);
        c.rise = atan2(r.target[2] as f32, d as f32);
        c.distance = d as f32;
        c.across = ((judged[0] * dy - judged[1] * dx) / d) as f32;
        c.towards = (-(judged[0] * dx + judged[1] * dy) / d) as f32;
        c.sure = 1.0;
        c.open = 1.0;
        view.known[0] = c;
        // ---- it lays the gun, the body turns, and then the trigger
        let lay = aimer.step(&view, &c, skill);
        look = wrap(look + lay.turn);
        pitch = (pitch + lay.tilt).max(-1.2).min(1.2);
        let mut fires = false;
        if n < steps && reload <= 0.0 && loaded > 0 && wait <= 1.0e-9 {
            if burst > 0 {
                burst -= 1;
                fires = true;
            } else if hold <= 1.0e-9 && lay.chance as f64 >= skill.patience {
                burst = if automatic(w) { (skill.burst as u32).max(1) - 1 } else { 0 };
                fires = true;
            }
        }
        if fires {
            let shot = r.out.shots;
            r.out.shots += 1;
            r.shots.push(false);
            let flatly = cos(pitch) as f64;
            let ahead = [-(sin(look) as f64) * flatly, -(cos(look) as f64) * flatly];
            let mut yaw = atan2(ahead[1] as f32, ahead[0] as f32) as f64;
            let mut up = pitch as f64;
            if !s.set {
                let heavy = w != weapon::PISTOL && w != weapon::SMG;
                let sway = ballistics::sway(view.time, Hold { crouch: 0.0, moving: false, stamina: 100.0, breath: 0.0, heavy: heavy, prone: 0.0, factor: 1.0 });
                yaw += sway.0;
                up += sway.1;
            }
            // the cone of the hands, as survive_fight.rs throws a shot inside it
            let off = (body.next_f32() as f64).sqrt() * cone;
            let round = body.next_f32() * TWO_PI;
            yaw += off * cos(round) as f64;
            up += off * sin(round) as f64;
            let from = [0.0, 0.0, CHEST];
            if s.flying {
                for _k in 0..load.pellets {
                    let rolls = (body.next_f32() as f64, body.next_f32() as f64);
                    flying.push(Flying { round: ballistics::fire(w, from, yaw, up, zero, rolls, load.pattern), shot: shot });
                }
            } else {
                let who = [Target { x: r.target[0], y: r.target[1], z: r.target[2], radius: npc::GIRTH, scale: 1.0 }];
                for k in 0..def.pellets {
                    let a = (yaw + weapon::pellet_offset(w, k)) as f32;
                    let flat_way = cos(up as f32) as f64;
                    let way = [cos(a) as f64 * flat_way, sin(a) as f64 * flat_way, sin(up as f32) as f64];
                    let to = [from[0] + way[0] * 6000.0, from[1] + way[1] * 6000.0, from[2] + way[2] * 6000.0];
                    let met = ballistics::met(&who, from, to);
                    if let Some((_, zone, _)) = met {
                        r.hit(shot, zone, t);
                    }
                    if k == def.pellets / 2 {
                        let at = d / flat_way;
                        r.fell([way[0] * at, way[1] * at, CHEST + way[2] * at], met.is_some());
                    }
                }
            }
            loaded -= 1;
            wait = def.cooldown;
            since = 0.0;
            bloom = weapon::bloom_after_shot(now);
            pitch += (ballistics::climb(w) * ballistics::KEPT) as f32 * if s.set { 0.0 } else { 1.0 };
            if burst == 0 {
                hold = skill.pause;
            }
            if loaded == 0 {
                reload = def.reload;
                burst = 0;
            }
        }
        // ---- the rounds in the air. The target goes on while they fly: its way of this step is taken off theirs.
        let mut k = 0;
        while k < flying.len() {
            let mut f = flying[k];
            let (a, b) = ballistics::step(&mut f.round, STEP, wind);
            let b = [b[0] - speed[0] * STEP, b[1] - speed[1] * STEP, b[2]];
            let who = [Target { x: r.target[0], y: r.target[1], z: r.target[2], radius: npc::GIRTH, scale: 1.0 }];
            let met = ballistics::met(&who, a, b);
            if let Some((_, zone, _)) = met {
                r.hit(f.shot, zone, t + STEP);
            }
            let away = flat(r.target);
            let (near, past) = (flat(a), flat(b));
            if near < away && past >= away {
                let share = (away - near) / (past - near);
                r.fell([a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share, a[2] + (b[2] - a[2]) * share], met.is_some());
            }
            if met.is_some() || past >= away + 40.0 || b[2] < r.target[2].min(0.0) || ballistics::spent(&f.round) {
                flying.remove(k);
            } else {
                flying[k] = f;
                k += 1;
            }
        }
        n += 1;
    }
    r.out
}

// Many of them: hits of the shots, hits a second, and seconds to the first hit.
#[derive(Clone, Copy)]
struct Sum {
    share: f64,
    rate: f64,
    first: f64,
    heads: f64,
}

fn many(skill: &Skill, s: Scene, seeds: u32) -> Sum {
    let (mut shots, mut hits, mut heads, mut first) = (0, 0, 0, 0.0);
    for seed in 0..seeds {
        let o = shoot(skill, s, seed);
        shots += o.shots;
        hits += o.hits;
        heads += o.heads;
        first += o.first;
    }
    Sum { share: hits as f64 / shots.max(1) as f64, rate: hits as f64 / (seeds as f64 * SECONDS), first: first / seeds as f64, heads: heads as f64 / hits.max(1) as f64 }
}

// One who makes no mistake at all.
fn faultless(head: f64) -> Skill {
    let mut k = Skill::of(Level::Elite);
    for name in ["reaction", "first", "steady", "track", "range", "correct"] {
        k.set(name, 0.0);
    }
    k.set("lead", 1.0);
    k.set("windage", 1.0);
    k.set("head", head);
    k.set("pause", 0.5);
    k
}

// The levels as npc.rs's TABLE has them, but for three numbers, which are proposed for it. With its pauses (0.9, 0.7, 0.5, 0.35 s) and bursts (6, 4, 3, 3) an
// automatic weapon gets off 4.3, 4.0, 4.3 and 5.5 rounds a second, so a regular hits less often than a rookie where both hit nearly always; and a pause
// of 0.35 s is shorter than a pistol's cooldown and the bloom's grace together, so an elite's pistol never comes back to rest. With a lead of 0.55 a regular
// hits a running man with a submachine gun at 25 m, rounds flying, no more often a second than a rookie (0.35 and 0.38).
fn level(l: Level) -> Skill {
    let mut k = Skill::of(l);
    let i = l.index();
    k.set("burst", [6.0, 4.0, 4.0, 4.0][i]);
    k.set("pause", [0.9, 0.55, 0.5, 0.45][i]);
    if l == Level::Regular {
        k.set("lead", 0.65);
    }
    k
}

// The true lay: with no error there is no miss, but for what a load strays by itself.
fn true_lay(t: &mut Tally) {
    let ways: [([f64; 2], [f64; 2], f64); 8] = [
        ([0.0, 0.0], [0.0, 0.0], 0.0),
        ([SPRINT, 0.0], [0.0, 0.0], 0.0),
        ([-SPRINT, 0.0], [0.0, 0.0], 0.0),
        ([0.0, RUN], [0.0, 0.0], 0.0),
        ([0.0, 0.0], [300.0, 0.0], 0.0),
        ([RUN, 0.0], [-300.0, 100.0], 0.0),
        ([0.0, 0.0], [0.0, 0.0], 250.0),
        ([0.0, 0.0], [0.0, 0.0], -250.0),
    ];
    let perfect = faultless(0.0);
    let heads = faultless(1.0);
    for flying in [false, true] {
        let mut worst: f64 = 1.0;
        let mut head: f64 = 1.0;
        for w in [weapon::PISTOL, weapon::RIFLE, weapon::MOSIN, weapon::AK] {
            for metres in [10.0, 25.0, 50.0] {
                for way in ways {
                    let mut s = scene(w, metres, false, flying);
                    s.set = true;
                    s.goes = way.0;
                    s.wind = if flying { way.1 } else { [0.0, 0.0] };
                    s.height = way.2;
                    // (one who comes on for ten seconds would go by: a slow one then)
                    if way.0[1] > 0.0 {
                        s.goes[1] = way.0[1].min(far_left(metres));
                    }
                    let sum = many(&perfect, s, 2);
                    if sum.share < 0.95 {
                        println!("      {} at {} m, way {:?}, wind {:?}, height {}, flying {}: {:.0} % hit", weapon::def(w).name, metres, way.0, way.1, way.2, flying, 100.0 * sum.share);
                    }
                    worst = worst.min(sum.share);
                }
                let mut s = scene(w, metres, false, flying);
                s.set = true;
                head = head.min(many(&heads, s, 2).heads);
            }
        }
        let how = if flying { "with flying rounds" } else { "with rounds that are there at once" };
        t.line(worst >= 0.95, &format!("the true lay hits {}: at worst {:.0} % of the shots", how, 100.0 * worst));
        t.line(head >= 0.9, &format!("and one laid for the head hits it: at worst {:.0} % of the hits", 100.0 * head));
    }
}

fn far_left(metres: f64) -> f64 {
    (metres * ballistics::METRE - 100.0) / SECONDS
}

const NAMES: [(u8, &str); 6] = [(weapon::PISTOL, "pistol"), (weapon::SHOTGUN, "shotgun"), (weapon::SMG, "smg"), (weapon::AK, "ak"), (weapon::MOSIN, "mosin"), (weapon::RIFLE, "rifle")];

fn table(t: &mut Tally) {
    println!("      share of shots that hit (%) / seconds to the first hit (of {} s); rookie, regular, veteran, elite", SECONDS as u32);
    println!("      weapon    m target  | rounds there at once                    | flying rounds");
    let (mut falls, mut unclear, mut easier, mut helpless) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut far_moving = [[0.0f64; 2]; LEVELS]; // shares summed, by level and ballistics
    let mut sure = [0.0; 2];
    let mut all = [0.0; 2]; // hits a second, rookie and elite, all rows together
    for metres in [10.0, 25.0, 50.0, 90.0] {
        for (w, name) in NAMES {
            if metres > 50.0 && w != weapon::AK && w != weapon::MOSIN && w != weapon::RIFLE {
                continue;
            }
            for moving in [false, true] {
                let mut row = format!("      {:8}{:3} {:7}", name, metres as u32, if moving { "moving" } else { "still" });
                let mut share = [[0.0; 2]; LEVELS];
                for flying in [false, true] {
                    row.push_str(" |");
                    let mut rates = [0.0; LEVELS];
                    let mut rookie = 0.0;
                    for l in ALL_LEVELS {
                        let i = l.index();
                        let sum = many(&level(l), scene(w, metres, moving, flying), SEEDS);
                        row.push_str(&format!(" {:3.0}/{:<4.1}", 100.0 * sum.share, sum.first));
                        rates[i] = sum.rate;
                        if l == Level::Rookie {
                            rookie = sum.share;
                        }
                        share[i][flying as usize] = sum.share;
                        if metres == 10.0 && !moving && l == Level::Rookie && sum.rate <= 0.0 {
                            helpless.push(name);
                        }
                        if metres == 50.0 && !moving && w == weapon::RIFLE && l == Level::Elite {
                            sure[flying as usize] = sum.share;
                        }
                    }
                    let (goes, how) = (if moving { "moving" } else { "still" }, if flying { "flying" } else { "at once" });
                    let what = format!("{} at {} m, {}, {}: {:.2} {:.2} {:.2} {:.2} hits a second", name, metres, goes, how, rates[0], rates[1], rates[2], rates[3]);
                    for i in 1..LEVELS {
                        if rates[i] < rates[i - 1] * 0.95 - 0.01 {
                            falls.push(what.clone());
                            break;
                        }
                    }
                    // (where a rookie hits nearly every shot, or a shell flies as a cloud, how fast the gun goes is the ceiling: more is enough there)
                    let ceiling = rookie > 0.8 || (flying && w == weapon::SHOTGUN);
                    if rates[3] <= rates[0] || (!ceiling && rates[3] < rates[0] * 1.3) {
                        unclear.push(what);
                    }
                    all[0] += rates[0];
                    all[1] += rates[3];
                }
                println!("{}", row);
                // (the pellets of a shell that flies are a cloud, which finds one that a line of five goes past: not held to this)
                if moving && metres >= 50.0 && w != weapon::SHOTGUN {
                    for i in 0..LEVELS {
                        far_moving[i][0] += share[i][0];
                        far_moving[i][1] += share[i][1];
                        if share[i][1] > share[i][0] + 0.02 {
                            easier.push(format!("{} at {} m, {}: {:.0} % at once, {:.0} % flying", name, metres, ALL_LEVELS[i].name(), 100.0 * share[i][0], 100.0 * share[i][1]));
                        }
                    }
                }
            }
        }
    }
    said(t, &falls, "in every row a better level hits no less often a second");
    if all[1] < all[0] * 2.0 {
        unclear.push(format!("all rows: {:.1} and {:.1} hits a second", all[0], all[1]));
    }
    said(t, &unclear, &format!("and elite clearly more often than rookie: {:.1} times as often over all rows", all[1] / all[0]));
    t.line(sure[0] > 0.5 && sure[1] > 0.5, &format!("elite with a rifle hits a still target at 50 m most of the time: {:.0} % and, flying, {:.0} %", 100.0 * sure[0], 100.0 * sure[1]));
    for i in 0..LEVELS {
        if far_moving[i][1] >= far_moving[i][0] {
            easier.push(format!("{}, all of 50 m and beyond: no harder flying", ALL_LEVELS[i].name()));
        }
    }
    said(t, &easier, "at 50 m and beyond a moving target is hit less with flying rounds, at every level (the shotgun left out)");
    t.line(helpless.len() == 0, "a rookie hits something at 10 m with every weapon");
}

fn said(t: &mut Tally, wrong: &Vec<String>, what: &str) {
    for w in wrong {
        println!("      {}", w);
    }
    t.line(wrong.len() == 0, what);
}

pub fn run(t: &mut Tally) {
    true_lay(t);
    table(t);
    let mut same = true;
    for flying in [false, true] {
        for seed in 0..8 {
            let s = scene(weapon::AK, 25.0, true, flying);
            same = same && shoot(&Skill::of(Level::Veteran), s, seed) == shoot(&Skill::of(Level::Veteran), s, seed);
        }
    }
    t.line(same, "the same seed gives the same shots");
}
