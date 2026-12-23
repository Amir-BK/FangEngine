// editor - the edit file changed while playing (docs/design/edits.md, "Editing while playing: the console"): place, remove, what, undo,
// save, edits, help edit. The file's text is the one truth: a command makes, adds or deletes lines and the whole is parsed again, so
// what was done and what is saved cannot differ. The eye and the direction are handed in (Game::view), so no renderer is needed.
// The pointer (pointer.rs) clicks through the same: the crate's own functions here are its way in.

use worldgen::edits::{self, Edits, Place};

use crate::chunk::{surf, LIFT_N, WATER_Y};
use crate::editfile;
use crate::game::{Game, SEEDS};
use crate::things::{sort_near, Chunks, Info, Thing};
use crate::world::World;

const REACH: f64 = 8000.0; // how far a look goes
const MARCH: f64 = 10.0; // the steps in which it looks for the ground
const NEAR: f64 = 60.0; // a look at the ground takes the thing this near
const SEARCH: f64 = 2000.0; // how far the nearest of a kind is named when a removal takes nothing
const METRES: f64 = 0.03; // of a game unit

const HELP: [&str; 8] = [
    "place THING X Y turn D size S paint N    all after THING may be left out, no X Y: where you look",
    "  THING: tree pine/leafy/autumn/cypress/cactus, rock, car sedan/pickup, lamp, mailbox, bin,",
    "  bench, hydrant, sign, shed, table, shrub",
    "remove KIND X Y within R    all may be left out, no KIND: what you look at, all needs within R",
    "  KIND: those and pole washing veg flowers fence hedge path drive paving soil all",
    "what   what you look at          undo   take back the last change",
    "save FILE   write the edits, no FILE: where they came from. save FILE over: over another file",
    "edits   how many edits, how many changes are not saved, which file",
];

// The text before a change, the change's number and what it did.
struct Step {
    lines: Vec<String>,
    id: u32,
    done: String,
}

pub struct Editor {
    lines: Vec<String>, // the file's, comments included; empty until there is a file or an edit
    file: String,       // the one it came from or was last saved to; empty: none
    known: Vec<String>, // the files it has read or written: `save` writes over no other
    past: Vec<Step>,
    saved: Vec<u32>, // the numbers of the changes the file has
    ids: u32,
    pub sealed: bool, // `save` writes no file (a tape is being played: it may be someone else's)
    chunks: Chunks, // the listings, kept from one command to the next
}

const NOTHING: u8 = 255; // as the kind a look wants: no thing, only the ground and the houses

// What a look meets: a thing, and where the ray ends on the ground or a house.
pub(crate) struct Seen {
    pub(crate) thing: Option<Thing>,
    pub(crate) point: Option<[f64; 3]>,
    house: bool,
}

fn text_of(lines: &[String]) -> String {
    let mut s = String::new();
    for i in 0..lines.len() {
        s.push_str(&lines[i]);
        s.push('\n');
    }
    s
}

fn parsed(lines: &[String]) -> Result<Edits, String> {
    if lines.len() == 0 {
        return Ok(Edits::none());
    }
    editfile::parse(&text_of(lines)).map_err(|errors| errors[0].clone())
}

fn towns(organic: bool) -> &'static str {
    if organic {
        "organic"
    } else {
        "grid"
    }
}

// The `world` line of the world shown.
fn world_line(game: &Game) -> String {
    format!("world {} {}", SEEDS[game.world.seed_idx], towns(game.world.organic))
}

// What is wrong with a line by itself, without the number it would have.
pub(crate) fn probe(game: &Game, line: &str) -> Result<Edits, String> {
    let text = format!("{}\n{}\n", world_line(game), line);
    editfile::parse(&text).map_err(|errors| match errors[0].find(": ") {
        Some(i) => String::from(&errors[0][(i + 2)..]),
        None => errors[0].clone(),
    })
}

// A kind that is not drawn is not touched.
pub(crate) fn refused(game: &Game, kind: u8) -> Result<(), String> {
    // (a look does not find a house, and only the chunks a change can reach are built again, which is not yet said for one)
    if kind == edits::HOUSE {
        return Err(String::from("a house cannot be removed from here yet: write the line into the edit file"));
    }
    if kind == edits::CAR && game.cars.is_none() {
        return Err(String::from("there are no cars here: start with FANG_CARS=1"));
    }
    if kind != edits::CAR && kind != edits::TREE && kind != edits::ROCK && kind != edits::ALL && !game.world.is_rich() {
        return Err(format!("no {} without the richer look: start with FANG_VK_LOOK=1", edits::KINDS[kind as usize]));
    }
    Ok(())
}

