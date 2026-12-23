// pointer_rooms - furniture in edit mode (docs/design/edits.md, "Furniture", "In the console and in edit mode"): a piece in the hand,
// the line that a click would add, the ghost drawn from it and the words. pointer.rs calls in here; the text a click leaves is
// editor_rooms.rs's, and what a line means in a house indoors.rs's.

use fang::batch::Batch;
use fang::host::{KEY_COMMA, KEY_R};
use worldgen::edits::FURNITURE;
use worldgen::furnish::{self, Piece, PLACED, SIZES};

use crate::character::BODY_RADIUS;
use crate::editor::{self, Editor};
use crate::editor_rooms::{piece_size, Lifted};
use crate::furniture::has_looks;
use crate::game::Game;
use crate::housewalk::{holds, looks, piece_at, piece_block, to_local, to_world};
use crate::indoors::{self, degrees, Held, Met};
use crate::sites;
use crate::town::{self, HouseSpec};

const LOOKS: u32 = 8; // R goes round the room's own look and these

// A piece of furniture in the hand.
pub(crate) struct Furn {
    pub(crate) kind: u8,
    size: [f64; 3],             // wide, deep, high
    look: Option<u32>,          // None: the room's own
    add: i32,                   // quarter turns by the wheel, 0 to 3
    wheeled: bool,              // the wheel was used
    own: Option<f64>,           // the way it stands, in degrees (one being moved); None: as the look gives it
    pub(crate) from: Option<Lifted>,
    // of the line that the last aim gave
    house: Option<HouseSpec>,   // the house it is for
    asked: (String, u32, u32),  // the line, World::edits_stamp and World::epoch that `warns` and `new` are for
    warns: String,              // what the check says of it
    new: Vec<Piece>,            // the piece as it would stand, and what comes along
}

impl Furn {
    pub(crate) fn new(kind: u8) -> Furn {
        Furn { kind: kind, size: furnish::first_size(kind), look: None, add: 0, wheeled: false, own: None, from: None, house: None, asked: (String::new(), 0, 0), warns: String::new(), new: Vec::new() }
    }

    // A piece picked up to be moved.
    pub(crate) fn lifted(l: Lifted) -> Furn {
        let p = l.piece;
        let (x, y) = looks(&l.house, p.turn);
        let mut f = Furn::new(p.kind);
        f.size = piece_size(&p);
        f.look = Some(p.tint);
        f.own = Some(degrees(x, y));
        f.from = Some(l);
        f
    }

    // Looks go through the piece being moved, and through what stands on it.
    pub(crate) fn hide(&self, editor: &mut Editor) {
        if let Some(l) = &self.from {
            editor.copies.without_at = (l.house.lcx, l.house.lcy);
            editor.copies.without = l.through.clone();
        }
    }

    // The keys and the wheel of the hand; true: something changed. A moved piece that was turned by the wheel keeps that turn at a
    // wall too, else it puts its back to it.
    pub(crate) fn keys(&mut self, pressed: u64, wheel: i32, ctrl: bool) -> bool {
        let mut changed = false;
        if pressed & KEY_R != 0 && has_looks(self.kind) {
            // the room's own, then the numbers
            self.look = match self.look {
                None => Some(0),
                Some(v) if v + 1 < LOOKS => Some(v + 1),
                _ => None,
            };
            changed = true;
        }
        if pressed & KEY_COMMA != 0 {
            // the next of the sizes the generator makes; from a size it does not make, the first
            let mut rows = Vec::new();
            let mut at = None;
            for n in 0..SIZES.len() {
                let s = SIZES[n];
                if s.0 == self.kind {
                    if at.is_none() && s.1 == self.size[0] && s.2 == self.size[1] && s.3 == self.size[2] {
                        at = Some(rows.len());
                    }
                    rows.push([s.1, s.2, s.3]);
                }
            }
            let next = match at {
                Some(i) => (i + 1) % rows.len(),
                None => 0,
            };
            if rows.len() > 1 {
                self.size = rows[next];
                changed = true;
            }
        }
        if wheel != 0 && !ctrl {
            self.add = ((self.add + wheel) % 4 + 4) % 4;
            self.wheeled = true;
            changed = true;
        }
        changed
    }

