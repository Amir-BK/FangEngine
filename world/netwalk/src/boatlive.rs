// The game itself, rowing and taking the ferry off on the real server (docs/design/vehicles.md, V4d; tools/check-together.sh --only boatlive). The
// players are airlive.rs's kind: the game with its own prediction, driven by keys, over a line that is slow and uneven. So this is what joins the
// two that carcheck's boats.rs (the game, and no server) and crews.rs (the server, and players that do not go ahead of it) look at one by one.
// After `come` with nine and `crews carry`: two beside a rowing boat, two on the ferry.

use std::time::{Duration, Instant};

use fang::host::{KEY_DOWN, KEY_F, KEY_R, KEY_UP};
use fangnet::{Socket, State};
use netplay::{Player, Session, Stage};
use worldlib::character::SWIM_IN;
use worldlib::chunk::WATER_Y;
use worldlib::fleet::{self, STANDS};
use worldlib::led::Led;

use crate::air::{Seat, FRAME};
use crate::ladder::players;
use crate::{Check, Dice, Pipe};

const DELAY: f64 = 0.10; // seconds each way,
const JITTER: f64 = 0.04; // and so much more or less
const METRE: f64 = 1.0 / 0.03; // game units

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

    fn until(&mut self, most: f64, done: &dyn Fn(&Live) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(most);
        while Instant::now() < end {
            if done(self) {
                return true;
            }
            self.frame();
        }
        done(self)
    }

    fn run(&mut self, seconds: f64) {
        self.until(seconds, &|_| false);
    }

    // A key held for a while, and let go.
    fn press(&mut self, p: usize, key: u64, seconds: f64) {
        self.all[p].seat.keys |= key;
        self.run(seconds);
        self.all[p].seat.keys &= !key;
    }

    // Everybody has come and stands where the server has put him.
    fn arrive(&mut self) -> bool {
        let there = self.until(40.0, &|s| (0..s.all.len()).all(|p| s.all[p].seat.session.stage == Stage::Here && s.led(p).placed));
        self.run(3.0);
        there
    }

    fn place(&self, p: usize) -> Option<u8> {
        self.led(p).convoy.mine.map(|m| m.place)
    }

    fn says(&self, p: usize) -> Vec<&'static str> {
        self.all[p].seat.game.ride_prompts().iter().map(|w| w.1).collect()
    }

    // The boat that `p` sits in, as its own game draws it: where, how high and which way.
    fn boat(&self, p: usize) -> Option<(f64, f64, f64)> {
        let g = &self.all[p].seat.game;
        g.boats.as_ref().and_then(|b| b.driven.map(|d| (d.state.x, d.state.y, d.pose.z)))
    }

    // How fast the one at the wheel or the oars goes ahead, game units a second.
    fn speed(&self, p: usize) -> f64 {
        self.led(p).ride.map_or(0.0, |r| (fleet::rolls(&r).speed as f64 - 32768.0) / 8.0)
    }

    // The key against the way she makes until she is slow enough to get off.
    fn stops(&mut self, p: usize) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(60.0);
        while Instant::now() < end && self.speed(p).abs() >= 30.0 {
            let key = if self.speed(p) > 0.0 { KEY_DOWN } else { KEY_UP };
            self.press(p, key, 0.2);
        }
        self.run(1.0);
        self.speed(p).abs() < 60.0
    }

    fn swims(&self, p: usize) -> bool {
        let g = &self.all[p].seat.game;
        !g.boating() && self.led(p).placed && g.ch.swimming
    }

    fn judged(&self, check: &mut Check, p: usize, least: u32, what: &str) {
        let led = self.led(p);
        let ok = led.checked >= least && led.off_wheel <= self.all[p].let_go;
        check.timed(ok, &format!("{}: {} Rides of the server's held against the game's own, {} were others, {} corrections in all ({} after the server let inputs go), the worst of {:.2} units", what, led.checked, led.off_wheel, led.corrected, self.all[p].let_go, led.worst));
    }
}