// Is a listed thing there to be seen? Not the kinds that are not drawn, nor a car the player took.
fn shown(game: &Game, t: &Thing) -> bool {
    if t.kind == edits::CAR {
        match &game.cars {
            Some(c) => !c.took(&game.world, t.cx, t.cy, t.n),
            None => false,
        }
    } else {
        t.kind == edits::TREE || t.kind == edits::ROCK || game.world.is_rich()
    }
}

// The line of `e` that placed a thing, if a line did.
fn placed_by(e: &Edits, t: &Thing) -> Option<u32> {
    let mut line = None;
    for i in 0..e.places.len() {
        let p = e.places[i];
        if p.kind == t.kind && p.x == t.x && p.y == t.y {
            line = Some(p.line);
        }
    }
    line
}

// The shown things of `kind` within r of (x, y): the seed's, and the lines of the placed ones.
fn split(game: &mut Game, chunks: &mut Chunks, e: &Edits, kind: u8, x: f64, y: f64, r: f64) -> (usize, Vec<u32>) {
    let list = chunks.within(&mut game.world, kind, x, y, r);
    let mut seed = 0;
    let mut lines: Vec<u32> = Vec::new();
    for i in 0..list.len() {
        let t = list[i].1;
        if !shown(game, &t) {
            continue;
        }
        match placed_by(e, &t) {
            Some(l) => {
                if !lines.contains(&l) {
                    lines.push(l);
                }
            }
            None => seed += 1,
        }
    }
    (seed, lines)
}

// The nearest shown thing of `kind` to (x, y), as the end of a refusal.
fn nearest(game: &mut Game, chunks: &mut Chunks, kind: u8, x: f64, y: f64) -> String {
    let name = if kind == edits::ALL { "thing" } else { edits::KINDS[kind as usize] };
    let mut r = SEARCH * 0.25;
    while r <= SEARCH {
        let mut list = chunks.within(&mut game.world, kind, x, y, r);
        sort_near(&mut list);
        for i in 0..list.len() {
            let (d, t) = list[i];
            if shown(game, &t) {
                return format!("the nearest {}: {} {}, {} m from there", edits::KINDS[t.kind as usize], t.x.round(), t.y.round(), (d * METRES).round());
            }
        }
        r *= 4.0;
    }
    format!("no {} within {} m", name, (SEARCH * METRES).round())
}

// The height of what is drawn to stand on in a listed chunk, or of the water.
fn height(c: &Info, x: f64, y: f64) -> f64 {
    let lx = x - (c.cx as f64) * 1000.0;
    let ly = y - (c.cy as f64) * 1000.0;
    let mut h = surf(&c.hn, lx, ly);
    if c.lift.len() == LIFT_N * LIFT_N {
        let n = LIFT_N as f64;
        let xi = ((lx * n / 1000.0) as usize).min(LIFT_N - 1);
        let yi = ((ly * n / 1000.0) as usize).min(LIFT_N - 1);
        h += c.lift[yi * LIFT_N + xi] as f64;
    }
    h.max(WATER_Y)
}

fn at(eye: [f64; 3], dir: [f64; 3], t: f64) -> [f64; 3] {
    [eye[0] + dir[0] * t, eye[1] + dir[1] * t, eye[2] + dir[2] * t]
}

// None: the chunk's listing may not be built yet (Chunks::allow).
fn under(w: &mut World, chunks: &mut Chunks, p: [f64; 3]) -> Option<bool> {
    let i = chunks.try_get(w, edits::chunk_of(p[0]), edits::chunk_of(p[1]))?;
    Some(p[2] <= height(&chunks.list[i], p[0], p[1]))
}

// How far along the ray it enters a thing's cylinder.
fn enters(t: &Thing, eye: [f64; 3], dir: [f64; 3], reach: f64) -> Option<f64> {
    let px = eye[0] - t.x;
    let py = eye[1] - t.y;
    let a = dir[0] * dir[0] + dir[1] * dir[1];
    let c = px * px + py * py - t.r * t.r;
    let mut near = 0.0f64;
    let mut far = reach;
    if a < 1.0e-12 {
        if c > 0.0 {
            return None;
        }
    } else {
        let b = px * dir[0] + py * dir[1];
        let disc = b * b - a * c;
        if disc <= 0.0 {
            return None;
        }
        near = near.max((-b - disc.sqrt()) / a);
        far = far.min((-b + disc.sqrt()) / a);
    }
    if dir[2].abs() < 1.0e-12 {
        if eye[2] < t.z0 || eye[2] > t.top {
            return None;
        }
    } else {
        let lo = (t.z0 - eye[2]) / dir[2];
        let hi = (t.top - eye[2]) / dir[2];
        near = near.max(lo.min(hi));
        far = far.min(lo.max(hi));
    }
    if near <= far {
        Some(near)
    } else {
        None
    }
}

