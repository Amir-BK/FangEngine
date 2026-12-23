// editor_rooms - the console's commands for furniture (docs/design/edits.md, "Furniture"): place, remove, what. editor.rs calls in
// here; what a line means in a house, and what a look meets there, is indoors.rs's.

use worldgen::edits::{self, Edits, PiecePlace, PieceRemoval, ALL_FURNITURE, FURNITURE};
use worldgen::furnish::{stands_on, Piece, OF_SEED, PLACED, REMOVED};

use crate::character::BODY_RADIUS;
use crate::editor::{self, Editor, Seen};
use crate::game::Game;
use crate::housewalk::{footprint_away, looks, names_piece, piece_at, quarter, GROUND_UP};
use crate::indoors::{self, and_lamps, degrees, tenth, Held, Met};
use crate::things::Chunks;
use crate::town::{house_centre, HouseSpec};

const NO_ROOMS: &str = "there are no rooms here: start with FANG_HOUSES=1";
const INDOORS_ONLY: &str = "furniture stands in a house: look at a floor or a wall indoors";

// What a removal takes: the seed's pieces, the file's (by their lines), and the lamps that go with them.
struct Taken {
    seed: usize,
    placed: usize,
    lamps: usize,
    lines: Vec<u32>, // of the file: what goes of the placed ones, lamps included
    rooms: bool,     // a house with rooms was asked
    here: bool,      // one holds the place
    floors: i32,     // the most floors of those
}

fn has(words: &[&str], option: &str) -> bool {
    words.iter().any(|w| *w == option)
}

fn lines_text(n: usize) -> String {
    format!("{} placing line{}", n, if n == 1 { "" } else { "s" })
}

// A piece as `what` and a refusal name it: its kind, place to a tenth and floor.
fn named(s: &HouseSpec, p: &Piece) -> String {
    let (x, y) = piece_at(s, p);
    format!("{} at {} {} floor {}", FURNITURE[p.kind as usize], tenth(x), tenth(y), p.floor + 1)
}

// The nearest piece of the kind of `g` on its floor, as the end of a refusal.
fn nearest_said(game: &mut Game, g: &PieceRemoval) -> String {
    let list = indoors::houses(&mut game.world, g.x, g.y, 1000.0);
    let name = FURNITURE[g.kind as usize];
    match indoors::nearest(&game.world, &list, g) {
        Some((d, x, y)) => format!("the nearest {} on floor {}: {} {}, {} m from there", name, g.floor, tenth(x), tenth(y), (d * editor::METRES).round()),
        None => format!("no {} on floor {} near there", name, g.floor),
    }
}

impl Editor {
    // What the pieces the line `g` names are, in the houses of `list` as the text `e` leaves them. `theirs`: the file's placed
    // pieces too, as a removal typed out takes their lines.
    fn gather(&mut self, game: &mut Game, e: &Edits, list: &Vec<HouseSpec>, g: &PieceRemoval, theirs: bool, only: Option<usize>) -> Taken {
        let mut t = Taken { seed: 0, placed: 0, lamps: 0, lines: Vec::new(), rooms: false, here: false, floors: 0 };
        for s in list.iter() {
            let away = footprint_away(s, g.x, g.y);
            t.here = t.here || away <= 0.0;
            let slot = match self.copies.get(&game.world, s) {
                Some(v) => v,
                None => continue,
            };
            t.rooms = true;
            if away <= 0.0 {
                t.floors = t.floors.max(s.storeys);
            }
            let mut taken: Vec<usize> = Vec::new();
            for n in 0..slot.pieces.len() {
                let p = slot.pieces[n];
                let named = match only {
                    Some(m) => m == n,
                    None => p.state != REMOVED && (theirs || p.state == OF_SEED) && names_piece(s, g, &p),
                };
                if !named {
                    continue;
                }
                if p.state == PLACED {
                    if let Some(l) = indoors::line_of(slot, e, n) {
                        t.lines.push(l);
                        t.placed += 1;
                        taken.push(n);
                    }
                } else {
                    t.seed += 1;
                    taken.push(n);
                }
            }
            // what stands on them: the seed's goes by the rule, the file's loses its line
            for n in 0..slot.pieces.len() {
                let q = slot.pieces[n];
                if q.state == REMOVED || taken.contains(&n) {
                    continue;
                }
                if !taken.iter().any(|m| stands_on(&q, &slot.pieces[*m])) {
                    continue;
                }
                if q.state == PLACED {
                    if let Some(l) = indoors::line_of(slot, e, n) {
                        t.lines.push(l);
                        t.lamps += 1;
                    }
                } else if taken.iter().any(|m| slot.pieces[*m].state == OF_SEED && stands_on(&q, &slot.pieces[*m])) {
                    t.lamps += 1;
                }
            }
        }
        t
    }

