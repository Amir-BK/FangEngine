// The windsocks in the wind of the weather (worldlib::windsock): how they hang in calm air and in a storm, that they come round when the wind turns, never
// jump, keep their length, and are the same at every frame rate.

use fang::math::{atan2, Vec3};
use worldgen::hash::Seed;
use worldlib::skies::Skies;
use worldlib::windsock::Sock;

use crate::{Tally, NAMES};

// From the hoop to the tail: how many degrees above straight down, and which way over the ground, degrees.
fn lie(at: &Vec<Vec3>) -> (f32, f32) {
    let d = at[at.len() - 1] - at[0];
    let level = (d.x * d.x + d.z * d.z).sqrt();
    (atan2(level, 0.0 - d.y) * 57.29578, atan2(d.z, d.x) * 57.29578)
}

// The sock after `seconds` of a wind that stays as it is.
fn after(s: &mut Sock, from: f64, seconds: f64, wind: (f64, f64)) -> (f32, f32) {
    let n = (seconds * 60.0) as i32;
    for i in 0..(n + 1) {
        s.follow(from + (i as f64) / 60.0, Some(wind));
    }
    lie(&s.hangs().1)
}

pub fn check(tal: &mut Tally) {
    let mut up = [0.0f32; 4];
    for (i, blow) in [0.0, 0.15, 0.3, 1.0].iter().enumerate() {
        up[i] = after(&mut Sock::new(), 0.0, 10.0, (1.0, *blow)).0;
    }
    let told = format!("{:.0}, {:.0}, {:.0} and {:.0} degrees up in winds of 0, 0.15, 0.3 and 1", up[0], up[1], up[2], up[3]);
    tal.check("windsock hangs and lifts", up[0] < 12.0 && up[1] < 35.0 && up[2] > up[1] + 10.0 && up[2] < 75.0 && up[3] > 78.0, &told);

    // the wind from the other side at once: round it comes, not at once
    let mut s = Sock::new();
    after(&mut s, 0.0, 5.0, (0.0, 0.5));
    let soon = after(&mut s, 5.0, 0.2, (3.0, 0.5)).1;
    let late = after(&mut s, 5.2, 12.0, (3.0, 0.5)).1;
    tal.check("windsock comes round", soon.abs() < 60.0 && (late - 171.9).abs() < 15.0, &format!("{:.0} degrees after 0.2 s, {:.0} of 172 after 12 s", soon, late));

    // an hour of each seed's own weather
    let (mut most, mut long, mut off) = (0.0f32, 0.0f32, 0.0f32);
    for name in NAMES.iter() {
        let seed = Seed::new(name);
        let mut k = Skies::new(&seed);
        let mut s = Sock::new();
        let mut was: Vec<Vec3> = Vec::new();
        for i in 0..216000 {
            k.step(1.0 / 60.0, 0.0, 0.0);
            s.follow((i as f64) / 60.0, Some((k.wind.dir, k.blow)));
            let (_way, at) = s.hangs();
            for j in 1..at.len() {
                if was.len() > 0 {
                    most = most.max((at[j] - was[j]).length());
                }
                long = long.max(((at[j] - at[j - 1]).length() / 16.0 - 1.0).abs());
            }
            if k.blow > 0.45 {
                let a = (lie(&at).1 as f64) - k.wind.dir * 57.29577951308232;
                off = off.max((a - (a / 360.0).round() * 360.0).abs() as f32);
            }
            was = at;
        }
    }
    let told = format!("an hour of three seeds: a joint moves {:.1} units a frame at most, a segment is {:.1} % off its length, in a wind the sock {:.0} degrees off it", most, long * 100.0, off);
    tal.check("windsock never snaps", most < 12.0 && long < 0.06 && off < 40.0, &told);

    // the same moment reached at three frame rates
    let seed = Seed::new(NAMES[0]);
    let mut ends: Vec<Vec<Vec3>> = Vec::new();
    for fps in [60, 144, 37] {
        let mut k = Skies::new(&seed);
        k.set("windy");
        let mut s = Sock::new();
        for i in 0..(30 * fps + 1) {
            if i > 0 {
                k.step(1.0 / (fps as f64), 0.0, 0.0);
            }
            s.follow((i as f64) / (fps as f64), Some((k.wind.dir, k.blow)));
        }
        ends.push(s.hangs().1);
    }
    let mut apart = 0.0f32;
    for e in 1..3 {
        for j in 0..ends[0].len() {
            apart = apart.max((ends[e][j] - ends[0][j]).length());
        }
    }
    tal.check("windsock at 37, 60 and 144 frames a second", apart < 3.0, &format!("{:.2} units apart at most after 30 s", apart));
}
