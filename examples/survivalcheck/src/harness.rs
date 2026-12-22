// What the checks share: a game with survival on, frames of input, finding a zombie to look at, and the PASS / FAIL lines.

use fang::host::Input;
use fang::math::{atan2, PI};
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
}

pub fn input(keys: u64, buttons: u8) -> Input {
    let mut i = Input::idle(DT);
    i.keys = keys;
    i.buttons = buttons;
    i
}

pub fn new_game() -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.enable_survival();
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

// One frame, as the binaries do it.
pub fn frame(g: &mut Game, i: &Input) {
    g.update(i);
    g.update_horde(i);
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
