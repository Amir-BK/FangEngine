// A siege of a house that the player has built (worldlib's survive_ownsiege.rs): it begins there as in a town's house, they gather round it and
// leave it alone meanwhile, try one piece after another, assault a few places that lie apart, fall back in the lull, and it ends; a wall that
// is broken does not end it; whoever is upstairs is besieged as well; twice the same; and what a step of it costs.

use std::time::Instant;

use survival::building::SIDE;
use survival::framing::{self, BARRED, HIGH, HUNG, OPEN, ROOF, STOREY};
use survival::mode::HARDCORE;
use survival::needs::Needs;
use survival::siege::{self, ASSAULT, GATHERING, LULL, TESTING};
use worldlib::blocks::Built;
use worldlib::game::Game;
use worldlib::survive::EventKind;
use worldlib::survive_course;

use crate::cabin::{door, field, hut, set_door};
use crate::foes::{drawn_bones, flat};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};
use crate::storeys::{self, house, stand_at};

// A house of two storeys on the level, shut, with the player in it on the first floor or up on the next.
fn home(up: bool) -> Option<(Game, f64, f64, f64)> {
    let mut g = new_game();
    let s = survival_mut(&mut g);
    s.foes.nobody = true;
    s.drops.wait = 1.0e9;
    s.stalk.wait = 1.0e9;
    for _f in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let (x, y) = field(&g)?;
    let (z, _, good) = house(&mut g, x, y, 2);
    // (in a corner: out of the way of those who are to leave)
    stand_at(&mut g, x + 84.0, y + 44.0, if up { z + STOREY } else { z }, -1.0, 0.0);
    good.then_some((g, x, y, z))
}

fn besieged(n: u32, up: bool) -> Option<(Game, f64, f64, f64)> {
    let mut at = home(up)?;
    survival_mut(&mut at.0).command("siege", &n.to_string());
    go(&mut at.0, 5);
    survival(&at.0).course.is_some().then_some(at)
}

// So many frames, the player kept alive.
fn go(g: &mut Game, frames: u32) {
    for _f in 0..frames {
        frame(g, &input(0, 0));
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.dead = false;
    }
}

fn phase(g: &Game) -> Option<u8> {
    survival(g).course.as_ref().map(|c| c.rules.phase)
}

fn to_phase(g: &mut Game, want: Option<u8>, most: u32) -> Option<f64> {
    for f in 0..most * 60 {
        if phase(g) == want {
            return Some(f as f64 / 60.0);
        }
        go(g, 1);
    }
    None
}

fn slay(g: &mut Game, n: usize) {
    let ids: Vec<u32> = survival(g).course.as_ref().map_or(Vec::new(), |c| c.members.iter().take(n).map(|m| m.id).collect());
    for z in survival_mut(g).foes.list.iter_mut().filter(|z| ids.contains(&z.id)) {
        z.hp = 0.0;
        z.down = 0.0;
    }
}

fn up(g: &Game) -> usize {
    survival(g).course.as_ref().map_or(0, |c| c.members.len())
}

// How many of them are in the house, and how many within 60 of its walls.
fn about(g: &Game, x: f64, y: f64) -> (usize, usize) {
    let (mut inside, mut close) = (0, 0);
    if let Some(c) = &survival(g).course {
        for z in survival(g).foes.list.iter().filter(|z| z.alive() && c.member(z.id).is_some()) {
            inside += c.inside(&g.world, z.x, z.y, z.z) as usize;
            close += ((z.x - x).abs() < 160.0 && (z.y - y).abs() < 120.0) as usize;
        }
    }
    (inside, close)
}

// What all of it still bears.
fn whole(g: &Game) -> f64 {
    g.world.blocks.list.iter().map(|b| b.left * survival::building::def(b.kind).hp).sum()
}

fn worn(was: &Vec<Built>, g: &Game) -> Vec<[f64; 3]> {
    was.iter().filter(|b| !g.world.blocks.list.iter().any(|o| o.x == b.x && o.y == b.y && o.z == b.z && o.kind == b.kind && o.left >= b.left)).map(|b| [b.x, b.y, b.z]).collect()
}