// The ray through the middle of the view: the first thing of `kind` (None: any that has a name) before the ground and the houses, else
// the one nearest to where it meets the ground.
fn look(game: &mut Game, chunks: &mut Chunks, kind: Option<u8>, eye: [f64; 3], dir: [f64; 3], reach: f64) -> Option<Seen> {
    let wanted = |k: u8| match kind {
        Some(v) => v == k,
        None => k != edits::BUSH,
    };
    let mut ground = reach;
    let mut t = 0.0;
    while t < reach {
        if under(&mut game.world, chunks, at(eye, dir, t + MARCH))? {
            let mut lo = t;
            let mut hi = t + MARCH;
            for _i in 0..8 {
                let mid = (lo + hi) * 0.5;
                if under(&mut game.world, chunks, at(eye, dir, mid))? {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            ground = hi;
            break;
        }
        t += MARCH;
    }
    // the chunks along the way, and beside it for what reaches over
    let mut along: Vec<usize> = Vec::new();
    let mut s = 0.0;
    loop {
        let p = at(eye, dir, s);
        for k in 0..9 {
            let x = p[0] + ((k % 3) as f64 - 1.0) * 200.0;
            let y = p[1] + ((k / 3) as f64 - 1.0) * 200.0;
            let i = chunks.try_get(&mut game.world, edits::chunk_of(x), edits::chunk_of(y))?;
            if !along.contains(&i) {
                along.push(i);
            }
        }
        if s >= ground {
            break;
        }
        s = (s + 200.0).min(ground);
    }
    let mut house = reach;
    let end = at(eye, dir, reach);
    let line = [end[0] - eye[0], end[1] - eye[1], end[2] - eye[2]];
    for i in 0..along.len() {
        let c = &chunks.list[along[i]];
        for k in 0..c.houses.len() {
            let o = &c.houses[k];
            // an open house hides with its roof here, with its walls below
            let roof_only = game.world.houses && game.world.opened(o);
            let f = crate::collide::sight_enter(o, eye, line, roof_only);
            if f > 0.0 && f <= 1.0 {
                house = house.min(f * reach);
            }
        }
        if game.world.houses {
            if let Some(j) = game.world.get(c.cx, c.cy) {
                let open = &game.world.slots[j].open;
                for k in 0..open.len() {
                    if open[k].spec.civic == crate::sites::SHED {
                        continue; // itself a thing to aim at
                    }
                    let f = open[k].sight(eye, end);
                    if f < 1.0 {
                        house = house.min(f * reach);
                    }
                }
            }
        }
    }
    let stop = ground.min(house);
    let mut best: Option<(f64, Thing)> = None;
    for i in 0..along.len() {
        let list = &chunks.list[along[i]].things;
        for k in 0..list.len() {
            let thing = list[k];
            if !wanted(thing.kind) || !shown(game, &thing) {
                continue;
            }
            if let Some(d) = enters(&thing, eye, dir, reach) {
                if d <= stop + 1.0 && (best.is_none() || d < best.unwrap().0) {
                    best = Some((d, thing));
                }
            }
        }
    }
    let point = if stop < reach { Some(at(eye, dir, stop)) } else { None };
    let mut thing = best.map(|b| b.1);
    if thing.is_none() && ground < house && kind != Some(NOTHING) {
        let p = at(eye, dir, ground);
        for cy in edits::chunk_of(p[1] - NEAR)..(edits::chunk_of(p[1] + NEAR) + 1) {
            for cx in edits::chunk_of(p[0] - NEAR)..(edits::chunk_of(p[0] + NEAR) + 1) {
                chunks.try_get(&mut game.world, cx, cy)?;
            }
        }
        let mut list = chunks.within(&mut game.world, edits::ALL, p[0], p[1], NEAR);
        sort_near(&mut list);
        for i in 0..list.len() {
            let t = list[i].1;
            if wanted(t.kind) && shown(game, &t) {
                thing = Some(t);
                break;
            }
        }
    }
    Some(Seen { thing: thing, point: point, house: house < ground })
}

// A command's look: as far as typing reaches, and it builds what it needs.
fn look_now(game: &mut Game, chunks: &mut Chunks, kind: Option<u8>, eye: [f64; 3], dir: [f64; 3]) -> Seen {
    chunks.allow = u32::MAX;
    match look(game, chunks, kind, eye, dir, REACH) {
        Some(s) => s,
        None => Seen { thing: None, point: None, house: false },
    }
}

// How far from a wall a thing of a kind is put.
fn clearance(kind: u8) -> f64 {
    match kind {
        edits::CAR => 75.0,
        edits::SHED => 60.0,
        edits::TREE | edits::ROCK => 40.0,
        _ => 30.0,
    }
}

// Is a place inside a house of the listed chunks round it, or nearer to its walls than `gap`? (Only round it: what else happens to
// be listed must not change the answer.)
fn at_house(chunks: &Chunks, x: f64, y: f64, gap: f64) -> bool {
    for i in 0..chunks.list.len() {
        if (chunks.list[i].cx - edits::chunk_of(x)).abs() > 1 || (chunks.list[i].cy - edits::chunk_of(y)).abs() > 1 {
            continue;
        }
        for o in chunks.list[i].houses.iter() {
            let dx = x - o.x;
            let dy = y - o.y;
            if (dx * o.ux + dy * o.uy).abs() < o.hu + gap && (dy * o.ux - dx * o.uy).abs() < o.hv + gap {
                return true;
            }
        }
    }
    false
}

// A place in front of the house that was looked at at `p`, on the eye's side; None if there is none (straight down, or from indoors).
fn before_house(chunks: &Chunks, p: [f64; 3], eye: [f64; 3], gap: f64) -> Option<(f64, f64)> {
    let dx = eye[0] - p[0];
    let dy = eye[1] - p[1];
    let d = (dx * dx + dy * dy).sqrt();
    let mut s = 0.0;
    while s < d {
        let (x, y) = ((p[0] + dx / d * s).round(), (p[1] + dy / d * s).round());
        if !at_house(chunks, x, y, gap) {
            return Some((x, y));
        }
        s += 5.0;
    }
    None
}

fn sky() -> String {
    String::from("you are looking at the sky")
}

// Where a thing of `kind` would be put by what a look met: on the ground there, or in front of the house looked at.
fn spot(chunks: &Chunks, seen: &Seen, eye: [f64; 3], kind: u8) -> Result<(f64, f64), String> {
    let at = match seen.point {
        Some(v) => v,
        None => return Err(sky()),
    };
    if seen.house {
        return match before_house(chunks, at, eye, clearance(kind)) {
            Some(v) => Ok(v),
            None => Err(String::from("you are looking at a house: no room for it there")),
        };
    }
    Ok((at[0].round(), at[1].round()))
}

// The turn with which a thing at (x, y) faces the eye: whole degrees, 0 to 359.
pub(crate) fn facing(eye: [f64; 3], x: f64, y: f64) -> f64 {
    let d = ((eye[1] - y).atan2(eye[0] - x) * (180.0 / 3.141592653589793)).round();
    if d < 0.0 { d + 360.0 } else { d + 0.0 }
}

// How far a place is from the eye, level, in whole metres.
pub(crate) fn metres_from(eye: [f64; 3], x: f64, y: f64) -> f64 {
    (((x - eye[0]) * (x - eye[0]) + (y - eye[1]) * (y - eye[1])).sqrt() * METRES).round()
}

impl Editor {
    pub fn new() -> Editor {
        Editor { lines: Vec::new(), file: String::new(), known: Vec::new(), past: Vec::new(), saved: Vec::new(), ids: 0, sealed: false, chunks: Chunks::new() }
    }

    // The file the game started with (editfile::from_env): its path and its text, which parses.
    pub fn open(&mut self, path: &str, text: &str) {
        *self = Editor::new();
        for line in text.lines() {
            self.lines.push(String::from(line));
        }
        self.file = String::from(path);
        self.known.push(String::from(path));
    }

    // The kept listings, and dropping them (for the checks: what is kept must not change an answer).
    pub fn listed(&self) -> &Chunks {
        &self.chunks
    }

    pub fn forget(&mut self) {
        self.chunks = Chunks::new();
    }

    // The text as `save` would write it now (empty while there is none).
    pub fn text(&self) -> String {
        text_of(&self.lines)
    }

    // Changes made or taken back since the file was read or written.
    pub fn unsaved(&self) -> usize {
        let mut same = 0;
        while same < self.past.len() && same < self.saved.len() && self.past[same].id == self.saved[same] {
            same += 1;
        }
        self.past.len() - same + self.saved.len() - same
    }

    fn not_saved(&self) -> String {
        let n = self.unsaved();
        format!("{} change{} not saved", n, if n == 1 { "" } else { "s" })
    }

    // Editing is for the world the text is for.
    fn here(&self, game: &Game) -> Result<(), String> {
        if self.lines.len() == 0 {
            return Ok(());
        }
        let e = parsed(&self.lines)?;
        if e.world != SEEDS[game.world.seed_idx] || e.organic != game.world.organic {
            return Err(format!("the edits are for {} {}, this is {} {}: no editing here", e.world, towns(e.organic), SEEDS[game.world.seed_idx], towns(game.world.organic)));
        }
        Ok(())
    }

    // A new text, if it parses; `done` says what it did.
    fn change(&mut self, game: &mut Game, lines: Vec<String>, done: String) -> Result<String, String> {
        let e = parsed(&lines)?;
        let old = std::mem::replace(&mut self.lines, lines);
        self.ids += 1;
        self.past.push(Step { lines: old, id: self.ids, done: done.clone() });
        game.world.change_edits(e);
        Ok(format!("{} ({})", done, self.not_saved()))
    }

    // The text without the lines numbered in `out`, and with `add` at its end; the first edit writes the `world` line before it.
    fn with(&self, game: &Game, out: &[u32], add: Option<&str>) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for i in 0..self.lines.len() {
            if !out.contains(&((i + 1) as u32)) {
                lines.push(self.lines[i].clone());
            }
        }
        if let Some(a) = add {
            if lines.len() == 0 {
                lines.push(world_line(game));
            }
            lines.push(String::from(a));
        }
        lines
    }

    fn line_text(&self, n: u32) -> String {
        String::from(self.lines[(n - 1) as usize].trim())
    }

    fn place(&mut self, game: &mut Game, chunks: &mut Chunks, w: &[&str], eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        self.here(game)?;
        // (rebuilding what is round a new house while playing is not there yet)
        if w.len() > 1 && w[1] == "house" {
            return Err(String::from("a house cannot be placed from here yet: write the line into the edit file"));
        }
        let fixed = if w.len() > 1 && (w[1] == "tree" || w[1] == "car") { 3 } else { 2 };
        let has_xy = w.len() > fixed && w[fixed].parse::<f64>().is_ok();
        // the line, with a place to stand in for the one to be looked up
        let mut words: Vec<&str> = Vec::new();
        for i in 0..w.len() {
            if i == fixed && !has_xy {
                words.push("0");
                words.push("0");
            }
            words.push(w[i]);
        }
        if w.len() == fixed && !has_xy {
            words.push("0");
            words.push("0");
        }
        let line = words.join(" ");
        let p = probe(game, &line)?.places[0];
        refused(game, p.kind)?;
        let (mut x, mut y) = (p.x, p.y);
        if !has_xy {
            let seen = look_now(game, chunks, None, eye, dir);
            let at = spot(chunks, &seen, eye, p.kind)?;
            x = at.0;
            y = at.1;
        }
        let mut out = String::new();
        for i in 0..words.len() {
            if i > 0 {
                out.push(' ');
            }
            if !has_xy && i == fixed {
                out.push_str(&format!("{}", x));
            } else if !has_xy && i == fixed + 1 {
                out.push_str(&format!("{}", y));
            } else {
                out.push_str(words[i]);
            }
        }
        // without `turn`, a thing or a car faces you
        if p.kind != edits::TREE && p.kind != edits::ROCK && !words.contains(&"turn") {
            out.push_str(&format!(" turn {}", facing(eye, x, y)));
        }
        let lines = self.with(game, &[], Some(&out));
        self.change(game, lines, format!("{}: adds 1", out))
    }

    // Takes one thing that was looked at: its `place` line, or a `remove` line that takes it alone if it can.
    fn take(&mut self, game: &mut Game, chunks: &mut Chunks, t: Thing) -> Result<String, String> {
        let e = parsed(&self.lines)?;
        if let Some(n) = placed_by(&e, &t) {
            let done = format!("{}: line taken out", self.line_text(n));
            let lines = self.with(game, &[n], None);
            return self.change(game, lines, done);
        }
        let (x, y) = (t.x.round(), t.y.round());
        let mut line = format!("remove {} {} {}", edits::KINDS[t.kind as usize], x, y);
        let (mut n, _) = split(game, chunks, &e, t.kind, x, y, edits::DEFAULT_WITHIN);
        if n > 1 {
            line.push_str(" within 1");
            n = split(game, chunks, &e, t.kind, x, y, 1.0).0;
        }
        let lines = self.with(game, &[], Some(&line));
        self.change(game, lines, format!("{}: takes {}", line, n))
    }

    fn remove(&mut self, game: &mut Game, chunks: &mut Chunks, w: &[&str], eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        self.here(game)?;
        if w.len() == 1 {
            let seen = look_now(game, chunks, None, eye, dir);
            return self.remove_seen(game, chunks, seen.thing, seen.point);
        }
        let has_xy = w.len() > 2 && w[2].parse::<f64>().is_ok();
        let first = if has_xy { 4 } else { 2 };
        let mut test = format!("remove {}", w[1]);
        if !has_xy {
            test.push_str(" 0 0");
        }
        for i in 2..w.len() {
            test.push(' ');
            test.push_str(w[i]);
        }
        let r = probe(game, &test)?.removals[0];
        refused(game, r.kind)?;
        let within = w.len() > first;
        if r.kind == edits::ALL && !within {
            return Err(String::from("remove all needs within R"));
        }
        let (mut x, mut y) = (r.x, r.y);
        if !has_xy {
            let seen = look_now(game, chunks, if within { None } else { Some(r.kind) }, eye, dir);
            if !within {
                if let Some(t) = seen.thing {
                    return self.take(game, chunks, t);
                }
            }
            let p = match seen.point {
                Some(v) => v,
                None => return Err(sky()),
            };
            if !within {
                return Err(format!("you are looking at no {}; {}", w[1], nearest(game, chunks, r.kind, p[0], p[1])));
            }
            x = p[0].round();
            y = p[1].round();
        }
        let mut line = if has_xy { format!("remove {} {} {}", w[1], w[2], w[3]) } else { format!("remove {} {} {}", w[1], x, y) };
        for i in first..w.len() {
            line.push(' ');
            line.push_str(w[i]);
        }
        let e = parsed(&self.lines)?;
        let (seed, placed) = split(game, chunks, &e, r.kind, x, y, r.r);
        if seed == 0 && placed.len() == 0 {
            return Err(format!("{}: takes nothing, no line added; {}", line, nearest(game, chunks, r.kind, x, y)));
        }
        let done = if placed.len() == 0 {
            format!("{}: takes {}", line, seed)
        } else if seed == 0 {
            format!("{}: takes out {} placing line{}", line, placed.len(), if placed.len() == 1 { "" } else { "s" })
        } else {
            format!("{}: takes {}, and {} placing line{} out", line, seed, placed.len(), if placed.len() == 1 { "" } else { "s" })
        };
        let lines = self.with(game, &placed, if seed > 0 { Some(line.as_str()) } else { None });
        self.change(game, lines, done)
    }

    // `remove` with nothing after it, and the pointer's right button: the thing that a look met.
    fn remove_seen(&mut self, game: &mut Game, chunks: &mut Chunks, thing: Option<Thing>, point: Option<[f64; 3]>) -> Result<String, String> {
        self.here(game)?;
        match thing {
            Some(t) => self.take(game, chunks, t),
            None => match point {
                Some(p) => Err(format!("nothing there to remove; {}", nearest(game, chunks, edits::ALL, p[0], p[1]))),
                None => Err(sky()),
            },
        }
    }

    // The line of the file that placed a thing, and the line's number; None for a thing of the seed, and in another world than the
    // text's (what is here then is the seed's).
    pub(crate) fn placing(&self, game: &Game, t: &Thing) -> Option<(u32, Place)> {
        if self.here(game).is_err() {
            return None;
        }
        let e = parsed(&self.lines).ok()?;
        let n = placed_by(&e, t)?;
        for i in 0..e.places.len() {
            if e.places[i].line == n {
                return Some((n, e.places[i]));
            }
        }
        None
    }

    fn what(&mut self, game: &mut Game, chunks: &mut Chunks, eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        let seen = look_now(game, chunks, None, eye, dir);
        self.tell(game, &seen, eye)
    }

    // What a look met, in words.
    fn tell(&self, game: &Game, seen: &Seen, eye: [f64; 3]) -> Result<String, String> {
        let far = |x: f64, y: f64| metres_from(eye, x, y);
        if let Some(t) = seen.thing {
            let by = self.placing(game, &t).map(|p| p.0);
            let from = match by {
                Some(n) => format!("placed by line {}: {}", n, self.line_text(n)),
                None => String::from("of the seed"),
            };
            return Ok(format!("{} at {} {}, {} m away, {}", edits::KINDS[t.kind as usize], t.x.round(), t.y.round(), far(t.x, t.y), from));
        }
        match seen.point {
            Some(p) => Ok(format!("nothing there: {} at {} {}, {} m away", if seen.house { "a house" } else { "the ground" }, p[0].round(), p[1].round(), far(p[0], p[1]))),
            None => Err(sky()),
        }
    }

    fn undo(&mut self, game: &mut Game) -> Result<String, String> {
        self.here(game)?;
        let step = match self.past.pop() {
            Some(s) => s,
            None => return Err(String::from("nothing to undo")),
        };
        let e = parsed(&step.lines)?;
        self.lines = step.lines;
        game.world.change_edits(e);
        Ok(format!("undone: {} ({})", step.done, self.not_saved()))
    }

    fn save(&mut self, game: &mut Game, w: &[&str]) -> Result<String, String> {
        let over = w.len() == 3 && w[2] == "over";
        if w.len() > 2 && !over {
            return Err(String::from("save [FILE [over]]"));
        }
        if self.sealed {
            return Err(String::from("a tape is being played: nothing is written"));
        }
        let path = if w.len() > 1 { String::from(w[1]) } else { self.file.clone() };
        if path.len() == 0 {
            return Err(String::from("there is no file yet: save FILE"));
        }
        if !over && !self.known.contains(&path) && std::fs::metadata(path.as_str()).is_ok() {
            return Err(format!("{} is there already and was neither read nor written: save {} over", path, path));
        }
        // a text with nothing in it yet still says its world, so that it can be read back
        let text = if self.lines.len() == 0 { format!("{}\n", world_line(game)) } else { text_of(&self.lines) };
        if let Err(e) = std::fs::write(path.as_str(), text.as_str()) {
            return Err(format!("cannot write {}: {}", path, e));
        }
        self.saved.clear();
        for i in 0..self.past.len() {
            self.saved.push(self.past[i].id);
        }
        if !self.known.contains(&path) {
            self.known.push(path.clone());
        }
        self.file = path.clone();
        let e = parsed(&self.lines)?;
        let n = e.removals.len() + e.places.len();
        Ok(format!("saved {} edit{} to {}", n, if n == 1 { "" } else { "s" }, path))
    }

    fn count(&self) -> Result<String, String> {
        let e = parsed(&self.lines)?;
        let file = if self.file.len() == 0 { String::from("no file yet") } else { format!("file {}", self.file) };
        let n = e.removals.len() + e.places.len();
        Ok(format!("{} edit{} ({} remove, {} place lines), {}, {}", n, if n == 1 { "" } else { "s" }, e.removals.len(), e.places.len(), self.not_saved(), file))
    }

    // ---- the pointer's way in (pointer.rs) ----

    // The pointer's look, no farther than `reach`, with the kept listings and at most one more built: None until they are all there.
    // `held`: the kind in the hand. With one no thing is looked for, and the second value is where it would be put, or why it cannot be.
    pub(crate) fn point(&mut self, game: &mut Game, eye: [f64; 3], dir: [f64; 3], reach: f64, held: Option<u8>) -> Option<(Seen, Result<(f64, f64), String>)> {
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.keep(&game.world, eye[0], eye[1]);
        chunks.allow = 1;
        let kind = held.map(|_| NOTHING);
        let out = look(game, &mut chunks, kind, eye, dir, reach).map(|seen| {
            let put = spot(&chunks, &seen, eye, held.unwrap_or(edits::ROCK));
            (seen, put)
        });
        self.chunks = chunks;
        out
    }

    // May the world shown be edited? (The text may be for another.)
    pub(crate) fn may_edit(&self, game: &Game) -> Result<(), String> {
        self.here(game)
    }

    pub(crate) fn click_remove(&mut self, game: &mut Game, thing: Option<Thing>, point: Option<[f64; 3]>) -> Result<String, String> {
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.allow = u32::MAX;
        let said = self.remove_seen(game, &mut chunks, thing, point);
        self.chunks = chunks;
        said
    }

    // A `place` line with its X and Y (and a turn, for what takes one), as typed: nothing is looked for.
    pub(crate) fn click_place(&mut self, game: &mut Game, line: &str) -> Result<String, String> {
        let w: Vec<&str> = line.split_whitespace().collect();
        self.place(game, &mut Chunks::new(), &w, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0])
    }

    // A placed thing put elsewhere: its line is replaced where it stands (a note after it stays), so that one `undo` brings it back.
    pub(crate) fn click_move(&mut self, game: &mut Game, from: Thing, line: &str) -> Result<String, String> {
        self.here(game)?;
        let kind = probe(game, line)?.places[0].kind;
        refused(game, kind)?;
        let n = match placed_by(&parsed(&self.lines)?, &from) {
            Some(n) => n as usize,
            None => return Err(String::from("its line is gone")),
        };
        let mut lines = self.lines.clone();
        let old = lines[n - 1].clone();
        lines[n - 1] = match old.find('#') {
            Some(i) => format!("{} {}", line, &old[i..]),
            None => String::from(line),
        };
        if lines[n - 1] == old {
            return Err(format!("{}: it is there already", line));
        }
        self.change(game, lines, format!("{}: moved from {} {}", line, from.x.round(), from.y.round()))
    }

    pub(crate) fn click_undo(&mut self, game: &mut Game) -> Result<String, String> {
        self.undo(game)
    }

    fn run(&mut self, game: &mut Game, w: &[&str], eye: [f64; 3], dir: [f64; 3]) -> Vec<String> {
        if w[0] == "help" {
            let mut out = Vec::new();
            for i in 0..HELP.len() {
                out.push(String::from(HELP[i]));
            }
            return out;
        }
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.keep(&game.world, eye[0], eye[1]);
        let said = match w[0] {
            "place" => self.place(game, &mut chunks, w, eye, dir),
            "remove" => self.remove(game, &mut chunks, w, eye, dir),
            "what" => self.what(game, &mut chunks, eye, dir),
            "undo" => self.undo(game),
            "save" => self.save(game, w),
            _ => self.count(),
        };
        self.chunks = chunks;
        let said = match said {
            Ok(s) => s,
            Err(s) => s,
        };
        vec![said]
    }
}