    // The aim has met `met` of a house: the line a click would add, and what is to be said of it (nothing: all is well).
    pub(crate) fn aim(&mut self, game: &mut Game, editor: &mut Editor, met: &Met, eye: [f64; 3]) -> (String, String) {
        let first = furnish::first_size(self.kind);
        let given = |i: usize| if self.size[i] != first[i] { Some(self.size[i]) } else { None };
        // (a moved piece keeps its turn, but at a wall only if the wheel has had a say)
        let turn = if met.face == indoors::FACE_WALL && !self.wheeled { None } else { self.own };
        let held = Held { kind: self.kind, floor: None, turn: turn, add: self.add, wide: given(0), deep: given(1), high: given(2), up: None, look: self.look };
        let line = match editor.copies.get(&game.world, &met.house) {
            Some(slot) => indoors::line_from_look(&held, met, eye, slot),
            None => return (String::new(), String::new()),
        };
        self.house = Some(met.house);
        // the check, only when the line or the world's edits have changed
        let (stamp, epoch) = (game.world.edits_stamp, game.world.epoch);
        if self.asked.0 != line || self.asked.1 != stamp || self.asked.2 != epoch {
            self.ask(game, editor, &met.house, &line);
            self.asked = (line.clone(), stamp, epoch);
        }
        let said = if self.round_player(game, &met.house) { editor::step_back() } else { self.warns.clone() };
        (line, said)
    }

    fn ask(&mut self, game: &mut Game, editor: &mut Editor, to: &HouseSpec, line: &str) {
        self.warns.clear();
        self.new.clear();
        let would = match editor.would(game, self.from.as_ref(), to, line) {
            Ok(v) => v,
            Err(e) => {
                self.warns = e;
                return;
            }
        };
        let g = match would.piece() {
            Some(v) => v,
            None => return,
        };
        let (wrong, said, stands) = indoors::check_in(&game.world, &mut editor.copies, &vec![*to], &would.edits, &g);
        if wrong || !stands {
            self.warns = said;
        }
        if !stands {
            return;
        }
        let all = would.pieces();
        if let Some(slot) = editor.copies.get(&game.world, to) {
            for i in 0..all.len() {
                if let Some(p) = slot.placed_piece(&all[i]) {
                    self.new.push(p);
                }
            }
        }
    }

    // Would a click put something round the player that stops walkers? (What the click itself refuses, editor_rooms.rs.)
    fn round_player(&self, game: &Game, to: &HouseSpec) -> bool {
        if game.driving() || game.aboard() {
            return false;
        }
        let (a, f) = to_local(to, game.ch.x, game.ch.y);
        self.new.iter().any(|p| p.blocks && holds(&piece_block(to, p), a, f, game.ch.z, BODY_RADIUS))
    }

    // The ghost: what the chunk would get for the pieces of the line, in that chunk's coordinates. None: nothing to draw.
    pub(crate) fn draw(&self, game: &Game, b: &mut Batch) -> Option<(i32, i32)> {
        let to = self.house?;
        if self.new.len() == 0 {
            return None;
        }
        for i in 0..game.world.slots.len() {
            let c = &game.world.slots[i];
            if !c.live {
                continue;
            }
            for k in 0..c.open.len() {
                let h = &c.open[k];
                if h.spec.lcx == to.lcx && h.spec.lcy == to.lcy {
                    town::draw_pieces(b, &game.world.pal, h, &self.new, (c.cx as f64) * 1000.0, (c.cy as f64) * 1000.0);
                    return Some((c.cx, c.cy));
                }
            }
        }
        None
    }