    // Writes a removal: the line `line` if the seed has something for it, and without the lines of what goes of the file's.
    fn take_out(&mut self, game: &mut Game, line: &str, t: Taken) -> Result<String, String> {
        let went = and_lamps(t.seed + t.placed, t.lamps);
        let done = if t.placed == 0 {
            format!("{}: takes {}{}", line, t.seed, went)
        } else if t.seed == 0 {
            format!("{}: takes out {}{}", line, lines_text(t.placed), went)
        } else {
            format!("{}: takes {}, and {} out{}", line, t.seed, lines_text(t.placed), went)
        };
        let lines = self.with(game, &t.lines, if t.seed > 0 { Some(line) } else { None });
        self.change(game, lines, done)
    }

    // The one piece a look met.
    pub(crate) fn take_piece(&mut self, game: &mut Game, met: &Met) -> Result<String, String> {
        self.here(game)?;
        let (n, p) = match met.piece {
            Some(v) => v,
            None => return Err(String::from("nothing there to remove")),
        };
        let e = editor::parsed(&self.lines)?;
        let s = met.house;
        let (px, py) = piece_at(&s, &p);
        let x = (px * 10.0).round() / 10.0;
        let y = (py * 10.0).round() / 10.0;
        let mut g = PieceRemoval { kind: p.kind, floor: p.floor as u8 + 1, x: x, y: y, r: edits::DEFAULT_WITHIN, line: 0 };
        let list = indoors::houses(&mut game.world, x, y, g.r);
        if p.state == PLACED {
            let own = vec![s];
            let t = self.gather(game, &e, &own, &g, true, Some(n));
            if t.lines.len() == 0 {
                return Err(String::from("its line is gone"));
            }
            let done = format!("{}: line taken out{}", self.line_text(t.lines[0]), and_lamps(1, t.lamps));
            let lines = self.with(game, &t.lines, None);
            return self.change(game, lines, done);
        }
        let mut line = format!("remove {} {} {} floor {}", FURNITURE[p.kind as usize], tenth(x), tenth(y), p.floor + 1);
        let mut t = self.gather(game, &e, &list, &g, false, None);
        if t.seed > 1 {
            line.push_str(" within 1");
            g.r = 1.0;
            t = self.gather(game, &e, &list, &g, false, None);
        }
        self.take_out(game, &line, t)
    }

    // The house one stands in, else the one looked at.
    fn house_meant(&mut self, game: &mut Game, chunks: &mut Chunks, eye: [f64; 3], dir: [f64; 3]) -> Result<HouseSpec, String> {
        if let Some((x, y, _margin)) = editor::stands(game) {
            let z = game.ch.z;
            let list = indoors::houses(&mut game.world, x, y, 0.0);
            for s in list.iter() {
                if z > s.base && z < s.base + GROUND_UP + (s.storeys as f64) * worldgen::terrain::STOREY {
                    return Ok(*s);
                }
            }
        }
        let seen = self.look_rooms(game, chunks, Some(editor::NOTHING), eye, dir);
        if let Some(m) = seen.indoor {
            return Ok(m.house);
        }
        let p = match seen.point {
            Some(v) => v,
            None => return Err(editor::sky()),
        };
        if let Some(o) = seen.hit {
            let list = indoors::houses(&mut game.world, p[0], p[1], 1200.0);
            for s in list.iter() {
                if s.lcx == o.lot_x && s.lcy == o.lot_y {
                    return Ok(*s);
                }
            }
        }
        Err(String::from("you are looking at no house"))
    }