fn course(c: &mut Check) {
    let (mut g, x, y, _z) = match besieged(14, false) {
        Some(v) => v,
        None => return c.line(false, "siege of a built house: 14 are called"),
    };
    let before = whole(&g);
    let gathered = (0..90 * 60).find(|_f| {
        go(&mut g, 1);
        phase(&g) != Some(GATHERING)
    }).map(|f| f as f64 / 60.0);
    let posts: Vec<(f64, f64, u32)> = survival(&g).course.as_ref().map_or(Vec::new(), |s| s.members.iter().map(|m| (m.post.0, m.post.1, m.id)).collect());
    let there = posts.iter().filter(|p| survival(&g).foes.list.iter().any(|z| z.id == p.2 && flat(z.x, z.y, p.0, p.1) < 60.0)).count();
    // (they are that far off on a line from its middle, which may leave it aslant)
    let off: Vec<f64> = posts.iter().map(|p| flat((p.0 - x).abs().max(100.0), (p.1 - y).abs().max(60.0), 100.0, 60.0)).collect();
    let (near, far) = off.iter().fold((1.0e9f64, 0.0f64), |a, &d| (a.0.min(d), a.1.max(d)));
    c.line(gathered.map_or(false, |t| t > 3.0 && t < 60.0) && there >= 12 && near >= siege::GATHER_FROM * 0.85 && far <= siege::GATHER_TO + 1.0 && whole(&g) == before,
        &format!("siege of a built house: {} of 14 stand round it after {:.0} s, {:.0} to {:.0} units off, and have not touched it", there, gathered.unwrap_or(-1.0), near, far));
    // one after another tries a piece, each another one
    let was = g.world.blocks.list.clone();
    let (mut most, mut who, mut f) = (0, Vec::new(), 0);
    while phase(&g) == Some(TESTING) && f < 40 * 60 {
        go(&mut g, 1);
        f += 1;
        let out: Vec<u32> = survival(&g).course.as_ref().map_or(Vec::new(), |s| s.members.iter().filter(|m| m.order == survive_course::TRY).map(|m| m.id).collect());
        most = most.max(out.len());
        for id in out {
            if !who.contains(&id) {
                who.push(id);
            }
        }
    }
    let hit = worn(&was, &g);
    let apart = (0..hit.len()).all(|i| (0..i).all(|k| flat(hit[i][0], hit[i][1], hit[k][0], hit[k][1]) >= 50.0));
    let doors = hit.iter().filter(|p| was.iter().any(|b| b.x == p[0] && b.y == p[1] && b.z == p[2] && framing::kind_of(b.kind) == framing::DOORWAY)).count();
    c.line(phase(&g) == Some(ASSAULT) && who.len() >= 4 && most <= 3 && hit.len() >= 3 && apart && doors == 1, &format!("then {} of them try it one after another, at {} places that lie apart, the door is one", who.len(), hit.len()));
    // the assault, until somebody is in
    let goes = survival(&g).course.as_ref().map_or(0, |s| s.goes.len());
    go(&mut g, 300);
    let close = about(&g, x, y).1;
    let mut spread: Vec<[f64; 3]> = Vec::new();
    if let Some(s) = &survival(&g).course {
        for t in s.members.iter().filter_map(|m| m.target) {
            if !spread.contains(&t.at) {
                spread.push(t.at);
            }
        }
    }
    let n = up(&g);
    let mut inside = None;
    for f in 0..90 * 60 {
        if about(&g, x, y).0 > 0 {
            inside = Some(5.0 + f as f64 / 60.0);
            break;
        }
        go(&mut g, 1);
    }
    go(&mut g, 600);
    let on = phase(&g) == Some(ASSAULT) && survival(&g).course.as_ref().map_or(false, |s| s.home && !s.rules.followed);
    let through = about(&g, x, y).0;
    println!("      the assault goes for {} places, {} of them have somebody bound for them after 5 s, {} of {} are at the walls; the first is in {:?} s, 10 s later {} are", goes, spread.len(), close, n, inside, through);
    c.line(goes >= 2 && goes <= 4 && spread.len() >= 2 && close >= 8 && inside.map_or(false, |t| t > 6.0), &format!("the assault goes for {} places at once, and is in after {:.0} s", goes, inside.unwrap_or(-1.0)));
    c.line(on && through >= 4, &format!("a wall that is broken is not the end of it: he is still at home, and {} have come in by it", through));
    // 4 of 10 fall: the lull
    slay(&mut g, (n * 4 + 9) / 10);
    go(&mut g, 2);
    let lull = phase(&g) == Some(LULL);
    let was_in = about(&g, x, y).0;
    go(&mut g, 12 * 60);
    let (still_in, _) = about(&g, x, y);
    let now = whole(&g);
    go(&mut g, 25 * 60);
    let (_, still_by) = about(&g, x, y);
    c.line(lull && still_in == 0 && still_by == 0 && whole(&g) == now, &format!("in the lull they leave: {} were in it, 12 s later {} are, and nobody touches it", was_in, still_in));
    let again = to_phase(&mut g, Some(ASSAULT), 20);
    c.line(again.is_some() && survival(&g).course.as_ref().map_or(0, |s| s.rules.waves) == 2, "and then they assault again");
}

