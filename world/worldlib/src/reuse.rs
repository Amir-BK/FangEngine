// Worlds that help each other (worldgen::known): after `on`, every world this program makes shares what it works out about its island
// with those made later. For the check programs; the game makes one world at a time and never asks for it.

use std::sync::Mutex;

use worldgen::known::{self, Share};

static SHARED: Mutex<Option<Share>> = Mutex::new(None);

pub fn on() {
    if let Ok(mut s) = SHARED.lock() {
        if s.is_none() {
            *s = Some(known::share());
        }
    }
}

// From now on each world works everything out by itself again.
pub fn off() {
    if let Ok(mut s) = SHARED.lock() {
        *s = None;
    }
}

pub fn share() -> Option<Share> {
    match SHARED.lock() {
        Ok(s) => s.clone(),
        Err(_e) => None,
    }
}
