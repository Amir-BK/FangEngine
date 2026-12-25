// The checks of bullets in flight (survival/src/ballistics.rs): the rules alone, no game and no world.

use survival::ballistics::{self, Hold, Round, METRE};
use survival::weapon::{self, Target};

use crate::harness::Check;

const GUNS: [u8; 12] = [weapon::PISTOL, weapon::SMG, weapon::SHOTGUN, weapon::RIFLE, weapon::MOSIN, weapon::GARAND, weapon::WINCHESTER, weapon::AK, weapon::CARBINE, weapon::REVOLVER, weapon::SAWN_OFF, weapon::CROSSBOW];
const STEP: f64 = 1.0 / 60.0;
const STILL: [f64; 2] = [0.0, 0.0];

// A round fired along x from the origin, as true as its load goes, the sights set to `zero` metres.
fn shot(w: u8, zero: f64) -> Round {
    ballistics::fire(w, [0.0, 0.0, 0.0], 0.0, 0.0, zero, (0.0, 0.0), 0.0)
}

// The round where it has come `metres`, read off the step that gets there; None if it is spent before.
struct There {
    time: f64,
    side: f64,   // y
    height: f64, // z
    damage: f64, // of a body hit, as a share of the muzzle's
}

fn there(mut r: Round, metres: f64, wind: [f64; 2]) -> Option<There> {
    let x = metres * METRE;
    for _ in 0..200 {
        let (a, b) = ballistics::step(&mut r, STEP, wind);
        if b[0] >= x {
            let f = (x - a[0]) / (b[0] - a[0]);
            if ballistics::spent(&r) {
                return None;
            }
            return Some(There { time: r.age - STEP * (1.0 - f), side: a[1] + (b[1] - a[1]) * f, height: a[2] + (b[2] - a[2]) * f, damage: ballistics::damage(&r) / ballistics::load(r.weapon).damage });
        }
    }
    None
}

// The distance the gun is found with.
fn usual(w: u8) -> f64 {
    ballistics::zeros(w)[ballistics::usual(w)]
}

fn zeroing(c: &mut Check) {
    for k in 0..GUNS.len() {
        let w = GUNS[k];
        let zeros = ballistics::zeros(w);
        let mut worst: f64 = 0.0;
        let mut up = true;
        let mut reached = true;
        for i in 0..zeros.len() {
            match there(shot(w, zeros[i]), zeros[i], STILL) {
                Some(p) => worst = worst.max(p.height.abs()),
                None => reached = false,
            }
            up = up && ballistics::lift(w, zeros[i]) > 0.0;
        }
        c.line(reached && up && worst < 0.5, &format!("{}: the barrel points up and the round crosses the line of sight at each of its {} zeros (within 0.5)", weapon::def(w).name, zeros.len()));
    }
}

fn table(c: &mut Check) {
    println!("      gun, then at 25, 50 and 100 m: seconds, units under the line of sight (the usual zero), share of damage left");
    let at: [f64; 3] = [25.0, 50.0, 100.0];
    let mut falls = true;
    for k in 0..GUNS.len() {
        let w = GUNS[k];
        let mut row = format!("      {}, zero {:.0} m:", weapon::def(w).name, usual(w));
        for i in 0..at.len() {
            match there(shot(w, usual(w)), at[i], STILL) {
                Some(p) => {
                    // next to nothing is printed as 0.0, so that none shows as -0.0
                    let under = if p.height.abs() < 0.05 { 0.0 } else { 0.0 - p.height };
                    row.push_str(&format!("  {:.0} m {:.3} s {:.1} {:.2};", at[i], p.time, under, p.damage));
                    // past its zero it is under the line of sight
                    if at[i] > usual(w) {
                        falls = falls && under > 0.0;
                    }
                }
                None => row.push_str(&format!("  {:.0} m spent;", at[i])),
            }
        }
        println!("{}", row);
    }
    c.line(falls, "past the zero every round is under the line of sight");
}