    // The click: puts it down where the last aim's line says.
    pub(crate) fn put(&self, game: &mut Game, editor: &mut Editor, line: &str) -> Result<String, String> {
        match (&self.from, self.house) {
            (Some(l), Some(to)) => editor.set_down(game, l, &to, line),
            _ => editor.click_place(game, line),
        }
    }

    // What is in the hand, in words.
    pub(crate) fn held(&self) -> String {
        let mut s = format!("{}: {}", if self.from.is_some() { "moving" } else { "in hand" }, FURNITURE[self.kind as usize]);
        if self.size != furnish::first_size(self.kind) {
            s.push_str(&format!(", {} by {} by {}", self.size[0], self.size[1], self.size[2]));
        }
        if let Some(v) = self.look {
            if v < LOOKS && has_looks(self.kind) {
                s.push_str(&format!(", look {}", v));
            }
        }
        if self.add != 0 {
            s.push_str(&format!(", turned {}", self.add * 90));
        }
        s
    }

    // The line of keys: those that do something for this kind.
    pub(crate) fn hints(&self) -> &'static [&'static str] {
        let mut sizes = 0;
        for n in 0..SIZES.len() {
            sizes += (SIZES[n].0 == self.kind) as usize;
        }
        match (sizes > 1, has_looks(self.kind)) {
            (true, true) => &["Left", "put", "Right", "empty hand", "Wheel", "turn", "Comma", "size", "R", "look", "Q E", "other", "Z", "undo", "F2", "leave"],
            (true, false) => &["Left", "put", "Right", "empty hand", "Wheel", "turn", "Comma", "size", "Q E", "other", "Z", "undo", "F2", "leave"],
            (false, true) => &["Left", "put", "Right", "empty hand", "Wheel", "turn", "R", "look", "Q E", "other", "Z", "undo", "F2", "leave"],
            (false, false) => &["Left", "put", "Right", "empty hand", "Wheel", "turn", "Q E", "other", "Z", "undo", "F2", "leave"],
        }
    }
}

// The keys of an empty hand on a piece.
pub(crate) fn hints_on(p: &Piece) -> &'static [&'static str] {
    if p.state == PLACED {
        &["Left", "move", "Right", "remove", "Q E", "take a thing", "Z", "undo", "F2", "leave"]
    } else {
        &["Left", "pick up", "Right", "remove", "Q E", "take a thing", "Z", "undo", "F2", "leave"]
    }
}

// The words for a piece aimed at with an empty hand.
pub(crate) fn describe(met: &Met, eye: [f64; 3]) -> String {
    let p = match met.piece {
        Some(v) => v.1,
        None => return String::new(),
    };
    let (x, y) = piece_at(&met.house, &p);
    let name = FURNITURE[p.kind as usize];
    let m = editor::metres_from(eye, x, y);
    if p.state == PLACED {
        format!("{}, {} m, placed: left button moves it, right removes it", name, m)
    } else {
        format!("{}, {} m, of the seed: left picks it up, right button removes it", name, m)
    }
}

// The corners of the box of the piece met, for the frame round it.
pub(crate) fn corners(met: &Met) -> Option<[[f64; 3]; 8]> {
    let p = met.piece?.1;
    let b = piece_block(&met.house, &p);
    let mut out = [[0.0; 3]; 8];
    for k in 0..8 {
        let (x, y) = to_world(&met.house, if k & 1 == 0 { b.a0 } else { b.a1 }, if k & 2 == 0 { b.f0 } else { b.f1 });
        out[k] = [x, y, if k & 4 == 0 { b.z0 } else { b.z1 }];
    }
    Some(out)
}

// Is the eye in a house with rooms, inside its walls on any storey? Then Q and E go along the furniture.
pub(crate) fn in_house(game: &Game) -> bool {
    if !game.world.houses {
        return false;
    }
    let eye = game.view().0;
    for i in 0..game.world.slots.len() {
        let c = &game.world.slots[i];
        if c.live && c.open.iter().any(|h| h.spec.civic != sites::SHED && h.indoors(eye[0], eye[1], eye[2])) {
            return true;
        }
    }
    false
}
