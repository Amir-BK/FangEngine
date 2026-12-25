// Up a ladder and down again through the server (worldlib's ladders.rs), with another player looking on. The nearest ladder is 1.5 km from where
// one arrives. So the two come (`come`), the server is ended and has them in its save, `carry` puts them before a ladder of the nearest town in that,
// and in a server that is started with it one of them climbs (`climb`).

use std::f32::consts::PI;

use worldgen::terrain::Ctx;
use worldlib::character::BODY_RADIUS;
use worldlib::farforest::towns_near;
use worldlib::housewalk::to_world;
use worldlib::ladders::{mount, Hold};
use worldlib::town::openable_lots;
use worldlib::walker::{self, Press};
use worldlib::world::World;

use crate::{window, Check, Client, Stage3, Task};

pub fn end(check: &Check) {
    if check.failures > 0 {
        std::process::exit(1);
    }
    if check.unjudged > 0 {
        std::process::exit(3);
    }
}

// KEPT: a player a line, the key and the bits of its place.
// `full`: on a server with window.rs's save; the first four have what it gives them.
pub fn come(world: World, stamp: u32, url: &str, word: &str, kept: &str, count: usize, full: bool) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 5.0, 0.0);
    for k in 0..count {
        s.clients.push(Client::new(url, &format!("L{}", k), word, window::key(k).filter(|_| full).unwrap_or(Vec::new()), stamp));
    }
    let came = s.until(20.0, |s| s.clients.iter().all(|c| c.here() && c.led.placed));
    s.run(1.0, false);
    let mut text = String::new();
    for c in s.clients.iter() {
        let key: String = c.session.player.key.iter().map(|b| format!("{:02x}", b)).collect();
        text.push_str(&format!("{} {} {} {}\n", key, c.led.feet.x, c.led.feet.y, c.led.feet.z));
    }
    std::fs::write(kept, text).unwrap();
    check.line(came, &format!("{} come, to be put elsewhere", count));
    end(&check);
}

pub fn players(kept: &str) -> Vec<(Vec<u8>, [u64; 3])> {
    let text = std::fs::read_to_string(kept).unwrap();
    let mut out = Vec::new();
    for l in text.lines() {
        let w: Vec<&str> = l.split(' ').collect();
        let key = (0..w[0].len() / 2).map(|i| u8::from_str_radix(&w[0][2 * i..2 * i + 2], 16).unwrap()).collect();
        out.push((key, [w[1].parse().unwrap(), w[2].parse().unwrap(), w[3].parse().unwrap()]));
    }
    out
}

fn bytes_of(at: [u64; 3]) -> Vec<u8> {
    at.iter().flat_map(|v| v.to_le_bytes()).collect()
}

// The ladder that is nearest to a place, of the open houses.
fn hold_by(world: &World, x: f64, y: f64) -> Option<Hold> {
    let mut best: Option<(f64, Hold)> = None;
    for h in world.slots.iter().filter(|c| c.live).flat_map(|c| c.open.iter()) {
        for n in 0..h.ladders.len() {
            let l = h.hold(n);
            let d = (l.x - x).hypot(l.y - y);
            if best.map_or(true, |b| d < b.0) {
                best = Some((d, l));
            }
        }
    }
    best.map(|b| b.1)
}

// Changes where the players of KEPT stand in the save: areas/src/save.rt has its layout, a head of 22 bytes with the body's checksum last.
pub fn put_in(save: &str, kept: &str, spots: &[(f64, f64, f64)]) -> usize {
    let mut bytes = std::fs::read(save).unwrap();
    let mut moved = 0;
    let mut text = String::new();
    for (k, (key, at)) in players(kept).iter().enumerate().take(spots.len()) {
        let to = [spots[k].0.to_bits(), spots[k].1.to_bits(), spots[k].2.to_bits()];
        // (by x and y: the height still eases a little after one has arrived)
        let was = bytes_of(*at);
        if let Some(i) = (22..bytes.len() - 24).find(|&i| bytes[i..i + 16] == was[..16]) {
            bytes[i..i + 24].copy_from_slice(&bytes_of(to));
            moved += 1;
        }
        text.push_str(&format!("{} {} {} {}\n", key.iter().map(|b| format!("{:02x}", b)).collect::<String>(), to[0], to[1], to[2]));
    }
    let mut sum = 0xcbf29ce484222325u64;
    for b in bytes[22..].iter() {
        sum = sum.wrapping_mul(0x100000001b3).wrapping_add(*b as u64 + 1);
    }
    bytes[14..22].copy_from_slice(&sum.to_le_bytes());
    std::fs::write(save, bytes).unwrap();
    std::fs::write(kept, text).unwrap();
    moved
}

