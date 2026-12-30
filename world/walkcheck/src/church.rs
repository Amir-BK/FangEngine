// The church (worldlib's church.rs, docs/design/church.md): on the survival game's island the figure walks in at the front door of one,
// through the porch into the nave and into the sacristy, climbs to the organ loft, goes over into the tower, climbs to the bell, walks to
// the arches there, and comes down and out again. Nothing may jump or fall, and the camera may not end up in a wall.
//   walkcheck church         only this (it says where the church stands)

use worldgen::civic::CHURCH;
use worldlib::church;
use worldlib::housewalk::{self, GROUND_UP};
use worldlib::town::HouseSpec;

use crate::climb::{find, walk_of};
use crate::*;

struct Visit {
    s: HouseSpec,
    leap: f64,    // the largest change of height in a frame
    in_wall: u32, // frames with the camera inside a wall
    frames: u32,
}

impl Visit {
    // A point of the church's plan in the world.
    fn at(&self, x: f64, y: f64) -> (f64, f64) {
        housewalk::to_world(&self.s, self.s.shift - self.s.w * 0.5 + x, self.s.front_b - self.s.d + y)
    }

    // Where the figure is in the plan's places.
    fn here(&self, g: &Game) -> (f64, f64) {
        let (a, f) = housewalk::to_local(&self.s, g.ch.x, g.ch.y);
        (a - (self.s.shift - self.s.w * 0.5), f - (self.s.front_b - self.s.d))
    }

    fn step(&mut self, g: &mut Game, i: &Input) {
        let z = g.ch.z;
        g.update(i);
        self.frames += 1;
        self.leap = self.leap.max((g.ch.z - z).abs());
        if let Some(h) = walk_of(g, &self.s) {
            let (a, f) = housewalk::to_local(&self.s, g.cam.x, g.cam.y);
            let z = g.cam.alt;
            if h.solid.iter().any(|b| a > b.a0 + 0.5 && a < b.a1 - 0.5 && f > b.f0 + 0.5 && f < b.f1 - 0.5 && z > b.z0 + 0.5 && z < b.z1 - 0.5) {
                self.in_wall += 1;
            }
        }
    }

    // Walks to (x, y) of the plan, steering by the mouse, until there or on a ladder.
    fn walk(&mut self, g: &mut Game, x: f64, y: f64) -> bool {
        let to = self.at(x, y);
        for _i in 0..500 {
            let (dx, dy) = (g.ch.x - to.0, g.ch.y - to.1);
            if dx.hypot(dy) < 7.0 {
                return true;
            }
            let mut i = input(KEY_UP);
            i.dx = (-wrap_angle(atan2(dx as f32, dy as f32) - g.boom.yaw) / MOUSE_SENS).round() as i32;
            self.step(g, &i);
            if g.ch.climbing {
                return true;
            }
        }
        false
    }

    // Holds the forward key on a ladder until off it: the frames it took.
    fn climb(&mut self, g: &mut Game) -> u32 {
        let mut n = 0;
        while n < 1200 && g.ch.climbing {
            self.step(g, &input(KEY_UP));
            n += 1;
        }
        n
    }

    // Walks the points one after the other; where it stopped short, if it did.
    fn way(&mut self, g: &mut Game, points: &[(f64, f64)]) -> Result<(), (f64, f64)> {
        for p in points {
            if !self.walk(g, p.0, p.1) {
                return Err(self.here(g));
            }
        }
        Ok(())
    }
}

fn said(r: Result<(), (f64, f64)>) -> String {
    match r {
        Ok(()) => String::new(),
        Err(p) => format!(" (stopped at {:.0} {:.0})", p.0, p.1),
    }
}

