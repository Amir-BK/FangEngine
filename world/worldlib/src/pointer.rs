// pointer - edit mode (docs/design/edits.md, "Edit mode: aim and click"): F2, then one aims with the middle of the view and clicks. Every
// click is a console command under the hood: the same lines, the same answers, the same undo and save (editor.rs). No renderer is
// needed: `keys` takes the mode's clicks and keys out of the input before the game's update and does them, `aim` after it finds what
// the view looks at, and the host draws what they left: a frame round a thing, the ghost of the one in the hand, and the words.
// Furniture in the hand is pointer_rooms.rs's.

use fang::batch::Batch;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_COMMA, KEY_E, KEY_F2, KEY_G, KEY_Q, KEY_R, KEY_Z};
use worldgen::edits::{self, chunk_of, Place};
use worldgen::furnish;
use worldgen::terrain::Ctx;

use crate::carmodel::PAINTS;
use crate::editor::{self, Editor, Footing};
use crate::editor_rooms::INDOORS_ONLY;
use crate::game::Game;
use crate::grove::{self, Grove};
use crate::indoors::Met;
use crate::obstacle::Obstacle;
use crate::pointer_rooms::{self, Furn};
use crate::scatter;
use crate::things::Thing;
use crate::town;
use crate::townprops;

// The keys and buttons that are the mode's and not the game's while it is on (the wheel too).
// (G would take the player to the airfield; the comma goes round a house's storeys)
const MODE_KEYS: u64 = KEY_F2 | KEY_Z | KEY_R | KEY_Q | KEY_E | KEY_G | KEY_COMMA;
const MODE_BUTTONS: u8 = BUTTON_LEFT | BUTTON_RIGHT;
const REACH: f64 = 3000.0; // one wants to see what one clicks at
const TURN: i32 = 15; // degrees: a notch of the wheel, and the steps in which a thing faces you
const SAID_SECONDS: f32 = 4.0;
const STILL: i32 = 4; // pixels a held right button may move and still be a click (Pointer::hold_right)

// The things of the list in the hand, as `place` calls them.
pub const LIST: [&str; 20] = ["tree pine", "tree leafy", "tree autumn", "tree cypress", "tree cactus", "rock", "car sedan", "car pickup", "lamp", "mailbox", "bin", "bench", "hydrant", "sign", "shed", "table", "shrub", "house small", "house medium", "house large"];

#[derive(Clone, Copy)]
struct Hand {
    item: usize, // in LIST
    kind: u8,
    size: f64,
    turn: i32, // what the wheel has added, degrees
    own: Option<f64>, // the turn it stands with (a thing being moved); None: it faces you
    paint: u8,
    storeys: u8, // a house, as the four below
    walls: u8,
    roof: u8,
    shape: u8,
    door: i8,
    moved: Option<Thing>, // the placed thing being moved: its line is replaced when it is put down
}

// The hand with the thing of a line, as the line has it; `own`: its turn is kept.
fn hand_of(item: usize, p: &Place, own: Option<f64>, moved: Option<Thing>) -> Hand {
    Hand { item: item, kind: p.kind, size: p.size, turn: 0, own: own, paint: p.paint as u8, storeys: p.storeys, walls: p.walls, roof: p.roof, shape: p.shape, door: p.door, moved: moved }
}

// How a house in the hand would stand.
fn footing(h: &Hand) -> Option<Footing> {
    if h.kind != edits::HOUSE {
        return None;
    }
    let s = edits::HOUSE_SIZES[house_size(h)];
    let skip = h.moved.map(|t| (t.x, t.y));
    Some(Footing { w: s[0], d: s[1], own: h.own, add: h.turn as f64, step: TURN as f64, skip: skip })
}

// Which of the three sizes: the houses are the list's last.
fn house_size(h: &Hand) -> usize {
    h.item + edits::HOUSE_SIZES.len() - LIST.len()
}