fn upstairs(c: &mut Check) {
    let (mut g, x, y, _z) = match besieged(12, true) {
        Some(v) => v,
        None => return c.line(false, "somebody upstairs is besieged"),
    };
    let on = to_phase(&mut g, Some(ASSAULT), 130).is_some();
    let mut t = None;
    for f in 0..120 * 60 {
        go(&mut g, 1);
        let p = (g.ch.x, g.ch.y, g.ch.z);
        if survival(&g).foes.list.iter().any(|z| z.alive() && flat(z.x, z.y, p.0, p.1) < 60.0 && (z.z - p.2).abs() < 12.0) {
            t = Some(f as f64 / 60.0);
            break;
        }
    }
    let home = survival(&g).course.as_ref().map_or(false, |s| s.home);
    c.line(on && t.is_some() && home, &format!("one who is upstairs is besieged as well: the first is up there {:.0} s into the assault ({:?} in the house, at it)", t.unwrap_or(-1.0), about(&g, x, y)));
}

// A hut of nine tiles under a pitched roof, with metal on its walls and a door that is barred: they go for what is weakest.
fn small(c: &mut Check) {
    let got = home(false).map(|(mut g, x, y, _z)| {
        hut(&mut g, x, y, 3, BARRED, 0);
        let z = door(&g).z;
        for i in -1..2 {
            for j in -1..2 {
                let b = storeys::up(&g, ROOF, 1, x + SIDE * (i as f64), y + SIDE * (j as f64), false, z + HIGH);
                g.world.blocks.add(b);
            }
        }
        g.world.blocks.settle();
        stand_at(&mut g, x + 40.0, y + 40.0, z, -1.0, 0.0);
        survival_mut(&mut g).command("siege", "10");
        go(&mut g, 5);
        let mid = survival(&g).course.as_ref().map_or(1.0e9, |s| flat(s.mid.0, s.mid.1, x, y));
        to_phase(&mut g, Some(ASSAULT), 130);
        go(&mut g, 2);
        let goes: Vec<[f64; 3]> = survival(&g).course.as_ref().map_or(Vec::new(), |s| s.goes.iter().map(|t| t.at).collect());
        // (the window has no boards: it is in the west wall)
        let window = goes.iter().any(|t| flat(t[0], t[1], x - 60.0, y) < 1.0);
        let mut inside = None;
        for f in 0..120 * 60 {
            go(&mut g, 1);
            if survival(&g).course.as_ref().map_or(false, |s| s.got_in) {
                inside = Some(f / 60);
                break;
            }
        }
        (mid < 1.0, goes.len(), window, inside)
    });
    c.line(got.map_or(false, |g| g.0 && g.1 >= 2 && g.2 && g.3.is_some()), &format!("a hut under a pitched roof, barred and with metal on it: they are in by its bare window or beside it ({:?}: about its middle, places, the window is one, in after s)", got));
}