pub fn run(rep: &mut Report) {
    println!("-- the church");
    let (mut g, s) = match find(CHURCH) {
        Some(f) => f,
        None => return rep.line(false, "one was found"),
    };
    println!("      at {:.0} {:.0}, facing {:.2} {:.2}, floor {:.0}, {:.0} deep, front {:.0}, shift {:.0}", s.lcx, s.lcy, s.fx, s.fy, s.base + GROUND_UP, s.d, s.front_b, s.shift);
    let mut v = Visit { s: s, leap: 0.0, in_wall: 0, frames: 0 };
    let mid = (church::TOWER_X0 + church::TOWER_X1) * 0.5;
    let (cy, edge) = (church::choir(&s), church::loft_edge(&s));
    let (x, y) = v.at(mid, s.d + 90.0);
    g.teleport(x, y, 0.0);
    let mut n = 0;
    while n < 400 && walk_of(&g, &s).is_none() {
        g.update(&input(0));
        n += 1;
    }
    let ladders = match walk_of(&g, &s) {
        Some(h) if h.ladders.len() == 2 => [h.ladders[0], h.ladders[1]],
        _ => return rep.line(false, "the open church has its two ladders"),
    };
    let floor = s.base + GROUND_UP;
    let (loft, bz) = (ladders[0].deck, ladders[1].deck);
    let yaw = atan2(s.fx as f32, s.fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.footing(x, y);
    g.boom = Boom::new(yaw);
    for _i in 0..60 {
        v.step(&mut g, &input(0));
    }
    let ground = g.ch.z;
    v.leap = 0.0;

    // in at the front door, through the porch to the nave, into the sacristy and back
    let r = v.way(&mut g, &[(mid, s.d - 40.0)]);
    rep.line(r.is_ok() && (g.ch.z - floor).abs() < 0.5, &format!("in at the front door{}", said(r)));
    let r = v.way(&mut g, &[(mid, s.d - 190.0), (mid, cy + 20.0), (232.0, cy - 20.0), (232.0, 74.0), (296.0, 68.0)]);
    let p = v.here(&g);
    rep.line(r.is_ok() && p.0 > church::SACRISTY_X && p.1 < church::SACRISTY_Y, &format!("through the nave into the sacristy{}", said(r)));
    let r = v.way(&mut g, &[(232.0, 72.0), (232.0, cy - 30.0), (mid, cy - 30.0)]);
    rep.line(r.is_ok() && (g.ch.z - floor - 8.0).abs() < 0.5, &format!("back into the choir, a step up{}", said(r)));

    // up to the loft
    let line = |k: usize| ladders[k].f - (s.front_b - s.d);
    let r = v.way(&mut g, &[(mid, cy + 20.0), (64.0, cy + 20.0), (60.0, edge - 48.0), (48.0, line(0) + 4.0)]);
    let took = g.ch.climbing;
    let n = v.climb(&mut g);
    rep.line(r.is_ok() && took && (g.ch.z - loft).abs() < 0.5, &format!("up the ladder to the loft in {:.1} s{}", n as f64 / 60.0, said(r)));

    // over into the tower and up to the bell
    let r = v.way(&mut g, &[(60.0, edge + 30.0), (mid, edge + 30.0), (mid, s.d - church::TOWER_DEEP + 24.0), (mid, line(1) + 4.0)]);
    let took = g.ch.climbing;
    let n = v.climb(&mut g);
    rep.line(r.is_ok() && took && (g.ch.z - bz).abs() < 0.5, &format!("into the tower and up to the bell in {:.1} s{}", n as f64 / 60.0, said(r)));
    let deck = s.d - church::DECK_DEEP;
    let r = v.way(&mut g, &[(mid - 40.0, deck + 40.0), (mid, s.d - 26.0), (mid + 40.0, deck + 40.0), (church::TOWER_X1 - 26.0, deck + 24.0), (church::TOWER_X0 + 26.0, deck + 24.0)]);
    let stays = (g.ch.z - bz).abs() < 0.5;
    // against the rail at the ladder's side, beside the ladder
    v.walk(&mut g, church::TOWER_X0 + 30.0, deck - 60.0);
    let held = v.here(&g).1;
    rep.line(r.is_ok() && stays && held > deck && (g.ch.z - bz).abs() < 0.5, &format!("to all sides of the belfry, and the rail holds{}", said(r)));

    // down again, head first at each ladder
    let r = v.way(&mut g, &[(mid, deck + 34.0), (mid, deck - 20.0)]);
    let took = g.ch.climbing;
    v.climb(&mut g);
    rep.line(r.is_ok() && took && (g.ch.z - loft).abs() < 0.5, &format!("down to the loft{}", said(r)));
    // (the key still held does not take one up again)
    for _i in 0..20 {
        v.step(&mut g, &input(0));
    }
    let r = v.way(&mut g, &[(mid, s.d - church::TOWER_DEEP - 26.0), (48.0, edge + 26.0), (48.0, edge - 20.0)]);
    let took = g.ch.climbing;
    v.climb(&mut g);
    rep.line(r.is_ok() && took && (g.ch.z - floor).abs() < 0.5, &format!("down to the nave{}", said(r)));
    for _i in 0..20 {
        v.step(&mut g, &input(0));
    }
    let r = v.way(&mut g, &[(62.0, edge - 60.0), (62.0, cy + 20.0), (mid, cy + 20.0), (mid, s.d - 60.0), (mid, s.d + 90.0)]);
    rep.line(r.is_ok() && (g.ch.z - ground).abs() < 6.0, &format!("and out{}", said(r)));
    rep.line(v.leap < 9.0, &format!("no jump on the way: {:.1} up or down at most in a frame", v.leap));
    rep.line(v.in_wall == 0, &format!("the camera in a wall in {} of {} frames", v.in_wall, v.frames));
}
