// The line of a session to the server: opens it, carries the messages, and opens another when it breaks, as the same player.

use fangnet::{Socket, State};
use worldlib::character::Character;
use worldlib::led::Led;
use worldlib::world::World;

use crate::clock::Clock;
use crate::{Session, Stage};

const SILENT_MOST: f32 = 10.0; // seconds without a word from the server, which speaks 15 times a second: the line is dead
const AGAIN_FIRST: f32 = 0.5; // seconds until the next try, twice as long after each that failed,
const AGAIN_MOST: f32 = 15.0; // but no longer than this

pub struct Line {
    url: String,
    socket: Option<Socket>,
    clock: Clock,
    dt: f32, // what this frame counts for, seconds
    again: f32, // seconds until the next try
    pause: f32, // ... and how long after the one that comes next
    pub tries: u32, // since the server was last heard
    pub trouble: String, // why the last one ended
}

impl Line {
    pub fn new(url: &str) -> Line {
        Line { url: url.to_string(), socket: None, clock: Clock::new(), dt: 0.0, again: 0.0, pause: AGAIN_FIRST, tries: 0, trouble: String::new() }
    }

    fn end(&mut self, why: String, session: &mut Session, led: &mut Led) {
        self.socket = None;
        self.trouble = why;
        self.again = self.pause;
        self.pause = (self.pause * 2.0).min(AGAIN_MOST);
        session.lost(led);
    }

    // Once a frame, before the own figure goes: what has come.
    pub fn hear(&mut self, session: &mut Session, led: &mut Led, world: &mut World, body: &mut Character, dt: f32) {
        self.dt = self.clock.frame(dt);
        led.rate = if dt > 0.0 { self.dt / dt } else { 1.0 };
        if let Stage::Refused(_) = session.stage {
            self.socket = None;
            return;
        }
        if self.socket.is_none() {
            self.again -= dt;
            if self.again > 0.0 {
                return;
            }
            self.tries += 1;
            match Socket::open(&self.url) {
                Ok(s) => self.socket = Some(s),
                Err(e) => return self.end(e, session, led),
            }
            session.silent = 0.0;
        }
        let mut why = None;
        if let Some(s) = self.socket.as_mut() {
            let state = s.state();
            if state == State::Open && session.stage == Stage::Away {
                session.greet();
            }
            while let Some(m) = s.next() {
                if !session.hear(&m, led, world, body) {
                    why = Some(String::from("The server said something this game does not understand."));
                    break;
                }
                self.tries = 0;
                self.pause = AGAIN_FIRST;
            }
            if state == State::Closed && why.is_none() {
                why = Some(s.why());
            } else if session.silent > SILENT_MOST {
                why = Some(String::from("The server does not answer."));
            }
        }
        if let Some(w) = why {
            self.end(w, session, led);
        }
    }

    // ... and after it: what is to be said.
    pub fn say(&mut self, session: &mut Session, led: &mut Led) {
        session.advance(led, self.dt);
        let out = session.post();
        if let Some(s) = self.socket.as_mut() {
            for m in out.iter() {
                s.send(m);
            }
        }
    }
}
