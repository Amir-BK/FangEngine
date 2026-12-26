// The aircraft and the parachutes of a world that several play in (worldlib's fleetair.rs): which there are, what of them is solid, getting
// out, jumping and landing. Both kinds of world have to say the same to the last bit; where the game for one has a rule of its own
// (flight.rs), it is held against that.

use fang::math::Vec3;
use worldgen::isleroads::towns_of;
use worldlib::character::Character;
use worldlib::fingerprint::Mix;
use worldlib::fleetair::{self, Parked, HELICOPTER, PLANE};
use worldlib::flight::{self, GU};
use worldlib::obstacle::{Obstacle, KIND_BOX};
use worldlib::ride::{Aircraft, DiveRide, Flown};
use worldlib::skydive::{self, Dive};
use worldlib::walker::{self, Feet, Press, STEPS};
use worldlib::world::World;

use crate::{Check, Dice};

fn settle(many: &mut World, ring: &mut World, x: f64, y: f64) {
    let c = [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32];
    many.set_eyes(&[c]);
    many.settle(c[0], c[1], walker::NEAR);
    ring.settle(c[0], c[1], walker::NEAR);
}

fn mix(hash: &mut Mix, f: &Feet) {
    for v in [f.x, f.y, f.z, f.road, f.depth, f.yaw as u64] {
        hash.word(v);
    }
}