    // `remove furniture [X Y] [floor N]`: the house is the measure.
    fn empty_house(&mut self, game: &mut Game, chunks: &mut Chunks, w: &[&str], typed: PieceRemoval, has_xy: bool, eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        let mut g = typed;
        let mut line = String::from("remove furniture");
        if has_xy {
            line.push_str(&format!(" {} {}", w[2], w[3]));
        } else {
            let s = self.house_meant(game, chunks, eye, dir)?;
            let (x, y) = house_centre(&s);
            g.x = (x * 10.0).round() / 10.0;
            g.y = (y * 10.0).round() / 10.0;
            line.push_str(&format!(" {} {}", tenth(g.x), tenth(g.y)));
        }
        for i in (if has_xy { 4 } else { 2 })..w.len() {
            line.push(' ');
            line.push_str(w[i]);
        }
        let e = editor::parsed(&self.lines)?;
        let list = indoors::houses(&mut game.world, g.x, g.y, 0.0);
        let t = self.gather(game, &e, &list, &g, true, None);
        if t.seed == 0 && t.placed == 0 {
            let why = indoors::why_nothing(&game.world, &list, &g, t.here, t.floors, 0.0);
            return Err(format!("{}: takes nothing, no line added; {}", line, why));
        }
        self.take_out(game, &line, t)
    }

    // `remove KIND [X Y] [floor N] [within R]` of a furniture kind.
    pub(crate) fn remove_pieces(&mut self, game: &mut Game, chunks: &mut Chunks, w: &[&str], typed: PieceRemoval, has_xy: bool, eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        if !game.world.houses {
            return Err(String::from(NO_ROOMS));
        }
        if typed.kind == ALL_FURNITURE {
            return self.empty_house(game, chunks, w, typed, has_xy, eye, dir);
        }
        let first = if has_xy { 4 } else { 2 };
        let (on_floor, within) = (has(&w[first..], "floor"), has(&w[first..], "within"));
        let mut g = typed;
        let mut line = format!("remove {}", w[1]);
        if has_xy {
            for i in 2..w.len() {
                line.push(' ');
                line.push_str(w[i]);
            }
        } else {
            let seen = self.look_rooms(game, chunks, Some(editor::NOTHING), eye, dir);
            let met = match seen.indoor {
                Some(m) => m,
                None => return Err(if seen.point.is_none() { editor::sky() } else { String::from(INDOORS_ONLY) }),
            };
            let (x, y) = crate::housewalk::to_world(&met.house, met.a, met.f);
            if !on_floor {
                g.floor = met.floor as u8 + 1;
            }
            g.x = (x * 10.0).round() / 10.0;
            g.y = (y * 10.0).round() / 10.0;
            if !within {
                if let Some((_n, p)) = met.piece {
                    if p.kind == g.kind && (!on_floor || p.floor + 1 == g.floor as usize) {
                        return self.take_piece(game, &met);
                    }
                }
                let said = nearest_said(game, &g);
                return Err(format!("you are looking at no {}{}; {}", w[1], if on_floor { format!(" on floor {}", g.floor) } else { String::new() }, said));
            }
            line.push_str(&format!(" {} {} floor {} within {}", tenth(g.x), tenth(g.y), g.floor, g.r));
        }
        let e = editor::parsed(&self.lines)?;
        let list = indoors::houses(&mut game.world, g.x, g.y, g.r);
        let t = self.gather(game, &e, &list, &g, true, None);
        if t.seed == 0 && t.placed == 0 {
            let far = g.r.max(1000.0);
            let round = indoors::houses(&mut game.world, g.x, g.y, far);
            let why = indoors::why_nothing(&game.world, &round, &g, t.here, if t.rooms { t.floors } else { 0 }, far);
            return Err(format!("{}: takes nothing, no line added; {}", line, why));
        }
        self.take_out(game, &line, t)
    }

