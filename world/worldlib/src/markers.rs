// markers - the places a player has marked on the map (M). They are set, named and taken away on the map (worldvk's map.rs); `tp marker NAME` in the
// console goes to one. A marker belongs to the world it was set in: a seed and an island, whose places mean nothing in another.
//
// As text a line each: SEED ISLAND X Y NAME (worldvk keeps them in fang-markers.txt, and a tape has them in its head).

use crate::game::seed_name;
use crate::world::World;

pub const MOST: usize = 60; // in one world
pub const LONGEST: usize = 20; // letters of a name

pub struct Marker {
    pub world: String,
    pub x: f64,
    pub y: f64,
    pub name: String,
}

pub struct Markers {
    pub list: Vec<Marker>,
    pub changed: bool, // since they were written down
}

// What `find` came to.
pub enum Found {
    One(usize),
    Several,
    Nothing,
}

pub fn world_of(world: &World) -> String {
    format!("{} {}", seed_name(world.seed_idx), world.island)
}

// A name as it is kept: what the font has, single spaces.
fn clean(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            if c.is_ascii_graphic() {
                out.push(c);
            }
        }
    }
    out.chars().take(LONGEST).collect::<String>().trim().to_string()
}

impl Markers {
    pub fn new() -> Markers {
        Markers { list: Vec::new(), changed: false }
    }

    // The places in `list` of a world's markers, in the order they were set.
    pub fn here(&self, world: &str) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for i in 0..self.list.len() {
            if self.list[i].world == world {
                out.push(i);
            }
        }
        out
    }

    // A marker of this name other than number `but`.
    fn taken(&self, world: &str, name: &str, but: usize) -> bool {
        for i in 0..self.list.len() {
            if i != but && self.list[i].world == world && self.list[i].name.eq_ignore_ascii_case(name) {
                return true;
            }
        }
        false
    }

    // A new one, called by the first number that is free. False: there are too many.
    pub fn add(&mut self, world: &str, x: f64, y: f64) -> bool {
        if self.here(world).len() >= MOST {
            return false;
        }
        let mut n = 1;
        while self.taken(world, &format!("{}", n), usize::MAX) {
            n += 1;
        }
        self.list.push(Marker { world: world.to_string(), x: x.round(), y: y.round(), name: format!("{}", n) });
        self.changed = true;
        true
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.list.len() {
            self.list.remove(i);
            self.changed = true;
        }
    }

    // Nothing for a name keeps the one it has; one that another marker has gets a number after it.
    pub fn rename(&mut self, i: usize, name: &str) {
        let name = clean(name);
        if name.is_empty() || i >= self.list.len() {
            return;
        }
        let world = self.list[i].world.clone();
        let mut free = name.clone();
        let mut n = 2;
        while self.taken(&world, &free, i) {
            let tail = format!(" {}", n);
            free = name.chars().take(LONGEST - tail.len()).collect::<String>();
            free.push_str(&tail);
            n += 1;
        }
        self.list[i].name = free;
        self.changed = true;
    }

    // The marker somebody means: its name, else the only one whose name begins so, else the only one that has it anywhere. Capitals do not count,
    // and dashes or quotes round the name are not of it. Without a name: the only marker there is.
    pub fn find(&self, world: &str, name: &str) -> Found {
        let here = self.here(world);
        let mut want = clean(name).to_ascii_lowercase();
        for pass in 0..4 {
            let mut hits: Vec<usize> = Vec::new();
            for i in here.iter() {
                let has = self.list[*i].name.to_ascii_lowercase();
                // as it was typed first, then without what is round it
                if (pass < 2 && has == want) || (pass == 2 && has.starts_with(&want)) || (pass == 3 && has.contains(&want)) {
                    hits.push(*i);
                }
            }
            if hits.len() == 1 {
                return Found::One(hits[0]);
            }
            if hits.len() > 1 && pass == 3 {
                return Found::Several;
            }
            if pass == 0 {
                want = want.trim_matches(|c: char| c == '-' || c == '"' || c == '\'').trim().to_string();
            }
        }
        Found::Nothing
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for m in self.list.iter() {
            out.push_str(&format!("{} {} {} {}\n", m.world, m.x as i64, m.y as i64, m.name));
        }
        out
    }

    // Adds what a text has; a line that is none of these is passed over.
    pub fn read(&mut self, text: &str) {
        for line in text.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            if w.len() < 5 || w[0].starts_with('#') {
                continue;
            }
            let world = format!("{} {}", w[0], w[1]);
            let name = clean(&w[4..].join(" "));
            if let (Ok(x), Ok(y)) = (w[2].parse::<i64>(), w[3].parse::<i64>()) {
                let near = x > -100000000 && x < 100000000 && y > -100000000 && y < 100000000;
                if near && !name.is_empty() && !self.taken(&world, &name, usize::MAX) && self.here(&world).len() < MOST {
                    self.list.push(Marker { world: world, x: x as f64, y: y as f64, name: name });
                }
            }
        }
    }
}