pub fn run(check: &mut Check, many: &mut World, ring: &mut World, land: (f64, f64)) {
    let mut dice = Dice { s: 20261232 };
    let mut hash = Mix::new();
    let mut near: Vec<Obstacle> = Vec::new();
    let _ = many.airfield_near(land.0, land.1);
    let fields = many.cache.air.fixed.clone();

    // ---- on their spots
    let (mut stand, mut astray, mut other, mut twice) = (0u32, 0u32, 0u32, 0u32);
    let (mut off, mut worst, mut pushed) = (0.0f64, 0.0f64, 0u32);
    let (mut in_reach, mut no_reach, mut beside, mut stuck, mut close) = (0u32, 0u32, 0u32, 0u32, f64::MAX);
    let mut strips: Vec<Parked> = Vec::new();
    for af in fields.iter().filter(|af| af.ok) {
        for rotor in [false, true] {
            let kind = if rotor { HELICOPTER } else { PLANE };
            let p = flight::spot(af, rotor);
            settle(many, ring, p.0, p.1);
            let c = [(p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32];
            let (one, two) = (fleetair::parked_in(many, c[0], c[1]), fleetair::parked_in(ring, c[0], c[1]));
            let mine: Vec<Parked> = one.iter().filter(|q| q.kind == kind).copied().collect();
            other += (one != two) as u32;
            if mine.len() != 1 || mine[0].x != p.0 || mine[0].y != p.1 {
                astray += 1;
                continue;
            }
            let q = mine[0];
            stand += 1;
            strips.push(q);
            // the solid circles, each in the one chunk that its middle is in
            let body = fleetair::body_of(kind, q.x, q.y, q.angle, ring.footing(q.x, q.y));
            for o in body.iter() {
                let mut found = 0;
                for dy in -1..2 {
                    for dx in -1..2 {
                        let t = fleetair::touching(many, c[0] + dx, c[1] + dy);
                        let here = [(o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32] == [c[0] + dx, c[1] + dy];
                        found += (here && t.contains(&q)) as u32;
                    }
                }
                twice += (found != 1) as u32;
            }
            // as the game for one parks it, and keeps walkers out of it
            let own = Aircraft::parked(ring, af, rotor);
            let ours = fleetair::stood(ring, kind, q.x, q.y, q.angle);
            let theirs = fleetair::stood(many, kind, q.x, q.y, q.angle);
            other += (ours != theirs) as u32;
            let (a, b) = (own.place(), ours.body().place());
            for k in 0..3 {
                off = off.max((a[k] - b[k]).abs());
            }
            for _k in 0..200 {
                let (x, y) = (q.x + (dice.below(500) as f64) - 250.0, q.y + (dice.below(500) as f64) - 250.0);
                let (mut ax, mut ay, mut bx, mut by) = (x, y, x, y);
                let m = own_push(&own, &mut ax, &mut ay);
                for _pass in 0..2 {
                    for o in body.iter() {
                        o.push_out(&mut bx, &mut by, 12.0);
                    }
                }
                pushed += m as u32;
                worst = worst.max((ax - bx).abs().max((ay - by).abs()));
            }
            // its door
            let air = fleetair::air_of(&ours);
            in_reach += fleetair::reaches(kind, q.x, q.y, q.angle, q.x + 100.0, q.y) as u32;
            no_reach += !fleetair::reaches(kind, q.x, q.y, q.angle, q.x + 420.0, q.y) as u32;
            match (air.out(ring, false, &mut near), fleetair::air_of(&theirs).out(many, false, &mut near)) {
                (Some(f), g) => {
                    beside += (fleetair::reaches(kind, q.x, q.y, q.angle, f.place()[0], f.place()[1]) && g == Some(f)) as u32;
                    for o in body.iter() {
                        close = close.min((f.place()[0] - o.x).hypot(f.place()[1] - o.y) - o.hu);
                    }
                    mix(&mut hash, &f);
                }
                _ => stuck += 1,
            }
            other += (fleetair::jump(&ours).is_some() || air.flies || !air.slow || air.crashed) as u32;
        }
    }
    check.line(stand >= 4 && astray == 0 && twice == 0, &format!("aircraft: every airfield has both on their spots ({} of {} airfields), each solid once ({} astray, {} not once)", stand / 2, fields.iter().filter(|af| af.ok).count(), astray, twice));
    check.line(other == 0, &format!("aircraft: both kinds of world say the same of them ({} not)", other));
    check.line(off < 0.1 && worst < 3.0 && pushed > 150, &format!("aircraft: they stand and keep one out as in the game for one ({:.3} and {:.3} units apart at the most, {} pushed)", off, worst, pushed));
    check.line(in_reach == stand && no_reach == stand && beside == stand && stuck == 0 && close > 12.0, &format!("aircraft: one gets in from beside it, and out to beside it ({} of {}, {:.0} units clear)", beside, stand, close));

    // ---- in the air
    let start = strips[0];
    settle(many, ring, start.x, start.y);
    let ground = ring.footing(start.x, start.y);
    let up = |agl: f64, kind: u8| -> Flown {
        let mut f = fleetair::stood(ring, kind, start.x, start.y, start.angle);
        let mut b = f.body();
        b.plane.pos.y += agl as f32;
        b.plane.wheel_load = [0.0; 3];
        b.plane.vel = Vec3::new(20.0, 1.0, -30.0);
        f.air = b.ride();
        f
    };
    let mut wrong = 0;
    for kind in [PLANE, HELICOPTER] {
        let (high, low) = (up(120.0, kind), up(1.5, kind));
        let d = fleetair::jump(&high);
        wrong += (d.is_none() || fleetair::jump(&low).is_some()) as u32;
        wrong += fleetair::air_of(&low).out(ring, false, &mut near).is_some() as u32;
        wrong += fleetair::air_of(&high).out(ring, false, &mut near).is_some() as u32;
        if let Some(d) = d {
            let v = [f64::from_bits(d.vel[0]), f64::from_bits(d.vel[1]), f64::from_bits(d.vel[2])];
            wrong += (v != [20.0, -30.0, 1.0] || d.state != skydive::FALLS) as u32;
            let p = fleetair::feet_of(&d).place();
            wrong += ((p[2] - ground) < 110.0 * GU || (p[0] - start.x).hypot(p[1] - start.y) > 5.0 * GU) as u32;
        }
        match fleetair::air_of(&high).out(ring, true, &mut near) {
            Some(f) => wrong += (f.place()[2] > ground + 100.0) as u32,
            None => wrong += 1,
        }
    }
    check.line(wrong == 0, &format!("aircraft: one jumps where it flies and gets out where it stands, neither between, and is put on the ground below when it has to be ({} wrong)", wrong));

    // the attitude in three numbers, as others are told it
    let mut bent = 0.0f32;
    for _k in 0..400 {
        let mut f = up(200.0, PLANE);
        let mut b = f.body();
        let turn = |dice: &mut Dice, most: u32| (dice.below(2 * most) as f32 - most as f32) * 0.001;
        let (h, p, r) = (turn(&mut dice, 3141), turn(&mut dice, 1400), turn(&mut dice, 3141));
        b.plane.set_attitude(h, p, r);
        f.air = b.ride();
        let air = fleetair::air_of(&f);
        let again = fleetair::picture(PLANE, air.heading(), air.pitch as f32, air.roll as f32);
        for v in [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0)] {
            bent = bent.max((again.att.rotate(v) - b.plane.att.rotate(v)).length_sq().sqrt());
        }
    }
    check.line(bent < 0.005, &format!("aircraft: heading, pitch and roll give the attitude again ({:.4})", bent));

    // ---- down again: over towns, their houses, the airfield and the sea, and three seconds on foot from there
    let towns = towns_of(&many.seed);
    let mut body = Character::new();
    let (mut told, mut far) = (0.0f32, 0u32);
    let (mut on, mut apart, mut sunk, mut swam, mut killed, mut spared, mut inside) = ([0u32; 3], 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for n in 0..36u32 {
        let q = &towns[(n as usize * 5) % towns.len()];
        let mut at = ((q.cx as f64) * worldgen::roads::OMT_F, (q.cy as f64) * worldgen::roads::OMT_F);
        if n % 6 == 4 {
            at = (start.x, start.y);
        } else if n % 6 == 5 {
            let up = worldgen::island::inland(&many.seed, land.0, land.1);
            at = (land.0 - up.0 * 40000.0, land.1 - up.1 * 40000.0);
        }
        settle(many, ring, at.0, at.1);
        if n % 6 < 3 {
            // (over a house)
            if let Some(i) = many.get((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32) {
                let houses: Vec<Obstacle> = many.slots[i].obs.iter().filter(|o| o.kind == KIND_BOX && !o.rooftop && !o.prop && o.hu > 100.0 && o.hv > 100.0).copied().collect();
                if houses.len() > 0 {
                    let o = houses[dice.below(houses.len() as u32) as usize];
                    at = (o.x, o.y);
                }
            }
        }
        let from = ring.footing(at.0, at.1).max(ring.water(at.0, at.1)) + 300.0 * GU;
        let mut a = DiveRide::of(&Dive::new(at.0, at.1, from, [0.0, 0.0, 0.0], 0.5));
        let mut b = a;
        // (every third one is out too low for the device to help)
        let bare = n % 3 == 2;
        if bare {
            let mut d = a.dive();
            d.z -= 240.0 * GU;
            d.vz = -45.0;
            a = DiveRide::of(&d);
            b = a;
        }
        let still = fleetair::still_diving(&a);
        let mut end = None;
        let mut t = 0;
        while end.is_none() && t < 120 * STEPS {
            let p = fleetair::feet_of(&a).place();
            settle(many, ring, p[0], p[1]);
            let (d, r) = (a.dive(), fleetair::dive_told(&fleetair::dive_rolls(&a)));
            for (v, w) in [(d.tip, r[0]), (d.turn, r[1]), (d.open, r[2]), (d.brakes, r[3])] {
                told = told.max((v - w).abs());
            }
            let soon = fleetair::dive_soon(&a);
            end = fleetair::dive(many, &mut a, &still);
            let two = fleetair::dive(ring, &mut b, &still);
            apart += (a != b || end != two || DiveRide::get(&a.bytes()) != Some(a)) as u32;
            far += !soon.contains(&a.chunk()) as u32;
            b = a;
            t += 1;
        }
        let l = match end {
            Some(l) => l,
            None => {
                sunk += 1;
                continue;
            }
        };
        on[(l.on as usize).min(2)] += 1;
        // (with the canopy half open the sea is soft enough, the ground is not)
        let dead = fleetair::kills(&l);
        killed += dead as u32;
        spared += (dead != (bare && l.on != skydive::WATER)) as u32;
        let (mut f, mut g) = (fleetair::lands(many, &l, &mut near), fleetair::lands(ring, &l, &mut near));
        apart += (f != g) as u32;
        g = f;
        let first = f.place();
        inside += (l.on != skydive::ROOF && many.inside_building(first[0], first[1], first[2] + 30.0, &mut near)) as u32;
        let go = Press { ahead: 255, aside: 128, held: 0, yaw: dice.below(65536) as u16, pitch: 16384 };
        let mut low = first[2];
        for _s in 0..3 * STEPS {
            let p = f.place();
            settle(many, ring, p[0], p[1]);
            let (ok, ok2) = (walker::walk(many, &mut body, &mut f, &go, &mut near), walker::walk(ring, &mut body, &mut g, &go, &mut near));
            apart += (f != g || !ok || !ok2) as u32;
            g = f;
            low = low.min(f.place()[2]);
        }
        swam += (l.on == skydive::WATER && f.state & walker::SWIMS != 0) as u32;
        // (off a roof one may fall, but nobody goes through the ground)
        let p = f.place();
        sunk += (p[2] < ring.footing(p[0], p[1]).max(ring.water(p[0], p[1]) - 60.0) - 40.0 || !f.sound()) as u32;
        mix(&mut hash, &f);
        println!("      down {}: on {} at {:.1} m/s, {:016x}", n, ["the ground", "a roof", "the water"][(l.on as usize).min(2)], l.speed, hash.get());
    }
    check.line(apart == 0, &format!("parachutes: both kinds of world agree, in the air, on landing and on foot ({} apart)", apart));
    check.line(on[0] >= 3 && on[1] >= 5 && on[2] >= 5 && sunk == 0 && inside == 0, &format!("parachutes: down on the ground ({}), on roofs ({}) and in the water ({}), and on foot from there ({} sunk, {} inside a wall)", on[0], on[1], on[2], sunk, inside));
    check.line(told < 0.0021 && far == 0, &format!("parachutes: others are told how one hangs there ({:.4} off at the most), and the chunks ahead are asked for ({} not)", told, far));
    check.line(swam == on[2], &format!("parachutes: whoever comes down at sea swims ({} of {})", swam, on[2]));
    check.line(killed >= 5 && spared == 0, &format!("parachutes: whoever is out too low for it is killed on land, and nobody else ({}, {} wrong)", killed, spared));
}

// The game for one's walker, pushed out of an aircraft that stands there.
fn own_push(a: &Aircraft, x: &mut f64, y: &mut f64) -> bool {
    flight::push_out(a.rotor, &a.plane, a.origin, x, y, 12.0)
}