    // `place KIND [X Y] [options]` of a furniture kind. `typed`: the line's own piece, with a place to stand in if none was typed.
    pub(crate) fn place_piece(&mut self, game: &mut Game, chunks: &mut Chunks, words: &[&str], typed: PiecePlace, has_xy: bool, eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        if !game.world.houses {
            return Err(String::from(NO_ROOMS));
        }
        let given = |name: &str| has(&words[4..], name);
        let line = if has_xy {
            // as typed; the floor is always said, and without `turn` its front is to you
            let mut line = words.join(" ");
            if !given("floor") {
                line.push_str(" floor 1");
            }
            if !given("turn") {
                let list = indoors::houses(&mut game.world, typed.x, typed.y, 0.0);
                if list.len() > 0 {
                    let q = quarter(&list[0], editor::facing(eye, typed.x, typed.y));
                    let (vx, vy) = looks(&list[0], q);
                    line.push_str(&format!(" turn {}", degrees(vx, vy)));
                }
            }
            line
        } else {
            let seen = self.look_rooms(game, chunks, Some(editor::NOTHING), eye, dir);
            let met = match seen.indoor {
                Some(m) => m,
                None => return Err(String::from(INDOORS_ONLY)),
            };
            let held = Held {
                kind: typed.kind,
                floor: if given("floor") { Some(typed.floor as u32) } else { None },
                turn: if given("turn") { Some(typed.turn) } else { None },
                wide: if given("wide") { Some(typed.wide) } else { None },
                deep: if given("deep") { Some(typed.deep) } else { None },
                high: if given("high") { Some(typed.high) } else { None },
                up: if given("up") { Some(typed.up) } else { None },
                look: typed.look,
            };
            indoors::line_from_look(&held, &met, eye)
        };
        let lines = self.with(game, &[], Some(&line));
        let e = editor::parsed(&lines)?;
        let g = e.pieces_placed[e.pieces_placed.len() - 1];
        let (wrong, said, stands) = indoors::check_placed(&mut game.world, &e, &g);
        if !stands {
            return Err(format!("{}: adds nothing, no line added; {}", line, said));
        }
        let done = if wrong { format!("{}: adds 1; {}", line, said) } else { format!("{}: adds 1", line) };
        self.change(game, lines, done)
    }

    // `what` on a piece.
    pub(crate) fn tell_piece(&self, game: &Game, met: &Met, far: f64) -> String {
        let (n, p) = match met.piece {
            Some(v) => v,
            None => return String::new(),
        };
        let mut from = String::from("of the seed");
        if p.state == PLACED {
            if let Ok(e) = editor::parsed(&self.lines) {
                // (a copy of the house's own, since `what` changes nothing)
                if let Some(mut slot) = indoors::furnished(&game.world, &met.house) {
                    slot.apply(&e, 0);
                    if let Some(l) = indoors::line_of(&slot, &e, n) {
                        from = format!("placed by line {}: {}", l, self.line_text(l));
                    }
                }
            }
        }
        format!("{}, {} m away, {}", named(&met.house, &p), far, from)
    }

    // The answer of `remove KIND` when a garden's or a street's name was meant indoors.
    pub(crate) fn meant_indoors(&self, kind: u8, seen: &Seen) -> Option<String> {
        let p = seen.indoor?.piece?.1;
        let name = FURNITURE[p.kind as usize];
        let meant = (kind == edits::TABLE && (name == "dining-table" || name == "coffee-table")) || (kind == edits::LAMP && (name == "table-lamp" || name == "floor-lamp"));
        if !meant {
            return None;
        }
        Some(format!("you are looking at no {}; indoors that is a {}: remove {}", edits::KINDS[kind as usize], name, name))
    }

    // Would a piece that stops walkers come to stand round the player with the edits `e`?
    pub(crate) fn rises_in_room(&self, game: &mut Game, e: &Edits) -> bool {
        let none = |e: &Edits| e.pieces_gone.len() == 0 && e.pieces_placed.len() == 0;
        if !game.world.houses || game.driving() || game.aboard() || (none(&game.world.cache.edits) && none(e)) {
            return false;
        }
        let (x, y, z) = (game.ch.x, game.ch.y, game.ch.z);
        indoors::rises_round(&mut game.world, e, x, y, z, BODY_RADIUS)
    }
}