// An open door: whoever tries still tries what is shut, the assault goes in by it.
fn open_door(c: &mut Check) {
    let (mut g, x, y, _z) = match besieged(12, false) {
        Some(v) => v,
        None => return c.line(false, "a built house with its door open is besieged"),
    };
    to_phase(&mut g, Some(ASSAULT), 130);
    set_door(&mut g, HUNG, OPEN);
    let before = whole(&g);
    go(&mut g, 12 * 60);
    let (inside, _) = about(&g, x, y);
    c.line(inside >= 6 && before - whole(&g) <= 6.0, &format!("with the door open they storm in by it, {} in 12 s, and beat on next to nothing ({:.0} blows' worth)", inside, before - whole(&g)));
}

fn ends(c: &mut Check) {
    let broken = besieged(10, false).map(|(mut g, _x, _y, _z)| {
        go(&mut g, 600);
        slay(&mut g, 7);
        let mut how = None;
        for _f in 0..10 {
            go(&mut g, 1);
            how = how.or(survival(&g).events.iter().find(|e| e.kind == EventKind::SiegeOver).map(|e| e.amount));
        }
        (how, phase(&g))
    });
    c.line(broken == Some((Some(11.0), None)), &format!("with 7 of 10 down it is broken, and the thanks are those for a house that none got into ({:?})", broken));
    let left = besieged(10, false).map(|(mut g, x, y, _z)| {
        to_phase(&mut g, Some(TESTING), 100);
        stand_out(&mut g, x + 330.0, y);
        go(&mut g, 60);
        let followed = survival(&g).course.as_ref().map_or(false, |s| s.rules.followed);
        let over = to_phase(&mut g, None, 100);
        (followed, over)
    });
    c.line(left.map_or(false, |l| l.0 && l.1.map_or(false, |t| t < 62.0)), &format!("who goes out is hunted as ever, and after 60 s it is over ({:?})", left));
    // all of it comes down
    let down = besieged(10, false).map(|(mut g, _x, _y, _z)| {
        to_phase(&mut g, Some(ASSAULT), 130);
        g.world.blocks.clear();
        go(&mut g, 2);
        let home = survival(&g).course.as_ref().map_or(true, |s| s.home);
        (home, to_phase(&mut g, None, 100).is_some())
    });
    c.line(down == Some((false, true)), &format!("and so is one whose house has come down ({:?}: at home, over)", down));
}

fn stand_out(g: &mut Game, x: f64, y: f64) {
    g.ch.place(x, y, 0.0);
    g.ch.z = g.world.footing(x, y);
}

// The night's pack begins one, as in a town; hardcore has none.
fn begins(c: &mut Check) {
    let night = home(false).map(|(mut g, _x, _y, _z)| {
        let s = survival_mut(&mut g);
        s.foes.nobody = false;
        s.set_clock(Some("23:00".to_string()), None);
        s.night.nights = 1;
        go(&mut g, 2);
        survival_mut(&mut g).night.waiting = 8;
        survival_mut(&mut g).night.pulses = 3;
        let mut begun = 0;
        for _f in 0..600 {
            go(&mut g, 1);
            begun += seen(&g, EventKind::SiegeBegins);
        }
        (begun, up(&g))
    });
    c.line(night.map_or(false, |n| n.0 == 1 && n.1 >= 8), &format!("the pack of a night lays siege to it ({:?}: sieges begun, in it)", night));
    let hard = home(false).map(|(mut g, _x, _y, _z)| {
        survival_mut(&mut g).set_mode(HARDCORE);
        survival_mut(&mut g).command("siege", "10");
        go(&mut g, 30);
        phase(&g).is_none()
    });
    c.line(hard == Some(true), "and in hardcore nobody does");
}