fn rifles(c: &mut Check) {
    let rifles: [u8; 3] = [weapon::RIFLE, weapon::MOSIN, weapon::GARAND];
    for k in 0..rifles.len() {
        let w = rifles[k];
        let name = weapon::def(w).name;
        match there(shot(w, 50.0), 100.0, STILL) {
            Some(p) => {
                let under = 0.0 - p.height;
                c.line(under > weapon::HEAD_BAND && under < weapon::FIGURE_HEIGHT, &format!("{}: {:.1} under at 100 m from the 50 m zero, more than a head and less than a body", name, under));
                c.line(p.side.abs() < 0.001, &format!("{}: no wind, no drift", name));
            }
            None => c.line(false, &format!("{}: reaches 100 m", name)),
        }
        match there(shot(w, 50.0), 100.0, [0.0, 600.0]) {
            Some(p) => c.line(p.side > 10.0 && p.side < 60.0, &format!("{}: a wind of 600 across takes it {:.1} downwind at 100 m", name, p.side)),
            None => c.line(false, &format!("{}: reaches 100 m in a wind", name)),
        }
    }
    let others: [u8; 2] = [weapon::PISTOL, weapon::WINCHESTER];
    for k in 0..others.len() {
        match there(shot(others[k], 50.0), 100.0, [0.0, -600.0]) {
            Some(p) => c.line(p.side < -10.0, &format!("{}: the wind the other way takes it {:.1} at 100 m", weapon::def(others[k]).name, 0.0 - p.side)),
            None => c.line(false, "reaches 100 m in a wind"),
        }
    }
}

// Damage along the way, and one step of the game against 16 small ones, over the first second.
fn flights(c: &mut Check) {
    for k in 0..GUNS.len() {
        let w = GUNS[k];
        let name = weapon::def(w).name;
        let load = ballistics::load(w);
        let mut one = shot(w, usual(w));
        let mut many = one;
        let mut last = ballistics::damage(&one);
        let at_muzzle = (last - load.damage).abs() < 1.0e-5;
        let mut falls = true;
        let mut least = last;
        let mut high: f64 = 0.0;
        let mut long: f64 = 0.0;
        for _ in 0..60 {
            ballistics::step(&mut one, STEP, STILL);
            for _ in 0..16 {
                ballistics::step(&mut many, STEP / 16.0, STILL);
            }
            let d = ballistics::damage(&one);
            falls = falls && d <= last + 1.0e-5;
            last = d;
            least = least.min(d);
            high = high.max((one.at[2] - many.at[2]).abs());
            long = long.max((one.at[0] - many.at[0]).abs() / many.at[0]);
        }
        c.line(at_muzzle && falls && least >= 0.35 * load.damage - 1.0e-5, &format!("{}: damage only falls with the way, from the muzzle's to no less than {:.2} of it", name, least / load.damage));
        c.line(high < 1.0 && long < 0.01, &format!("{}: a step of 1/60 s agrees with 16 small ones over a second", name));
    }
}

fn fired(c: &mut Check) {
    let mut r = shot(weapon::RIFLE, 75.0);
    let young = !ballistics::spent(&r) && r.muzzle == ballistics::load(weapon::RIFLE).speed;
    for _ in 0..181 {
        ballistics::step(&mut r, STEP, STILL);
    }
    c.line(young && ballistics::spent(&r), "a round is spent after 3 s");
    let mut pellet = shot(weapon::SHOTGUN, 15.0);
    let mut steps = 0;
    while !ballistics::spent(&pellet) && steps < 200 {
        ballistics::step(&mut pellet, STEP, STILL);
        steps += 1;
    }
    c.line(pellet.age < 3.0 && pellet.at[0] > 40.0 * METRE && pellet.at[0] < 60.0 * METRE, &format!("a pellet is too slow to count after {:.0} m", pellet.at[0] / METRE));

    // the edge of the cone: the pistol's own 0.003 and 0.02 asked for, to each side and up
    let true_one = shot(weapon::PISTOL, 25.0);
    let left = ballistics::fire(weapon::PISTOL, [0.0, 0.0, 0.0], 0.0, 0.0, 25.0, (1.0, 0.0), 0.02);
    let up = ballistics::fire(weapon::PISTOL, [0.0, 0.0, 0.0], 0.0, 0.0, 25.0, (1.0, 0.25), 0.02);
    let aside = left.v[1] / left.v[0];
    let over = up.v[2] / up.v[0] - true_one.v[2] / true_one.v[0];
    c.line((aside - 0.023).abs() < 0.0001 && (over - 0.023).abs() < 0.0001, "the rolls place a round inside the cone and the load's scatter");

    let shot_load = ballistics::load(weapon::SHOTGUN);
    c.line(shot_load.pellets == 9 && shot_load.damage == 0.62 && shot_load.pattern == 0.05 && shot_load.scatter == 0.0, "the shotgun: 9 pellets of 0.62 in a round pattern of 0.05");
}

// A zombie of the common size at (100, 0), on ground 0: radius 14 with 3 of slack, 60 tall, the head over 51.2.
fn zombie(x: f64) -> Target {
    Target { x: x, y: 0.0, z: 0.0, radius: 14.0, scale: 1.0 }
}