pub struct Pointer {
    pub on: bool,
    pub console: bool,    // set by the host: its console is open
    pub hold_right: bool, // set by the host: its window looks round with the right button held, so a right click counts when let go
    was_on: bool,
    prev_keys: u64,
    prev_buttons: u8,
    muted_keys: u64, // down when the mode changed: they count after they were let go
    muted_buttons: u8,
    right_down: bool,
    right_moved: i32,
    hand: Option<Hand>,
    furn: Option<Furn>, // a piece of furniture in the hand; never with `hand`
    // what the last `aim` found: what a click acts on
    seen: bool,
    thing: Option<Thing>,
    point: Option<[f64; 3]>,
    wall: Option<Obstacle>, // the box of the house aimed at
    met: Option<Met>,       // the piece of furniture aimed at with an empty hand
    line: String,  // with a thing in the hand: the line a click would add, or empty
    why: String,   // why there is none
    label: String, // what is aimed at
    origin: Option<Origin>, // whether the file placed it, kept so that the text is read once and not every frame
    stamp: u32,    // World::edits_stamp and World::epoch as the mode last saw them
    epoch: u32,
    ghost: Batch,        // the thing in the hand where it would stand, in the coordinates of its chunk
    ghost_of: String,    // the line it was built from, with the chunk's build and the world it stands on
    ghost_on: (u32, u32),
    ghost_chunk: (i32, i32),
    shapes: grove::Shapes,
    taller: (i32, i32, u32, f64), // a chunk, the world, and how tall its trees are (scatter::height_scale)
    under: Vec<(i32, i32, u32, u32, Ctx)>, // one context at most: that of the chunk a house's ghost is in, the world and the edits' stamp
    said: String,
    said_left: f32,
    news: Vec<String>, // answers the host has not taken yet (for its log)
}

// Of a thing aimed at, while the edits (World::edits_stamp, World::epoch) are as they were: its place in LIST if the file placed it.
#[derive(Clone, Copy)]
struct Origin {
    stamp: u32,
    epoch: u32,
    kind: u8,
    x: f64,
    y: f64,
    item: Option<usize>,
}

// What a `place` line of the list's thing `i` would be.
fn item(game: &Game, i: usize) -> Option<Place> {
    let e = editor::probe(game, &format!("place {} 0 0", LIST[i])).ok()?;
    Some(e.places[0])
}

fn item_of(game: &Game, p: &Place) -> usize {
    for i in 0..LIST.len() {
        if let Some(q) = item(game, i) {
            if q.kind == p.kind && q.variant == p.variant {
                return i;
            }
        }
    }
    0
}

fn grows(kind: u8) -> bool {
    kind == edits::TREE || kind == edits::ROCK
}

// Before the game's update: the input it and everything after it in the frame are to get.
pub fn keys(game: &mut Game, input: &Input) -> Input {
    let mut p = std::mem::replace(&mut game.pointer, Pointer::new());
    let mut editor = std::mem::replace(&mut game.editor, Editor::new());
    let out = p.take(game, &mut editor, input);
    game.editor = editor;
    game.pointer = p;
    out
}

// After the game's update: what the view (Game::view) looks at.
pub fn aim(game: &mut Game) {
    let mut p = std::mem::replace(&mut game.pointer, Pointer::new());
    let mut editor = std::mem::replace(&mut game.editor, Editor::new());
    p.look(game, &mut editor);
    game.editor = editor;
    game.pointer = p;
}

impl Pointer {
    pub fn new() -> Pointer {
        Pointer { on: false, console: false, hold_right: false, was_on: false, prev_keys: 0, prev_buttons: 0, muted_keys: 0, muted_buttons: 0, right_down: false, right_moved: 0, hand: None, furn: None, seen: false, thing: None, point: None, wall: None, met: None, line: String::new(), why: String::new(), label: String::new(), origin: None, stamp: 0, epoch: 0, ghost: Batch::new(), ghost_of: String::new(), ghost_on: (0, 0), ghost_chunk: (0, 0), shapes: grove::Shapes::new(), taller: (0, 0, u32::MAX, 1.0), under: Vec::new(), said: String::new(), said_left: 0.0, news: Vec::new() }
    }

    // Is the mode at work and to be seen? Not while the console or a window of survival is open, nor on its screen of death.
    pub fn shows(&self, game: &Game) -> bool {
        let covered = match &game.survival {
            Some(s) => s.ui_open() || s.dead,
            None => false,
        };
        self.on && !self.console && !covered
    }

    // Edits changed by another way than a click (Z, a typed command, another world): the aim starts over, a thing being moved is let go.
    fn notice(&mut self, game: &Game) {
        if self.stamp == game.world.edits_stamp && self.epoch == game.world.epoch {
            return;
        }
        self.stamp = game.world.edits_stamp;
        self.epoch = game.world.epoch;
        self.seen = false;
        if let Some(h) = self.hand {
            if h.moved.is_some() {
                self.hand = None;
            }
        }
        if self.furn.as_ref().map_or(false, |f| f.from.is_some()) {
            self.furn = None;
        }
    }

