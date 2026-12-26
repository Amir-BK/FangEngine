// The game itself, flying and jumping on the real server (docs/design/vehicles.md, V4c; tools/check-together.sh --only live). The players are
// those of air.rs: the game with its own prediction, driven by keys and the mouse; the server is worldserver, over a line that is slow and
// uneven. So this is what joins the two that air.rs (the game, and a stand-in for the server) and airmen.rs (the server, and players that do
// not go ahead of it) look at one by one. After `come` with five and `airmen carry`: two at an An-2, one who stays there, two at a helicopter.

use std::time::{Duration, Instant};

use fang::host::{KEY_CTRL, KEY_F, KEY_FIRE, KEY_THRUST, KEY_UP};
use fangnet::{Socket, State};
use flightlib::model::Plane;
use netplay::{Player, Session, Stage};
use worldlib::fleet::{Ride, WRECK};
use worldlib::flight::GU;
use worldlib::led::Led;

use crate::air::{stick, wrap, Seat, FRAME};
use crate::ladder::players;
use crate::{Check, Dice, Pipe};

const DELAY: f64 = 0.10; // seconds each way,
const JITTER: f64 = 0.04; // and so much more or less

struct One {
    seat: Seat,
    socket: Option<Socket>,
    up: Pipe,
    down: Pipe,
    let_go: u32, // of what was corrected, that right after the server had to let inputs go, or could not take them in time
    full: f64,
}

struct Live {
    all: Vec<One>,
    from: Instant,
    frames: u64,
    dice: Dice,
    wrong: u32, // messages that a game did not understand
}

impl Live {
    fn new(url: &str, word: &str, stamp: u32, keys: &[Vec<u8>]) -> Live {
        let mut all: Vec<One> = keys.iter().enumerate().map(|(k, key)| {
            let mut seat = Seat::new();
            seat.session = Session::new(Player { name: format!("G{}", k), looks: Vec::new(), key: key.clone(), word: word.to_string() }, stamp);
            One { seat: seat, socket: None, up: Pipe::new(), down: Pipe::new(), let_go: 0, full: -100.0 }
        }).collect();
        // (a game takes a second or more to make, and the server hangs up on a line that says nothing for a while)
        for one in all.iter_mut() {
            one.socket = Socket::open(url).ok();
        }
        Live { all: all, from: Instant::now(), frames: 0, dice: Dice { s: 5 }, wrong: 0 }
    }

    fn led(&self, p: usize) -> &Led {
        self.all[p].seat.game.led.as_ref().unwrap()
    }

    fn frame(&mut self) {
        let due = self.frames as f64 * FRAME;
        self.frames += 1;
        let now = self.from.elapsed().as_secs_f64();
        if now < due {
            std::thread::sleep(Duration::from_secs_f64(due - now));
        } else if now > due + 0.25 {
            // (a program that had to wait does not make up for it)
            self.frames = (now / FRAME) as u64 + 1;
        }
        let now = self.from.elapsed().as_secs_f64();
        for one in self.all.iter_mut() {
            let late = |dice: &mut Dice| DELAY + JITTER * ((dice.below(2001) as f64) / 1000.0 - 1.0);
            let mut open = false;
            if let Some(s) = one.socket.as_mut() {
                open = s.state() == State::Open;
                if open && one.seat.session.stage == Stage::Away {
                    one.seat.session.greet();
                }
                while let Some(m) = s.next() {
                    one.down.put(now, late(&mut self.dice), m);
                }
            }
            if one.seat.game.led.as_ref().map_or(false, |l| l.waiting() >= 12) {
                one.full = now;
            }
            while let Some(m) = one.down.get(now) {
                let was = one.seat.game.led.as_ref().map_or(0, |l| l.corrected);
                if !one.seat.hear(&m) {
                    self.wrong += 1;
                }
                if now - one.full < 1.0 {
                    one.let_go += one.seat.game.led.as_ref().map_or(0, |l| l.corrected) - was;
                }
            }
            one.seat.frame();
            for m in one.seat.session.post() {
                one.up.put(now, late(&mut self.dice), m);
            }
            if open {
                if let Some(s) = one.socket.as_mut() {
                    while let Some(m) = one.up.get(now) {
                        s.send(&m);
                    }
                }
            }
        }
    }

    fn until(&mut self, most: f64, fly: &mut dyn FnMut(&mut Live), done: &dyn Fn(&Live) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(most);
        while Instant::now() < end {
            if done(self) {
                return true;
            }
            fly(self);
            self.frame();
        }
        done(self)
    }

    fn run(&mut self, seconds: f64) {
        self.until(seconds, &mut |_| {}, &|_| false);
    }