// What there is along `dir` (of length 1), in words, and how far it is (level; infinite: the sky). For a report: it has listings of its own,
// since those the editor keeps decide when edit mode's aim is ready, and a report must leave the game as it was.
pub fn glance(game: &mut Game, eye: [f64; 3], dir: [f64; 3]) -> (String, f64) {
    let mut chunks = Chunks::new();
    let seen = look_now(game, &mut chunks, None, eye, dir);
    let far = match (&seen.thing, &seen.point) {
        (Some(t), _) => Some((t.x, t.y)),
        (None, Some(p)) => Some((p[0], p[1])),
        (None, None) => None,
    };
    let editor = std::mem::replace(&mut game.editor, Editor::new());
    let said = match editor.tell(game, &seen, eye) {
        Ok(s) => s.strip_prefix("nothing there: ").unwrap_or(&s).to_string(),
        Err(_) => String::from("the sky"),
    };
    game.editor = editor;
    (said, far.map_or(f64::INFINITY, |p| ((p.0 - eye[0]) * (p.0 - eye[0]) + (p.1 - eye[1]) * (p.1 - eye[1])).sqrt()))
}

// One line of the console. None: not one of the editor's words. `eye` in game units (x east, y south, height), `dir` the way the view
// goes, in the same axes.
pub fn command(game: &mut Game, line: &str, eye: [f64; 3], dir: [f64; 3]) -> Option<Vec<String>> {
    let code = match line.find('#') {
        Some(i) => &line[..i],
        None => line,
    };
    let w: Vec<&str> = code.split_whitespace().collect();
    if w.len() == 0 {
        return None;
    }
    let mine = match w[0] {
        "place" | "remove" | "what" | "undo" | "save" | "edits" => true,
        "help" => w.len() > 1 && w[1] == "edit",
        _ => false,
    };
    if !mine {
        return None;
    }
    let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1.0e-9);
    let dir = [dir[0] / n, dir[1] / n, dir[2] / n];
    let mut editor = std::mem::replace(&mut game.editor, Editor::new());
    let said = editor.run(game, &w, eye, dir);
    game.editor = editor;
    Some(said)
}