    fn say(&mut self, said: Result<String, String>) {
        let text = match said {
            Ok(s) => s,
            Err(s) => s,
        };
        self.said = text.clone();
        self.said_left = SAID_SECONDS;
        self.news.push(text);
    }

    fn take(&mut self, game: &mut Game, editor: &mut Editor, input: &Input) -> Input {
        let pressed = input.keys & !self.prev_keys;
        let clicked = input.buttons & !self.prev_buttons;
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
        self.said_left = (self.said_left - input.dt).max(0.0);
        if pressed & KEY_F2 != 0 && !self.console {
            self.on = !self.on;
        }
        if self.on != self.was_on {
            self.was_on = self.on;
            self.muted_keys = input.keys & MODE_KEYS;
            self.muted_buttons = input.buttons & MODE_BUTTONS;
            self.hand = None;
            self.furn = None;
            self.seen = false;
            self.right_down = false;
            self.said_left = 0.0;
        }
        self.muted_keys &= input.keys;
        self.muted_buttons &= input.buttons;
        self.notice(game);
        let mut out = *input;
        out.keys &= !self.muted_keys;
        out.buttons &= !self.muted_buttons;
        if !self.shows(game) {
            self.right_down = false;
            return out;
        }
        let pressed = pressed & !self.muted_keys;
        let clicked = clicked & !self.muted_buttons;
        let mut right = clicked & BUTTON_RIGHT != 0;
        if self.hold_right {
            if right {
                self.right_down = true;
                self.right_moved = 0;
            }
            right = false;
            if self.right_down {
                self.right_moved = self.right_moved.saturating_add(input.dx.abs() + input.dy.abs());
                if input.buttons & BUTTON_RIGHT == 0 {
                    self.right_down = false;
                    right = self.right_moved <= STILL;
                }
            }
        }
        // the clicks first: they are for what the last picture showed
        if clicked & BUTTON_LEFT != 0 && self.seen {
            self.left(game, editor);
        }
        if right {
            self.right(game, editor);
        }
        if pressed & KEY_Z != 0 {
            let said = editor.click_undo(game);
            self.say(said);
            self.seen = false;
        }
        self.notice(game);
        if pressed & KEY_Q != 0 {
            self.along(game, -1);
        }
        if pressed & KEY_E != 0 {
            self.along(game, 1);
        }
        if let Some(mut h) = self.hand {
            if pressed & KEY_R != 0 && h.kind == edits::CAR {
                h.paint = (((h.paint as usize) + 1) % PAINTS) as u8;
                self.seen = false;
            }
            if h.kind == edits::HOUSE {
                if pressed & KEY_R != 0 {
                    h.walls = (h.walls + 1) % 4;
                    self.seen = false;
                }
                if pressed & KEY_G != 0 {
                    h.roof = (h.roof + 1) % 4;
                    self.seen = false;
                }
                if pressed & KEY_COMMA != 0 {
                    h.storeys = h.storeys % 3 + 1;
                    self.seen = false;
                }
            }
            if input.wheel != 0 {
                if input.ctrl() {
                    if grows(h.kind) {
                        // by tenths, within what a line takes
                        h.size = (((h.size + 0.1 * (input.wheel as f64)) * 100.0).round() / 100.0).max(0.5).min(2.0);
                        self.seen = false;
                    }
                } else if !grows(h.kind) {
                    h.turn = ((h.turn + TURN * input.wheel) % 360 + 360) % 360;
                    self.seen = false;
                }
            }
            self.hand = Some(h);
        }
        if let Some(f) = self.furn.as_mut() {
            if f.keys(pressed, input.wheel, input.ctrl()) {
                self.seen = false;
            }
        }
        out.keys &= !MODE_KEYS;
        out.buttons &= !MODE_BUTTONS;
        out.wheel = 0;
        out
    }