// What is drawn of those who beat on a wall that still stands stays on their side of it: how often a bone of one is farther in than a hand's
// breadth, of so many that are near a wall. (In a corner too narrow for it the hand of one that bites is, for a frame or two.)
fn outside(c: &mut Check) {
    let mut g = match besieged(14, false) {
        Some(v) => v.0,
        None => return c.line(false, "fourteen are called"),
    };
    g.onslaught.set_rich(true);
    let _ = to_phase(&mut g, Some(ASSAULT), 200);
    let (mut deep, mut often, mut biting, mut all) = (0.0f64, 0, 0, 0);
    for _f in 0..60 * 30 {
        go(&mut g, 1);
        let near: Vec<(u32, f64, f64, f64, bool)> = survival(&g).foes.list.iter().filter(|z| z.alive() && z.knock <= 0.0 && z.stagger <= 0.0).map(|z| (z.id, z.x, z.y, z.z, z.act != worldlib::survive_foes::Move::Free)).collect();
        for (id, x, y, z, bites) in near {
            if !g.world.blocks.list.iter().any(|b| (b.x - x).abs() < 60.0 && (b.y - y).abs() < 60.0) {
                continue;
            }
            all += 1;
            let mut most = 0.0f64;
            for b in drawn_bones(&g, id) {
                if let Some((t, i)) = g.world.blocks.barrier((x, y), (b[0], b[1]), z, 0.0) {
                    let w = g.world.blocks.list[i];
                    if framing::kind_of(w.kind) == framing::WALL && framing::stage_of(w.kind) > 1 && b[2] > w.z && b[2] < w.top() {
                        most = most.max((1.0 - t) * ((b[0] - x).powi(2) + (b[1] - y).powi(2)).sqrt() - 4.0);
                    }
                }
            }
            if most > 4.0 {
                often += !bites as u32;
                biting += bites as u32;
            }
            deep = deep.max(most);
        }
    }
    c.line(often == 0 && biting * 200 < all && all > 300, &format!("nothing of who beats on a wall is seen on its other side (of {}: {} times, and {} times the hand of one that bites, {:.0} at the most)", all, often, biting, deep));
}

fn twice(c: &mut Check) {
    let play = || {
        besieged(12, false).map(|(mut g, _x, _y, _z)| {
            go(&mut g, 80 * 60);
            let n = up(&g);
            slay(&mut g, n / 2);
            go(&mut g, 20 * 60);
            (g.fingerprint(), phase(&g))
        })
    };
    let (a, b) = (play(), play());
    c.line(a.is_some() && a == b, "the same script gives the same, to the fingerprint");
}

fn cost(c: &mut Check) {
    let (mut g, _x, _y, _z) = match besieged(40, false) {
        Some(v) => v,
        None => return c.line(false, "40 are called"),
    };
    let (mut total, mut worst, mut over) = (0.0f64, 0.0f64, 0);
    let frames = 7200;
    for _f in 0..frames {
        let i = input(0, 0);
        g.update(&i);
        let t = Instant::now();
        g.update_horde(&i);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        total += ms;
        worst = worst.max(ms);
        over += (ms > 3.0) as u32;
        survival_mut(&mut g).needs = Needs::new();
        survival_mut(&mut g).dead = false;
    }
    println!("      40 besiege a built house, {} steps, {} pieces left: mean {:.3} ms, worst {:.3} ms, {} over 3 ms", frames, g.world.blocks.list.len(), total / frames as f64, worst, over);
    c.time(total / (frames as f64) < 1.0, "with 40 at it the whole survival step is under 1 ms on average");
}

pub fn run(c: &mut Check) {
    println!("a siege of a house of one's own:");
    begins(c);
    course(c);
    small(c);
    open_door(c);
    upstairs(c);
    ends(c);
    outside(c);
    twice(c);
    cost(c);
}
