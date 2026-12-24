// Looks at a server from outside, for a list of them: who is there, may one come in, and how far away is it. Asked again and again as long as somebody
// looks at the list, each time on a line of its own that is dropped at the answer: the server lets go of a line that has said no hello within some
// seconds, and it need not hold idle ones for lists. Dropping the probe hardly waits (fangnet), also while the line still opens.

use fangnet::{Socket, State};
use std::time::Instant;
use wire_rs::ask::{self, Ask};
use wire_rs::tell::{self, Tell};

use crate::PROTOCOL;

const EVERY: f32 = 5.0; // seconds from an answer to the next question
const AGAIN: f32 = 6.0; // ... and from a failure to the next try
const PATIENCE: f32 = 8.0; // seconds without an answer: nobody is there
const MISSES: u32 = 2; // failures in a row that it takes to unsay an answer: one lost line says nothing

// Whether this is an address that a line can be opened to.
pub fn is_address(url: &str) -> bool {
    fangnet::is_url(url)
}

// What hangs outside a server
#[derive(Clone, PartialEq)]
pub struct Sign {
    pub title: String,
    pub players: u8,
    pub most: u8,
    pub asks: bool,    // for a password
    pub options: u16,  // with the mode that is played there (survival's mode.rs, from_options)
    pub ours: bool,    // it is of this game's version (its world may still differ; that shows when one joins)
    pub delay: f32,    // milliseconds there and back, the shortest of the last few: what the frames add is mostly gone then
}

#[derive(Clone, PartialEq)]
pub enum Found {
    Looking,
    There(Sign),
    Other,           // somebody is there who does not know the question: a server from before it
    Nobody(String),  // and why, in a few words
}

pub struct Probe {
    pub url: String,
    pub found: Found,
    socket: Option<Socket>,
    asked: Option<Instant>,
    misses: u32, // failures since the last answer
    delays: Vec<f32>,
    pause: f32, // seconds until something is to be done
    waits: f32, // seconds that the line has been waited for, or the answer
}

impl Probe {
    pub fn new(url: &str) -> Probe {
        Probe { url: url.to_string(), found: Found::Looking, socket: None, asked: None, misses: 0, delays: Vec::new(), pause: 0.0, waits: 0.0 }
    }

    fn fail(&mut self, why: String) {
        let answered = match self.found {
            Found::There(_) => true,
            _ => false,
        };
        let asked = self.asked.is_some();
        self.socket = None;
        self.asked = None;
        self.pause = AGAIN;
        self.waits = 0.0;
        self.misses += 1;
        if answered && self.misses < MISSES {
            return;
        }
        // (one that never answered, and closes at the question: somebody is there who does not know it)
        self.found = if asked && !answered { Found::Other } else { Found::Nobody(why) };
        self.delays.clear();
    }

    // Once a frame.
    pub fn frame(&mut self, dt: f32) {
        self.pause -= dt;
        if self.socket.is_none() {
            if self.pause > 0.0 {
                return;
            }
            match Socket::open(&self.url) {
                Ok(s) => self.socket = Some(s),
                Err(e) => return self.fail(e),
            }
            self.waits = 0.0;
        }
        let mut why = None;
        let mut answered = false;
        if let Some(s) = self.socket.as_mut() {
            let state = s.state();
            while let Some(m) = s.next() {
                let ms = match self.asked {
                    Some(t) => t.elapsed().as_secs_f32() * 1000.0,
                    None => 0.0,
                };
                match tell::read(&m) {
                    Some(Tell::Here { protocol, players, most, options, title, .. }) => {
                        answered = true;
                        self.asked = None;
                        self.pause = EVERY;
                        self.waits = 0.0;
                        self.misses = 0;
                        if self.delays.len() >= 5 {
                            self.delays.remove(0);
                        }
                        self.delays.push(ms);
                        let delay = self.delays.iter().fold(ms, |a, b| a.min(*b));
                        self.found = Found::There(Sign { title: String::from_utf8_lossy(&title).into_owned(), players: players, most: most, asks: options & 1 != 0, options: options, ours: protocol == PROTOCOL, delay: delay });
                    }
                    _ => why = Some(String::from("it says something else")),
                }
                if answered {
                    break;
                }
            }
            if answered {
                why = None;
            } else if state == State::Closed && why.is_none() {
                why = Some(s.why());
            } else if state == State::Open && self.asked.is_none() && self.pause <= 0.0 {
                s.send(&ask::write(&Ask::Who));
                self.asked = Some(Instant::now());
            } else if state == State::Opening || self.asked.is_some() {
                self.waits += dt;
                if self.waits > PATIENCE {
                    why = Some(String::from("no answer"));
                }
            }
        }
        if answered {
            self.socket = None;
        } else if let Some(w) = why {
            self.fail(w);
        }
    }
}