    // The left button: puts the thing in the hand, or picks a placed one up.
    fn left(&mut self, game: &mut Game, editor: &mut Editor) {
        self.seen = false;
        if let Err(e) = editor.may_edit(game) {
            self.say(Err(e));
            return;
        }
        if let Some(f) = self.furn.take() {
            if self.line.len() == 0 {
                let why = self.why.clone();
                self.say(Err(why));
                self.furn = Some(f);
                return;
            }
            let line = self.line.clone();
            let said = f.put(game, editor, &line);
            // a new one stays in the hand
            if f.from.is_none() {
                self.furn = Some(f);
            }
            self.say(said);
            self.stamp = game.world.edits_stamp;
            return;
        }
        let h = match self.hand {
            Some(h) => h,
            None => {
                if let Some(m) = self.met {
                    match editor.lift(game, &m) {
                        Ok(l) => self.furn = Some(Furn::lifted(l)),
                        Err(e) => self.say(Err(e)),
                    }
                    return;
                }
                if let Some(t) = self.thing {
                    if let Some((_, p)) = editor.placing(game, &t) {
                        // not from inside: it would not be there to stand in
                        if t.kind == edits::HOUSE && self.wall.map_or(false, |o| editor::holds_player(game, &o)) {
                            self.say(Err(String::from("you are standing there: step back")));
                            return;
                        }
                        self.hand = Some(hand_of(item_of(game, &p), &p, Some(p.turn), Some(t)));
                    }
                }
                return;
            }
        };
        if self.line.len() == 0 {
            let why = self.why.clone();
            self.say(Err(why));
            return;
        }
        let line = self.line.clone();
        let said = match h.moved {
            Some(from) => {
                self.hand = None;
                editor.click_move(game, from, &line)
            }
            None => editor.click_place(game, &line),
        };
        self.say(said);
        // our own change: not one to let go of the hand for
        self.stamp = game.world.edits_stamp;
    }

    // The right button: empties the hand (a moved thing stays where it was), or removes the thing aimed at.
    fn right(&mut self, game: &mut Game, editor: &mut Editor) {
        if self.hand.is_some() || self.furn.is_some() {
            self.hand = None;
            self.furn = None;
            self.seen = false;
        } else if self.seen {
            self.seen = false;
            let said = match self.met {
                Some(m) => editor.take_piece(game, &m),
                None => editor.click_remove(game, self.thing, self.point, self.wall),
            };
            self.say(said);
        }
    }

    // Q and E: along the list of what can be placed here; past either end the hand is empty. Here is the furniture while the eye is
    // in a house with rooms, else what stands outdoors; with something of the other list in the hand, E takes the first of this one
    // and Q the last.
    fn along(&mut self, game: &Game, step: i32) {
        if pointer_rooms::in_house(game) {
            let count = furnish::KINDS as i32;
            let mut at = if step > 0 { -1 } else { count };
            if let Some(f) = &self.furn {
                at = f.kind as i32;
            }
            at += step;
            self.hand = None;
            self.furn = if at >= 0 && at < count { Some(Furn::new(at as u8)) } else { None };
            self.seen = false;
            return;
        }
        let mut list: Vec<usize> = Vec::new();
        for i in 0..LIST.len() {
            if let Some(p) = item(game, i) {
                if editor::refused(game, p.kind).is_ok() {
                    list.push(i);
                }
            }
        }
        let mut at: i32 = if step > 0 { -1 } else { list.len() as i32 };
        if let Some(h) = self.hand {
            for i in 0..list.len() {
                if list[i] == h.item {
                    at = i as i32;
                }
            }
        }
        at += step;
        self.hand = None;
        self.furn = None;
        if at >= 0 && at < list.len() as i32 {
            let i = list[at as usize];
            if let Some(p) = item(game, i) {
                self.hand = Some(hand_of(i, &p, None, None));
            }
        }
        self.seen = false;
    }