fn meet(c: &mut Check, what: &str, a: [f64; 3], b: [f64; 3], zone: u8, share: f64) {
    let one = [zombie(100.0)];
    let ok = match ballistics::met(&one, a, b) {
        Some((i, z, s)) => i == 0 && z == zone && (s - share).abs() < 0.001,
        None => false,
    };
    c.line(ok, what);
}

fn miss(c: &mut Check, what: &str, a: [f64; 3], b: [f64; 3]) {
    let one = [zombie(100.0)];
    c.line(ballistics::met(&one, a, b).is_none(), what);
}

fn meetings(c: &mut Check) {
    let (head, body) = (weapon::ZONE_HEAD, weapon::ZONE_BODY);
    meet(c, "met in the head", [0.0, 0.0, 55.0], [200.0, 0.0, 55.0], head, 0.415);
    meet(c, "met in the body", [0.0, 0.0, 30.0], [200.0, 0.0, 30.0], body, 0.415);
    miss(c, "a way over its head misses", [0.0, 0.0, 61.0], [200.0, 0.0, 61.0]);
    miss(c, "a way under its feet misses", [0.0, 0.0, -1.0], [200.0, 0.0, -1.0]);
    miss(c, "a way past its side misses", [0.0, 18.0, 30.0], [200.0, 18.0, 30.0]);
    miss(c, "a way that stops short misses", [0.0, 0.0, 30.0], [80.0, 0.0, 30.0]);
    // from a roof: in over the crown, through it half way down
    meet(c, "a steep shot from a roof goes into the head", [80.0, 0.0, 120.0], [120.0, 0.0, 0.0], head, 0.5);
    meet(c, "a way rising from under the feet goes into the body", [80.0, 0.0, -60.0], [120.0, 0.0, 60.0], body, 0.5);
    meet(c, "a way straight down goes into the head", [100.0, 0.0, 120.0], [100.0, 0.0, 0.0], head, 0.5);
    miss(c, "a way straight down beside it misses", [130.0, 0.0, 120.0], [130.0, 0.0, 0.0]);
    miss(c, "a steep way that comes down behind it misses", [60.0, 0.0, 300.0], [140.0, 0.0, 0.0]);
    meet(c, "a way that starts inside one meets it at once", [95.0, 0.0, 30.0], [200.0, 0.0, 30.0], body, 0.0);
    miss(c, "a way that starts over one and leaves level misses", [95.0, 0.0, 70.0], [200.0, 0.0, 70.0]);
    let two = [zombie(150.0), zombie(100.0)];
    let nearer = match ballistics::met(&two, [0.0, 0.0, 30.0], [200.0, 0.0, 30.0]) {
        Some((i, _, _)) => i == 1,
        None => false,
    };
    c.line(nearer, "of two on the way the nearer one is met");
}

// The most the muzzle is off over two minutes, and the most it moves in one step.
fn wander(h: Hold) -> (f64, f64) {
    let mut most: f64 = 0.0;
    let mut jump: f64 = 0.0;
    let mut last = ballistics::sway(0.0, h);
    for n in 1..7200 {
        let s = ballistics::sway((n as f64) * STEP, h);
        most = most.max((s.0 * s.0 + s.1 * s.1).sqrt());
        jump = jump.max((s.0 - last.0).abs().max((s.1 - last.1).abs()));
        last = s;
    }
    (most, jump)
}

fn swaying(c: &mut Check) {
    let stand = Hold { crouch: 0.0, moving: false, stamina: 100.0, breath: 0.0, heavy: true, prone: 0.0, factor: 1.0 };
    let (most, jump) = wander(stand);
    c.line(most > 0.0015 && most <= 0.0035 && jump < 0.0002, &format!("standing, the aim wanders smoothly by {:.4} rad at most", most));
    let mut h = stand;
    h.crouch = 1.0;
    let crouched = wander(h).0;
    h = stand;
    h.heavy = false;
    let light = wander(h).0;
    h = stand;
    h.moving = true;
    let moving = wander(h).0;
    h = stand;
    h.stamina = 0.0;
    let tired = wander(h).0;
    h = stand;
    h.breath = 1.0;
    let held = wander(h).0;
    c.line((crouched / most - 0.5).abs() < 0.001 && (light / most - 1.4).abs() < 0.001 && (moving / most - 3.0).abs() < 0.001, "crouched half, a light gun 1.4, walking 3 times");
    c.line((tired / most - 2.2).abs() < 0.001 && (held / most - 0.12).abs() < 0.001, "out of stamina 2.2 times, breath held steadier: 0.12");
}

pub fn run(c: &mut Check) {
    zeroing(c);
    table(c);
    rifles(c);
    flights(c);
    fired(c);
    meetings(c);
    swaying(c);
}
