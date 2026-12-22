// survive_loot - things lying on the ground and (to come) the searching of cupboards and bodies. Rules: survival::loot.
// Owner: the loot slice. This version: what is dropped lies there and E picks it up again.

use fang::batch::Batch;
use fang::color::Color;
use survival::bag::Stack;
use survival::item;
use survival::loot::REACH;

use crate::character::Boom;
use crate::character::Character;
use crate::world::World;
use crate::shapes::prism;
use crate::survive::{EventKind, Step, Survival};

#[derive(Clone, Copy)]
pub struct Ground {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub stack: Stack,
}

pub struct Search {
    pub done: f64, // seconds
    pub need: f64,
}

pub struct Container {
    pub title: &'static str,
    pub items: Vec<Stack>,
}

pub struct Loot {
    pub ground: Vec<Ground>,
    pub search: Option<Search>,       // under way
    pub container: Option<Container>, // open in its window
}

impl Loot {
    pub fn new() -> Loot {
        Loot { ground: Vec::new(), search: None, container: None }
    }
}

impl Survival {
    // The thing on the ground E would pick up.
    fn nearest_thing(&self) -> Option<usize> {
        let mut best = None;
        let mut near = REACH * REACH;
        for i in 0..self.loot.ground.len() {
            let g = self.loot.ground[i];
            let dx = g.x - self.player.x;
            let dy = g.y - self.player.y;
            let d = dx * dx + dy * dy;
            if d <= near && (g.z - self.player.z).abs() < 40.0 {
                near = d;
                best = Some(i);
            }
        }
        best
    }

    pub fn loot_step(&mut self, s: &Step, _world: &mut World, _ch: &mut Character, _boom: &mut Boom) {
        if !s.keys.interact {
            return;
        }
        if let Some(i) = self.nearest_thing() {
            let mut g = self.loot.ground[i];
            let got = self.bag.add(g.stack.item, g.stack.count);
            if got > 0 {
                self.event(EventKind::PickedUp, g.x, g.y, g.z, g.stack.item as f64);
                if got == g.stack.count {
                    self.loot.ground.remove(i);
                } else {
                    g.stack.count -= got;
                    self.loot.ground[i] = g;
                }
            }
        }
    }

    // What E would do here, in words; None if nothing.
    pub fn use_prompt(&self) -> Option<String> {
        let i = self.nearest_thing()?;
        let mut t = "pick up ".to_string();
        t.push_str(item::def(self.loot.ground[i].stack.item).name);
        Some(t)
    }

    // How far the search under way is, 0 to 1.
    pub fn search_progress(&self) -> Option<f64> {
        match &self.loot.search {
            Some(s) => Some((s.done / s.need).min(1.0)),
            None => None,
        }
    }

    pub fn drop_stack(&mut self, stack: Stack, x: f64, y: f64, z: f64) {
        self.loot.ground.push(Ground { x: x, y: y, z: z, stack: stack });
        self.event(EventKind::Dropped, x, y, z, stack.item as f64);
    }

    // Thing `i` of the open container into the bag (as much as goes).
    pub fn take_from_container(&mut self, i: usize) {
        let s = match &self.loot.container {
            Some(c) => {
                if i >= c.items.len() {
                    return;
                }
                c.items[i]
            }
            None => return,
        };
        let got = self.bag.add(s.item, s.count);
        if got == 0 {
            return;
        }
        if let Some(c) = self.loot.container.as_mut() {
            if got == s.count {
                c.items.remove(i);
            } else {
                c.items[i] = Stack { item: s.item, count: s.count - got };
            }
        }
        let (x, y, z) = (self.player.x, self.player.y, self.player.z);
        self.event(EventKind::PickedUp, x, y, z, s.item as f64);
    }

    pub fn take_all(&mut self) {
        let n = match &self.loot.container {
            Some(c) => c.items.len(),
            None => 0,
        };
        let mut i = n;
        while i > 0 {
            i -= 1;
            self.take_from_container(i);
        }
    }

    pub fn close_container(&mut self) {
        self.loot.container = None;
    }

    pub fn loot_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        for i in 0..self.loot.ground.len() {
            let g = self.loot.ground[i];
            prism(out, g.x - ox, g.y - oy, g.z, 7.0, 6.0, 4, true, Color::rgb(214, 190, 120));
        }
    }
}