// The two before a ladder.
pub fn carry(world: World, save: &str, kept: &str) {
    let mut check = Check::new();
    let home = walker::landing(&world);
    let seed = world.seed;
    let mut s = Stage3::new(world, 0.0, 0.0);
    let mut towns = Vec::new();
    let r = 80000.0;
    towns_near(&seed, home.0 - r, home.1 - r, home.0 + r, home.1 + r, &mut towns);
    let mut mid: Vec<(f64, f64)> = towns.iter().map(|t| ((t.cx as f64) * 960.0, (t.cy as f64) * 960.0)).collect();
    let far = |p: &(f64, f64)| (p.0 - home.0).hypot(p.1 - home.1);
    mid.sort_by(|a, b| far(a).partial_cmp(&far(b)).unwrap());
    let mut spots: Option<Vec<(f64, f64, f64)>> = None;
    'towns: for t in mid.iter().take(6) {
        let (cx, cy) = ((t.0 / 1000.0).floor() as i32, (t.1 / 1000.0).floor() as i32);
        let mut lots = Vec::new();
        for y in cy - 7..cy + 8 {
            for x in cx - 7..cx + 8 {
                openable_lots(&Ctx::new(&seed, &mut s.world.cache, x, y), x, y, &mut lots);
            }
        }
        for lot in lots.iter() {
            let m = match mount(lot) {
                Some(m) => m,
                None => continue,
            };
            let p = to_world(lot, m.a, m.f);
            s.settle_round(p.0, p.1, 2);
            let l = match hold_by(&s.world, p.0, p.1) {
                Some(l) if (l.x - p.0).hypot(l.y - p.1) < 1.0 => l,
                _ => continue,
            };
            let mut near = Vec::new();
            let mut free = Vec::new();
            for d in [(0.0, 45.0), (60.0, 90.0), (-60.0, 90.0), (0.0, 120.0), (90.0, 45.0), (-90.0, 45.0)] {
                let (x, y) = l.at(d.0, d.1);
                let (mut px, mut py) = (x, y);
                let z = s.world.footing(x, y);
                if !s.world.collide_circle(&mut px, &mut py, BODY_RADIUS + 4.0, z, &mut near) && s.world.water_over(x, y) <= 0.0 && s.world.house_surface(x, y, z).is_none() {
                    free.push((x, y, z));
                } else if free.is_empty() {
                    break;
                }
            }
            if free.len() >= 2 {
                spots = Some(free);
                break 'towns;
            }
        }
    }
    let moved = match &spots {
        Some(spots) => put_in(save, kept, &spots[..2]),
        None => 0,
    };
    check.line(moved == 2, &format!("{} of them are put before a ladder in the save", moved));
    end(&check);
}

// How the second player sees the first: how high that has been, and how often it was on a ladder.
struct Look {
    high: f64,
    seen: u32,
}

fn look(s: &mut Stage3, l: &mut Look) {
    s.frame(false);
    let who = s.clients[0].session.who;
    let company = &mut s.clients[1].session.company;
    for i in 0..company.list.len() {
        if company.list[i].who == who {
            if let Some(f) = company.shown(i, 0.0) {
                l.high = l.high.max(f.at[2]);
                l.seen += (f.state & walker::CLIMBS != 0) as u32;
            }
        }
    }
}

// The first holds the key down, looking along `yaw`, until it is off the ladder at the height `z`; then two seconds more for the others to see it.
fn go(s: &mut Stage3, yaw: f32, z: f64, room: f64) -> (bool, Look) {
    let mut l = Look { high: -1.0e9, seen: 0 };
    s.clients[0].task = Task::Keep;
    s.clients[0].press = Press { ahead: 255, aside: 128, held: 0, yaw: walker::turn_of(yaw), pitch: 16384 };
    let until = s.now() + 25.0;
    let (mut on, mut there) = (false, false);
    while !there && s.now() < until {
        look(s, &mut l);
        let climbs = s.clients[0].led.feet.state & walker::CLIMBS != 0;
        on = on || climbs;
        there = on && !climbs && (s.clients[0].place()[2] - z).abs() < room;
    }
    s.clients[0].task = Task::Stand;
    let until = s.now() + 2.0;
    while s.now() < until {
        look(s, &mut l);
    }
    (there, l)
}

pub fn climb(world: World, stamp: u32, url: &str, word: &str, kept: &str, delay: f64, jitter: f64) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, delay, jitter);
    let folk = players(kept);
    for (k, (key, _)) in folk.iter().enumerate() {
        s.clients.push(Client::new(url, &format!("L{}", k), word, key.clone(), stamp));
    }
    s.until(20.0, |s| s.clients.iter().all(|c| c.here() && c.led.placed));
    s.run(1.0, false);
    let p = s.clients[0].place();
    let l = match hold_by(&s.world, p[0], p[1]) {
        Some(l) if (l.x - p[0]).hypot(l.y - p[1]) < 60.0 => l,
        _ => {
            check.line(false, &format!("they are at the foot of a ladder ({:.0} {:.0} {:.0})", p[0], p[1], p[2]));
            return end(&check);
        }
    };
    for c in s.clients.iter_mut() {
        c.led.corrected = 0;
        c.fixes.clear();
    }
    let (up, saw) = go(&mut s, l.facing(), l.deck, 1.0);
    check.line(up, &format!("a player climbs a ladder through the server, onto a roof {:.1} m up", (l.deck - l.foot) * 0.03));
    check.line(saw.seen > 60 && (saw.high - l.deck).abs() < 30.0, &format!("another one sees it on the ladder ({} looks), and up there", saw.seen));
    let (down, saw) = go(&mut s, l.facing() + PI, l.foot, 25.0);
    check.line(down && saw.seen > 60, &format!("and down again, head first at it ({} looks)", saw.seen));
    let answered: u32 = s.clients.iter().map(|c| c.session.reports).sum();
    let wrong: u32 = s.clients.iter().map(|c| c.led.corrected).sum();
    check.timed(answered > 200 && wrong == 0, &format!("of {} answers {} found a figure elsewhere than the client had it", answered, wrong));
    for f in s.clients.iter().flat_map(|c| c.fixes.iter()).take(4) {
        println!("     {}", f);
    }
    end(&check);
}