    fn look(&mut self, game: &mut Game, editor: &mut Editor) {
        self.seen = false;
        self.thing = None;
        self.point = None;
        self.wall = None;
        self.met = None;
        self.line.clear();
        self.why.clear();
        self.label.clear();
        if !self.shows(game) {
            return;
        }
        self.notice(game);
        let (eye, d) = game.view();
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1.0e-9);
        let dir = [d[0] / n, d[1] / n, d[2] / n];
        if let Some(f) = &self.furn {
            f.hide(editor);
        }
        let (seen, put) = match editor.point(game, eye, dir, REACH, self.hand.map(|h| h.kind), self.hand.and_then(|h| footing(&h)), self.furn.is_some()) {
            Some(v) => v,
            None => return, // a listing on the way, or a house to furnish, is still to be done
        };
        self.seen = true;
        self.point = seen.point;
        if let Some(f) = self.furn.as_mut() {
            if let Err(e) = editor.may_edit(game) {
                self.why = e;
                return;
            }
            match seen.indoor {
                Some(met) => {
                    let (line, why) = f.aim(game, editor, &met, eye);
                    self.line = line;
                    self.why = why;
                }
                None => self.why = String::from(INDOORS_ONLY),
            }
            if self.line.len() > 0 {
                self.build_piece_ghost(game);
            }
            return;
        }
        let h = match self.hand {
            Some(h) => h,
            None => {
                self.thing = seen.thing;
                self.wall = seen.hit;
                if let Some(t) = seen.thing {
                    self.label = self.describe(game, editor, &t, eye);
                } else if let Some(m) = seen.indoor {
                    if m.piece.is_some() {
                        self.met = Some(m);
                        self.label = pointer_rooms::describe(&m, eye);
                    }
                }
                return;
            }
        };
        if let Err(e) = editor.may_edit(game) {
            self.why = e;
            return;
        }
        match put {
            Ok((x, y)) => {
                self.line = line_of(&h, eye, x, y);
                self.build_ghost(game);
            }
            Err(e) => {
                // nothing within reach: down there it is too far, else it is the sky
                self.why = if seen.point.is_none() && dir[2] < 0.0 { String::from("too far to reach: come nearer") } else { e };
            }
        }
    }

    // The words for the thing aimed at: its name, distance and origin, and what the buttons do with it.
    fn describe(&mut self, game: &Game, editor: &Editor, t: &Thing, eye: [f64; 3]) -> String {
        let m = editor::metres_from(eye, t.x, t.y);
        let (stamp, epoch) = (game.world.edits_stamp, game.world.epoch);
        let known = match self.origin {
            Some(o) => o.stamp == stamp && o.epoch == epoch && o.kind == t.kind && o.x == t.x && o.y == t.y,
            None => false,
        };
        if !known {
            let item = editor.placing(game, t).map(|p| item_of(game, &p.1));
            self.origin = Some(Origin { stamp: stamp, epoch: epoch, kind: t.kind, x: t.x, y: t.y, item: item });
        }
        if t.kind == edits::HOUSE && t.n != 0 {
            return format!("a building that stays, {} m", m);
        }
        if t.kind == edits::HOUSE && self.wall.map_or(false, |o| editor::holds_player(game, &o)) {
            return format!("the house you are in{}", if self.movable().is_some() { ", placed" } else { "" });
        }
        match self.movable() {
            Some(i) => format!("{}, {} m, placed: left button moves it, right removes it", LIST[i], m),
            None => format!("{}, {} m, of the seed: right button removes it", edits::KINDS[t.kind as usize], m),
        }
    }

    // The thing aimed at, in LIST, if the file placed it.
    fn movable(&self) -> Option<usize> {
        match self.origin {
            Some(o) => o.item,
            None => None,
        }
    }

    // The ghost of a piece in the hand, built again only when the line, the world's edits or the world have changed.
    fn build_piece_ghost(&mut self, game: &Game) {
        let on = (game.world.edits_stamp, game.world.epoch);
        if on == self.ghost_on && self.line == self.ghost_of {
            return;
        }
        let mut b = Batch::new();
        match self.furn.as_ref().and_then(|f| f.draw(game, &mut b)) {
            Some(chunk) => {
                b.finish();
                self.ghost = b;
                self.ghost_of = self.line.clone();
                self.ghost_on = on;
                self.ghost_chunk = chunk;
            }
            None => self.ghost_of.clear(),
        }
    }

    // The ghost of `line`, built again only when the line or the ground under it has changed.
    fn build_ghost(&mut self, game: &mut Game) {
        let p = match editor::probe(game, &self.line) {
            Ok(e) => e.places[0],
            Err(_) => return,
        };
        let (cx, cy) = (chunk_of(p.x), chunk_of(p.y));
        let i = match game.world.get(cx, cy) {
            Some(i) => i,
            None => return,
        };
        let on = (game.world.slots[i].made, game.world.epoch);
        if on == self.ghost_on && self.line == self.ghost_of {
            return;
        }
        let mut b = Batch::new();
        if grows(p.kind) {
            if self.taller.0 != cx || self.taller.1 != cy || self.taller.2 != game.world.epoch {
                let seed = game.world.seed;
                let ctx = Ctx::new(&seed, &mut game.world.cache, cx, cy);
                self.taller = (cx, cy, game.world.epoch, scatter::height_scale(&ctx.seed, &ctx.lakes, cx, cy));
            }
            let c = &game.world.slots[i];
            let mut wood = Grove::empty();
            scatter::draw_placed(&mut b, &game.world.pal, &c.hn, &mut Vec::new(), &p, cx, cy, true, self.taller.3, &mut wood);
            for t in wood.trees.iter() {
                grove::ghost(&mut b, &mut self.shapes, t); // Pal::forest: a branching tree
            }
        } else if p.kind == edits::CAR {
            let there = match game.cars.as_mut() {
                Some(c) => c.ghost(&game.world, &p, &mut b),
                None => false,
            };
            if !there {
                return;
            }
        } else if p.kind == edits::HOUSE {
            // on the level it would get: the seed's ground at its middle, which the context of that chunk tells (terrain.rs house_level)
            let (epoch, stamp) = (game.world.epoch, game.world.edits_stamp);
            if self.under.len() == 0 || self.under[0].0 != cx || self.under[0].1 != cy || self.under[0].2 != epoch || self.under[0].3 != stamp {
                let seed = game.world.seed;
                let ctx = Ctx::new(&seed, &mut game.world.cache, cx, cy);
                self.under.clear();
                self.under.push((cx, cy, epoch, stamp, ctx));
            }
            let ctx = &self.under[0].4;
            let spec = town::placed_spec(&p, ctx.seed_ground(p.x, p.y));
            town::ghost_house(&mut b, ctx, &game.world.pal, (cx as f64) * 1000.0, (cy as f64) * 1000.0, &spec, game.world.doors.worked);
        } else {
            townprops::draw_placed(&mut b, &game.world.pal, &game.world.slots[i].hn, &p, cx, cy);
        }
        b.finish();
        self.ghost = b;
        self.ghost_of = self.line.clone();
        self.ghost_on = on;
        self.ghost_chunk = (cx, cy);
    }

    // ---- what the host draws ----

    // The thing to put a frame round.
    pub fn frame(&self) -> Option<Thing> {
        if self.seen && self.hand.is_none() && self.furn.is_none() {
            self.thing
        } else {
            None
        }
    }

    // A house is framed by its box: the box's four corners at the foot and at the top of the roof. A piece of furniture, which is no
    // `frame` thing, by its own box.
    pub fn frame_box(&self) -> Option<[[f64; 3]; 8]> {
        if self.seen && self.hand.is_none() && self.furn.is_none() {
            if let Some(m) = self.met {
                return pointer_rooms::corners(&m);
            }
        }
        match self.frame() {
            Some(t) if t.kind == edits::HOUSE => {}
            _ => return None,
        }
        let o = self.wall?;
        let mut out = [[0.0; 3]; 8];
        for k in 0..8 {
            let u = if k & 1 == 0 { -o.hu } else { o.hu };
            let v = if k & 2 == 0 { -o.hv } else { o.hv };
            out[k] = [o.x + o.ux * u - o.uy * v, o.y + o.uy * u + o.ux * v, if k & 4 == 0 { o.z0 } else { o.top + o.rise }];
        }
        Some(out)
    }

    // The ghost and its chunk: the batch is in that chunk's own coordinates, as the chunk's is.
    pub fn ghost(&self) -> Option<(&Batch, i32, i32)> {
        if self.seen && (self.hand.is_some() || self.furn.is_some()) && self.line.len() > 0 && self.line == self.ghost_of {
            Some((&self.ghost, self.ghost_chunk.0, self.ghost_chunk.1))
        } else {
            None
        }
    }

    // What is said of the aim: the thing aimed at, or why there is no place for the one in the hand.
    pub fn label(&self) -> &str {
        if self.hand.is_some() || self.furn.is_some() {
            &self.why
        } else {
            &self.label
        }
    }

    // Has the last `aim` got its answer? (False while a listing on the way is still to be built.)
    pub fn aimed(&self) -> bool {
        self.seen
    }

    // What a click would add, or nothing (the checks).
    pub fn would(&self) -> &str {
        if self.seen {
            &self.line
        } else {
            ""
        }
    }

    // What is in the hand, or nothing.
    pub fn held(&self) -> String {
        if let Some(f) = &self.furn {
            return f.held();
        }
        let h = match self.hand {
            Some(h) => h,
            None => return String::new(),
        };
        let mut s = format!("{}: {}", if h.moved.is_some() { "moving" } else { "in hand" }, LIST[h.item]);
        if grows(h.kind) && h.size != 1.0 {
            s.push_str(&format!(", size {}", h.size));
        }
        if h.kind == edits::CAR {
            s.push_str(&format!(", colour {}", h.paint + 1));
        }
        if h.kind == edits::HOUSE {
            s.push_str(&format!(", {} storey{}, wall colour {}, roof colour {}", h.storeys, if h.storeys == 1 { "" } else { "s" }, h.walls + 1, h.roof + 1));
        }
        if h.turn != 0 {
            s.push_str(&format!(", turned {}", h.turn));
        }
        s
    }

    // The line of keys: key, what, key, what ...
    pub fn hints(&self) -> &'static [&'static str] {
        if let Some(f) = &self.furn {
            return f.hints();
        }
        if let (None, Some((_, p))) = (self.hand, self.met.and_then(|m| m.piece)) {
            return pointer_rooms::hints_on(&p);
        }
        match self.hand {
            None if self.thing.is_some() && self.movable().is_some() => &["Left", "move", "Right", "remove", "Q E", "take a thing", "Z", "undo", "F2", "leave"],
            None => &["Right", "remove", "Q E", "take a thing", "Z", "undo", "F2", "leave"],
            Some(h) => {
                if grows(h.kind) {
                    &["Left", "put", "Right", "empty hand", "Ctrl Wheel", "size", "Q E", "other", "Z", "undo", "F2", "leave"]
                } else if h.kind == edits::HOUSE {
                    &["Left", "put", "Right", "empty hand", "Wheel", "turn", "R", "walls", "G", "roof", "Comma", "storeys", "Q E", "other", "Z", "undo", "F2", "leave"]
                } else if h.kind == edits::CAR {
                    &["Left", "put", "Right", "empty hand", "Wheel", "turn", "R", "colour", "Q E", "other", "Z", "undo", "F2", "leave"]
                } else {
                    &["Left", "put", "Right", "empty hand", "Wheel", "turn", "Q E", "other", "Z", "undo", "F2", "leave"]
                }
            }
        }
    }

    // The last answer, for a while after it.
    pub fn answer(&self) -> Option<&str> {
        if self.said_left > 0.0 {
            Some(&self.said)
        } else {
            None
        }
    }

    pub fn take_news(&mut self) -> Vec<String> {
        std::mem::replace(&mut self.news, Vec::new())
    }
}