    // A key held for a while, and let go, with what `fly` does besides.
    fn press(&mut self, p: usize, key: u64, seconds: f64, fly: &mut dyn FnMut(&mut Live)) {
        self.until(seconds, &mut |s| { fly(s); s.all[p].seat.keys |= key; }, &|_| false);
        self.all[p].seat.keys &= !key;
    }

    // The aircraft that `p` flies, as its own game has it.
    fn plane(&self, p: usize) -> Option<Plane> {
        match self.led(p).ride {
            Some(Ride::Air(r)) => Some(r.body().plane),
            _ => None,
        }
    }

    fn agl(&self, p: usize) -> f32 {
        self.plane(p).map_or(0.0, |a| a.readouts().altitude_agl)
    }

    // Everybody has come and stands where the server has put him.
    fn arrive(&mut self) -> bool {
        let there = self.until(40.0, &mut |_| {}, &|s| (0..s.all.len()).all(|p| s.all[p].seat.session.stage == Stage::Here && s.led(p).placed));
        self.run(2.0);
        there
    }

    fn told(&self, p: usize, what: &str) -> bool {
        self.all[p].seat.notices.iter().any(|n| n.starts_with(what))
    }

    fn falls(&self, p: usize) -> bool {
        self.led(p).in_air() && self.all[p].seat.game.dive.is_some() && !self.all[p].seat.game.aboard()
    }

    // `p` is down, on foot, with nothing of the fall left.
    fn is_down(&self, p: usize) -> bool {
        let g = &self.all[p].seat.game;
        !self.led(p).in_air() && g.dive.is_none() && !g.aboard() && self.led(p).placed
    }

    // After it, the keys walk it, and the server agrees.
    fn walks(&mut self, check: &mut Check, p: usize, what: &str) {
        self.run(1.5);
        let (was, wrong) = (self.led(p).feet.place(), self.led(p).corrected);
        self.press(p, KEY_UP, 1.5, &mut |_| {});
        self.run(0.5);
        let at = self.led(p).feet.place();
        let went = (at[0] - was[0]).hypot(at[1] - was[1]) / GU;
        check.timed(went > 0.5 && self.led(p).corrected == wrong, &format!("{} walks on: {:.1} m, {} corrections", what, went, self.led(p).corrected - wrong));
    }

    fn judged(&self, check: &mut Check, p: usize, least: u32, what: &str) {
        let led = self.led(p);
        let ok = led.checked >= least && led.corrected <= self.all[p].let_go;
        check.timed(ok, &format!("{}: {} Rides of the server's held against the game's own, {} at the stick and {} in the air were others, {} corrections in all ({} after the server let inputs go), the worst of {:.2} units", what, led.checked, led.off_wheel, led.off_air, led.corrected, self.all[p].let_go, led.worst));
    }
}

// Full lever; off the ground at 108 km/h, and up at 125.
fn climb(s: &mut Live, p: usize, heading: f32) {
    let plane = match s.plane(p) {
        Some(a) => a,
        None => return,
    };
    let rd = plane.readouts();
    let (_bank, _pitch, hd) = plane.bank_pitch_heading();
    let y = if rd.on_ground {
        if rd.ias_kmh > 108.0 { 0.45 } else { 0.0 }
    } else {
        let want = (5.0 + (rd.ias_kmh - 125.0) * 0.25).max(-2.0).min(11.0);
        ((want - rd.pitch_deg) * 0.07).max(-0.4).min(0.5)
    };
    let seat = &mut s.all[p].seat;
    seat.keys = KEY_THRUST;
    stick(seat, (1.5 * wrap(heading - hd)).max(-0.3).min(0.3), y);
}

