// What the checks share: a game with survival on, frames of input, finding a zombie to look at, and the PASS / FAIL lines.

use survival::item::ItemId;
use fang::host::Input;
use fang::math::{atan2, PI};
use worldlib::doors::DoorAt;
use worldlib::game::{Game, MOUSE_SENS};
use worldlib::survive::{EventKind, Survival};

pub const DT: f32 = 1.0 / 60.0;

pub struct Check {
    pub failures: u32,
}

impl Check {
    pub fn new() -> Check {
        Check { failures: 0 }
    }

    pub fn line(&mut self, ok: bool, what: &str) {
        if ok {
            println!("PASS  {}", what);
        } else {
            println!("FAIL  {}", what);
            self.failures += 1;
        }
    }

    // A time that was measured. It is printed, and marked when it is over its bound, but it never fails: a busy machine misses any
    // bound (AGENTS.md, "Measure work, not time"). `what` has " ms" in it: check-survival.sh compares the builds' texts without such lines.
    pub fn time(&self, within: bool, what: &str) {
        println!("      {}{}", what, if within { "" } else { "  (OVER ITS BOUND)" });
    }
}

pub fn input(keys: u64, buttons: u8) -> Input {
    let mut i = Input::idle(DT);
    i.keys = keys;
    i.buttons = buttons;
    i
}

// Streets to go on to when there are too few homes round where one starts (the start's come first).
pub const STREETS: [(f64, f64); 5] = [(0.0, 0.0), (3000.0, 0.0), (-3000.0, 0.0), (0.0, 3000.0), (0.0, -3000.0)];

pub fn new_game() -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.enable_survival();
    // the checks are about one thing at a time: nobody comes because it has been quiet (director.rs has it on)
    if let Some(s) = g.survival.as_mut() {
        s.director.on = false;
    }
    g
}

pub fn survival(g: &Game) -> &Survival {
    match &g.survival {
        Some(s) => s,
        None => std::process::exit(3),
    }
}

pub fn survival_mut(g: &mut Game) -> &mut Survival {
    match &mut g.survival {
        Some(s) => s,
        None => std::process::exit(3),
    }
}

// The same in the original's grid towns, for the checks that know their places in them.
pub fn new_grid_game() -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.start_grid_towns();
    g.enable_survival();
    g
}

// One frame, as the binaries do it.
pub fn frame(g: &mut Game, i: &Input) {
    g.update(i);
    g.update_horde(i);
}

// Opens (or shuts) every door of the houses that have rooms now: for checks that are about something else.
pub fn set_all_doors(g: &mut Game, open: bool) {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            for n in 0..g.world.slots[i].open[k].doors.len() {
                g.world.set_door(DoorAt { slot: i, house: k, n: n }, open);
            }
        }
    }
}

// How often the last step's events had `kind`.
pub fn seen(g: &Game, kind: EventKind) -> u32 {
    let s = survival(g);
    let mut n = 0;
    for i in 0..s.events.len() {
        if s.events[i].kind == kind {
            n += 1;
        }
    }
    n
}

// One of a kind goes into the hands, as its key would take it there. False: there is none, or no room to put the other away.
pub fn take_in_hand(s: &mut Survival, what: ItemId) -> bool {
    match s.bag.find(what) {
        Some(cell) => {
            let mut home = s.hand_from;
            let done = s.bag.hold(cell, &mut home);
            s.hand_from = home;
            done
        }
        None => false,
    }
}

pub fn report(g: &Game) {
    println!("      {}", survival(g).report());
}

// The mouse motion that turns the camera to the nearest living zombie (0, false when there is none).
pub fn aim_at_nearest(g: &Game) -> (i32, bool) {
    let s = survival(g);
    let mut near = 1.0e12;
    let mut want = 0.0f32;
    let mut found = false;
    for i in 0..s.foes.list.len() {
        let z = s.foes.list[i];
        if !z.alive() {
            continue;
        }
        let dx = z.x - g.ch.x;
        let dy = z.y - g.ch.y;
        if dx * dx + dy * dy < near {
            near = dx * dx + dy * dy;
            want = atan2(-(dx as f32), -(dy as f32));
            found = true;
        }
    }
    let mut d = want - g.boom.yaw;
    while d > PI {
        d -= 2.0 * PI;
    }
    while d < -PI {
        d += 2.0 * PI;
    }
    if !found {
        return (0, false);
    }
    ((-d / MOUSE_SENS) as i32, true)
}