// The line that puts the thing in the hand at (x, y): it faces you, to the nearest TURN degrees, or stands as it stood if it is being
// moved; plus what the wheel has added.
fn line_of(h: &Hand, eye: [f64; 3], x: f64, y: f64) -> String {
    let mut s = format!("place {} {} {}", LIST[h.item], x, y);
    if let Some(f) = footing(h) {
        // an option at its default is left out, as one would write the line
        s.push_str(&format!(" turn {}", f.turn(eye, x, y)));
        if h.storeys != (if house_size(h) == 0 { 1 } else { 2 }) {
            s.push_str(&format!(" storeys {}", h.storeys));
        }
        if h.walls > 0 {
            s.push_str(&format!(" walls {}", h.walls));
        }
        if h.roof > 0 {
            s.push_str(&format!(" roof {}", h.roof));
        }
        if h.shape != edits::SHAPE_LONG {
            s.push_str(&format!(" shape {}", edits::SHAPES[h.shape as usize]));
        }
        if h.door < 0 {
            s.push_str(&format!(" door {}", edits::SIDES[1]));
        }
    } else if grows(h.kind) {
        if h.size != 1.0 {
            s.push_str(&format!(" size {}", h.size));
        }
    } else {
        let from = match h.own {
            Some(d) => d,
            None => (editor::facing(eye, x, y) / (TURN as f64)).round() * (TURN as f64),
        };
        s.push_str(&format!(" turn {}", (from + (h.turn as f64)) % 360.0));
    }
    if h.kind == edits::CAR && h.paint > 0 {
        s.push_str(&format!(" paint {}", h.paint));
    }
    s
}