// The An-2: two board, it takes off, one jumps and pulls, the pilot jumps and leaves it to the device; the one who stays sees them fall.
fn plane(check: &mut Check, s: &mut Live) {
    check.line(s.arrive(), "three games come, beside an An-2");
    for p in 0..2 {
        s.press(p, KEY_F, 0.1, &mut |_| {});
        s.run(1.5);
    }
    let sits = |s: &Live, p: usize| s.led(p).convoy.mine.map(|m| m.place);
    check.line(sits(s, 0) == Some(0) && sits(s, 1) == Some(1) && s.led(0).at_stick() && !s.led(1).at_stick(), &format!("F boards, the first at the stick, the second beside: {:?} {:?}", sits(s, 0), sits(s, 1)));
    let id = s.led(0).convoy.mine.map_or(0, |m| m.id);
    let heading = s.plane(0).map_or(0.0, |a| a.bank_pitch_heading().2);
    let mut up = |s: &mut Live| climb(s, 0, heading);
    let off = s.until(90.0, &mut up, &|s| s.agl(0) > 130.0);
    check.line(off, &format!("it takes off and climbs: {:.0} m over the ground", s.agl(0)));
    let (a, b) = (s.led(0).feet.place(), s.led(1).feet.place());
    let apart = (a[0] - b[0]).hypot(a[1] - b[1]) / GU;
    check.line(apart < 40.0 && sits(s, 1) == Some(1), &format!("the one beside the pilot goes along: {:.0} m from him, as his own game has it", apart));
    // the passenger jumps
    s.press(1, KEY_F, 0.8, &mut up);
    let out = s.until(2.0, &mut up, &|s| s.falls(1));
    check.line(out, "F held: he is out and falls");
    s.press(1, KEY_FIRE, 0.1, &mut up);
    let who = s.all[1].seat.session.who;
    let seen = s.until(8.0, &mut up, &|s| s.led(2).convoy.falling.iter().any(|f| f.who == who && f.open > 0.9));
    let high = s.led(2).convoy.falling.iter().find(|f| f.who == who).map_or(0.0, |f| (f.z - s.led(2).feet.place()[2]) / GU);
    check.line(seen, &format!("Space opens the parachute, and the one who stays sees him under it, {:.0} m up", high));
    let down = s.until(90.0, &mut up, &|s| s.is_down(1) && s.agl(0) > 260.0);
    check.line(down && s.all[1].seat.game.landed.is_some(), "he lands, and his canopy lies there");
    s.all[0].seat.keys = 0;
    s.judged(check, 0, 600, "the pilot");
    s.press(0, KEY_F, 0.8, &mut |_| {});
    let out = s.until(2.0, &mut |_| {}, &|s| s.falls(0));
    check.line(out, "the pilot jumps from the stick");
    s.walks(check, 1, "who has landed");
    s.judged(check, 1, 100, "his fall");
    let down = s.until(90.0, &mut |_| {}, &|s| s.is_down(0));
    check.line(down && s.all[0].seat.game.landed.is_some(), "the device opens the pilot's parachute, and he lands");
    s.walks(check, 0, "he");
    s.judged(check, 0, 700, "the pilot, with his fall");
    let empty = s.led(2).convoy.seats(id).iter().all(|&w| w == 0);
    check.line(empty && s.led(2).convoy.stand(id).is_some(), "the one who stays is told that nobody is aboard any more");
}

// The helicopter: two go up, one jumps too low, and the pilot lets it come down too hard.
fn heli(check: &mut Check, s: &mut Live) {
    check.line(s.arrive(), "two games come, beside a helicopter");
    for p in 0..2 {
        s.press(p, KEY_F, 0.1, &mut |_| {});
        s.run(1.5);
    }
    check.line(s.led(0).at_stick() && s.led(1).convoy.mine.map(|m| m.place) == Some(1), "F boards both");
    let id = s.led(0).convoy.mine.map_or(0, |m| m.id);
    let up = s.until(60.0, &mut |s| s.all[0].seat.keys = KEY_THRUST, &|s| s.agl(0) > 28.0);
    s.all[0].seat.keys = 0;
    check.line(up, &format!("it rises: {:.0} m over the ground", s.agl(0)));
    s.press(1, KEY_F, 0.8, &mut |_| {});
    let out = s.until(2.0, &mut |_| {}, &|s| s.falls(1));
    let before = s.led(1).feet.place();
    let gone = s.until(15.0, &mut |_| {}, &|s| s.told(1, netplay::moved(3)));
    s.run(3.0);
    let at = s.led(1).feet.place();
    check.line(out && gone && s.is_down(1) && (at[0] - before[0]).hypot(at[1] - before[1]) / GU > 20.0, &format!("one jumps too low and does not pull: told \"{}\", and stands somewhere else, not falling", netplay::moved(3)));
    s.walks(check, 1, "he");
    s.judged(check, 0, 200, "the pilot");
    let hit = s.until(60.0, &mut |s| s.all[0].seat.keys = KEY_CTRL, &|s| s.told(0, netplay::moved(2)));
    s.all[0].seat.keys = 0;
    s.run(3.0);
    check.line(hit && s.is_down(0), &format!("the lever down to the ground: told \"{}\", out of it and on foot", netplay::moved(2)));
    s.walks(check, 0, "the pilot");
    let lies = s.until(15.0, &mut |_| {}, &|s| s.led(1).convoy.stand(id).map_or(false, |t| t.how == WRECK));
    check.line(lies, "and the other game has its wreck");
}

pub fn run(stamp: u32, url: &str, word: &str, kept: &str, part: &str) {
    let mut check = Check::new();
    let keys: Vec<Vec<u8>> = players(kept).into_iter().map(|p| p.0).collect();
    let mine = if part == "plane" { &keys[0..3] } else { &keys[3..5] };
    let mut s = Live::new(url, word, stamp, mine);
    if part == "plane" {
        plane(&mut check, &mut s);
    } else {
        heli(&mut check, &mut s);
    }
    check.line(s.wrong == 0, &format!("{} messages not understood", s.wrong));
    check.end();
}