// The rowing boat: two get in from the beach, one rows out and gets out, the other takes the oars with R, and gets out too.
fn rowing(check: &mut Check, s: &mut Live) {
    check.line(s.arrive(), "two games come, beside a rowing boat");
    check.line(s.says(0) == ["Row"], &format!("F would row: {:?}", s.says(0)));
    for p in 0..2 {
        s.press(p, KEY_F, 0.1);
        s.run(1.5);
    }
    check.line(s.place(0) == Some(0) && s.place(1) == Some(1) && s.all[0].seat.game.boating() && s.all[1].seat.game.ch.seated(), &format!("F gets both in, the first at the oars: {:?} {:?}", s.place(0), s.place(1)));
    let id = s.led(0).convoy.mine.map_or(0, |m| m.id);
    let from = s.boat(0).unwrap_or_default();
    s.all[0].seat.keys = KEY_DOWN;
    let out = s.until(60.0, &|s| s.boat(0).map_or(false, |b| (b.0 - from.0).hypot(b.1 - from.1) > 8.0 * METRE && s.all[0].seat.game.world.water_over(b.0, b.1) > 2.0 * SWIM_IN));
    let (a, b) = (s.boat(0).unwrap_or_default(), s.boat(1).unwrap_or_default());
    let apart = (a.0 - b.0).hypot(a.1 - b.1);
    check.line(out && apart < 150.0, &format!("the rower takes it out, {:.0} m, and the other goes along: {:.0} units behind in his game, which is told", (a.0 - from.0).hypot(a.1 - from.1) / METRE, apart));
    s.all[0].seat.keys = 0;
    let slow = s.stops(0);
    s.judged(check, 0, 100, "the rower");
    s.press(0, KEY_F, 0.1);
    s.run(2.5);
    check.line(slow && s.place(0).is_none() && s.swims(0), "F gets the rower out, and he swims");
    // and back in from the water, and out again
    check.line(s.says(0) == ["Row"], &format!("who swims beside it is offered it: {:?}", s.says(0)));
    s.press(0, KEY_F, 0.1);
    s.run(1.5);
    check.line(s.place(0) == Some(0) && s.all[0].seat.game.ch.seated(), &format!("and F gets him back in from the water, to the oars that are free: {:?}", s.place(0)));
    s.press(0, KEY_F, 0.1);
    s.run(2.5);
    check.line(s.place(0).is_none() && s.swims(0), "and out again");
    check.line(s.says(1).contains(&"Take the oars"), &format!("the other is offered the oars: {:?}", s.says(1)));
    s.press(1, KEY_R, 0.2);
    s.run(1.5);
    check.line(s.place(1) == Some(0) && s.led(1).ride.is_some(), "R takes them");
    let was = s.boat(1).unwrap_or_default();
    s.press(1, KEY_UP, 6.0);
    let at = s.boat(1).unwrap_or_default();
    check.line((at.0 - was.0).hypot(at.1 - was.1) > 2.0 * METRE, &format!("and rows: {:.0} m", (at.0 - was.0).hypot(at.1 - was.1) / METRE));
    let slow = s.stops(1);
    s.judged(check, 1, 100, "the one who took the oars");
    s.press(1, KEY_F, 0.1);
    let lies = s.until(30.0, &|s| s.led(0).convoy.stand(id).map_or(false, |t| t.how == STANDS));
    s.run(2.0);
    let none = (0..2).all(|p| s.boat(p).is_none());
    check.line(slow && lies && none && s.swims(1), "F gets him out too: he swims, and the boat lies there");
    let shown = |s: &Live, p: usize| s.all[p].seat.game.boats.as_ref().map_or(0, |b| b.shown(&s.all[p].seat.game.world, s.all[p].seat.game.seconds).iter().filter(|a| a.id == id).count());
    check.line(shown(s, 0) == 1 && shown(s, 1) == 1, &format!("each game draws it there once: {} and {}", shown(s, 0), shown(s, 1)));
}

// The ferry: two get aboard on her deck, take her off the landing and stop her; the one at the rail gets off into the water, and the last one
// off stands on her deck and walks there.
fn ferry(check: &mut Check, s: &mut Live) {
    check.line(s.arrive(), "two games come, on the ferry's deck");
    let deck = s.led(0).feet.place()[2];
    let up = |s: &Live, p: usize| s.led(p).feet.place()[2] > WATER_Y + 25.0 && !s.all[p].seat.game.ch.swimming;
    check.line(up(s, 0) && up(s, 1), &format!("and stand on it, {:.0} units over the sea", deck - WATER_Y));
    check.line(s.says(0) == ["Take the wheel"], &format!("F would take her wheel: {:?}", s.says(0)));
    for p in 0..2 {
        s.press(p, KEY_F, 0.1);
        s.run(1.5);
    }
    check.line(s.place(0) == Some(0) && s.place(1) == Some(1), &format!("F gets both aboard: {:?} {:?}", s.place(0), s.place(1)));
    let from = s.boat(0).unwrap_or_default();
    s.press(0, KEY_DOWN, 10.0);
    s.run(0.5);
    let at = s.boat(0).unwrap_or_default();
    let went = (at.0 - from.0).hypot(at.1 - from.1) / METRE;
    let ch = &s.all[1].seat.game.ch;
    let theirs = s.boat(1).unwrap_or_default();
    let (stands, rail) = (!ch.seated(), (ch.x - theirs.0).hypot(ch.y - theirs.1));
    check.line(went > 5.0 && stands && rail > 50.0 && rail < 300.0, &format!("she leaves her landing, {:.0} m, and who is at the rail stands there and goes with her, {:.0} units from her middle", went, rail));
    let slow = s.stops(0);
    s.judged(check, 0, 200, "the one at the wheel");
    s.press(1, KEY_F, 0.1);
    s.run(2.5);
    check.line(slow && s.place(1).is_none() && s.swims(1), "F gets the one at the rail off while the other is aboard: he swims");
    let before = s.led(0).corrected;
    s.press(0, KEY_F, 0.1);
    s.run(3.0);
    check.line(s.place(0).is_none() && up(s, 0), &format!("the last one off stands on her deck, {:.0} units over the sea", s.led(0).feet.place()[2] - WATER_Y));
    check.timed(s.led(0).corrected == before, &format!("and getting off there corrects nothing: {} corrections, the worst of {:.2} units", s.led(0).corrected - before, s.led(0).worst));
    let (was, wrong) = (s.led(0).feet.place(), s.led(0).corrected);
    s.press(0, KEY_UP, 1.0);
    s.run(0.8);
    let now = s.led(0).feet.place();
    let went = (now[0] - was[0]).hypot(now[1] - was[1]);
    check.timed(went > 15.0 && s.led(0).corrected == wrong && up(s, 0), &format!("and walks on it: {:.0} units, {} corrections", went, s.led(0).corrected - wrong));
}

pub fn run(stamp: u32, url: &str, word: &str, kept: &str, part: &str) {
    let mut check = Check::new();
    let keys: Vec<Vec<u8>> = players(kept).into_iter().map(|p| p.0).collect();
    // (crews.rs's: the rower and who sits astern, the one at the ferry's wheel and who is at her rail)
    let mine = if part == "row" { &keys[0..2] } else { &keys[4..6] };
    let mut s = Live::new(url, word, stamp, mine);
    if part == "row" {
        rowing(&mut check, &mut s);
    } else {
        ferry(&mut check, &mut s);
    }
    check.line(s.wrong == 0, &format!("{} messages not understood", s.wrong));
    check.end();
}
