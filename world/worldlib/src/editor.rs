// editor - the edit file changed while playing (docs/design/edits.md, "Editing while playing: the console"): place, remove, what, undo,
// save, edits, help edit. The file's text is the one truth: a command makes, adds or deletes lines and the whole is parsed again, so
// what was done and what is saved cannot differ. The eye and the direction are handed in (Game::view), so no renderer is needed.
// The pointer (pointer.rs) clicks through the same: the crate's own functions here are its way in.

use worldgen::edits::{self, Edits, Place};
use worldgen::organic_rng::{js_cos, js_sin};

use crate::cardrive::{HALF_LENGTH, HALF_WIDTH};
use crate::character::BODY_RADIUS;
use crate::chunk::surf;
use crate::editfile;
use crate::game::{seed_name, Game};
use crate::housechange::Raised;
use crate::housewalk;
use crate::indoors::{self, Copies, Met};
use crate::obstacle::{Obstacle, KIND_BOX};
use crate::sites;
use crate::things::{self, sort_near, Chunks, Info, Thing};
use crate::town;
use crate::world::{base_of, World};

const REACH: f64 = 8000.0; // how far a look goes
const ROOMS_SEEN: f64 = 2000.0; // the pieces of a house the look enters this near are met
const MARCH: f64 = 10.0; // the steps in which it looks for the ground
const NEAR: f64 = 60.0; // a look at the ground takes the thing this near
const SEARCH: f64 = 2000.0; // how far the nearest of a kind is named when a removal takes nothing
pub(crate) const METRES: f64 = 0.03; // of a game unit
const PLANE_ROUND: f64 = 150.0; // of an aeroplane one sits in, on the ground
const PLANE_CLEAR: f64 = 600.0; // so high over the ground it is over every house

const HELP: [&str; 11] = [
    "place THING X Y turn D size S paint N    all after THING may be left out, no X Y: where you look",
    "  THING: tree pine/leafy/autumn/cypress/cactus, rock, car sedan/pickup, lamp, mailbox, bin,",
    "  bench, hydrant, sign, shed, table, shrub, house small/medium/large",
    "  a house: turn D storeys N walls N roof N shape long/front/flat door left/right",
    "remove KIND X Y within R    all may be left out, no KIND: what you look at, all needs within R",
    "  KIND: those and house pole washing veg flowers fence hedge path drive paving soil all",
    "what   what you look at          undo   take back the last change",
    "save FILE   write the edits, no FILE: where they came from. save FILE over: over another file",
    "edits   how many edits, how many changes are not saved, which file",
    "furniture (with rooms): place sofa floor N turn D wide W deep D high H up U look N, as above",
    "  remove sofa floor N within R, remove furniture floor N (a house). no X Y: where you look",
];

// The text before a change, the change's number and what it did.
struct Step {
    lines: Vec<String>,
    id: u32,
    done: String,
}

pub struct Editor {
    pub(crate) lines: Vec<String>, // the file's, comments included; empty until there is a file or an edit
    file: String,       // the one it came from or was last saved to; empty: none
    known: Vec<(String, String)>, // the files read or written, each with its text then: `save` writes over no other, nor over a change
    past: Vec<Step>,
    saved: Vec<u32>, // the numbers of the changes the file has
    ids: u32,
    pub sealed: bool, // `save` writes no file (a tape is being played: it may be someone else's)
    chunks: Chunks, // the listings, kept from one command to the next
    pub(crate) copies: Copies, // and the houses furnished for looks and commands
}

pub(crate) const NOTHING: u8 = 255; // as the kind a look wants: no thing, only the ground and the houses

// What a look meets: a thing, and where the ray ends on the ground or a house.
pub(crate) struct Seen {
    pub(crate) thing: Option<Thing>,
    pub(crate) point: Option<[f64; 3]>,
    house: bool, // the look stops at a house or a building, not at the ground
    pub(crate) hit: Option<Obstacle>, // the box of the house aimed at
    pub(crate) indoor: Option<Met>,   // what of a house with rooms the look ends on; only for a look that was given copies
}

fn text_of(lines: &[String]) -> String {
    let mut s = String::new();
    for i in 0..lines.len() {
        s.push_str(&lines[i]);
        s.push('\n');
    }
    s
}

pub(crate) fn parsed(lines: &[String]) -> Result<Edits, String> {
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
pub(crate) fn world_line(game: &Game) -> String {
    format!("world {} {}", seed_name(game.world.seed_idx), towns(game.world.organic))
}

// What is wrong with a line by itself, without the number it would have.
pub(crate) fn probe(game: &Game, line: &str) -> Result<Edits, String> {
    let text = format!("{}\n{}\n", world_line(game), line);
    editfile::parse(&text).map_err(|errors| match errors[0].find(": ") {
        Some(i) => String::from(&errors[0][(i + 2)..]),
        None => errors[0].clone(),
    })
}

// The thing a `place` line of something outdoors puts somewhere.
fn outdoor(game: &Game, line: &str) -> Result<Place, String> {
    let e = probe(game, line)?;
    if e.places.len() == 0 {
        return Err(String::from("that stands in a house"));
    }
    Ok(e.places[0])
}

// A kind that is not drawn is not touched.
pub(crate) fn refused(game: &Game, kind: u8) -> Result<(), String> {
    if kind == edits::CAR && game.cars.is_none() {
        return Err(String::from("there are no cars here: start with FANG_CARS=1"));
    }
    if kind != edits::CAR && kind != edits::TREE && kind != edits::ROCK && kind != edits::HOUSE && kind != edits::ALL && !game.world.is_rich() {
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
        t.kind == edits::TREE || t.kind == edits::ROCK || t.kind == edits::HOUSE || game.world.is_rich()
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

// The things of `kind` within r of (x, y). (The listings hold no house: those are asked of the world.)
fn of_kind(game: &mut Game, chunks: &mut Chunks, kind: u8, x: f64, y: f64, r: f64) -> Vec<(f64, Thing)> {
    if kind == edits::HOUSE {
        things::houses_within(&mut game.world, x, y, r)
    } else {
        chunks.within(&mut game.world, kind, x, y, r)
    }
}

// The shown things of `kind` within r of (x, y): the seed's, and the lines of the placed ones.
fn split(game: &mut Game, chunks: &mut Chunks, e: &Edits, kind: u8, x: f64, y: f64, r: f64) -> (usize, Vec<u32>) {
    let list = of_kind(game, chunks, kind, x, y, r);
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
        let mut list = of_kind(game, chunks, kind, x, y, r);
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
    let (g, lift) = base_of(&c.hn, &c.rn, &c.lift, lx, ly);
    (g + lift).max(surf(&c.wn, lx, ly))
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

// Is (x, y) in a box's footprint grown by `margin`?
fn inside(o: &Obstacle, x: f64, y: f64, margin: f64) -> bool {
    let dx = x - o.x;
    let dy = y - o.y;
    (dx * o.ux + dy * o.uy).abs() < o.hu + margin && (dy * o.ux - dx * o.uy).abs() < o.hv + margin
}

// Is the house named (x, y) the one in the hand, being moved? A look goes through it, and it does not stand in its own way.
fn moving(x: f64, y: f64, skip: Option<(f64, f64)>) -> bool {
    match skip {
        Some(v) => v.0 == x && v.1 == y,
        None => false,
    }
}

// The house of the listed chunks `along` whose footprint holds (x, y).
fn standing(chunks: &Chunks, along: &[usize], x: f64, y: f64, skip: Option<(f64, f64)>) -> Option<Obstacle> {
    for i in 0..along.len() {
        for o in chunks.list[along[i]].houses.iter() {
            if o.house && o.civic != sites::SHED && !moving(o.lot_x, o.lot_y, skip) && inside(o, x, y, 0.0) {
                return Some(*o);
            }
        }
    }
    None
}

// The house of the listed chunks `along` on the lot at (lx, ly).
fn of_lot(chunks: &Chunks, along: &[usize], lx: f64, ly: f64, skip: Option<(f64, f64)>) -> Option<Obstacle> {
    for i in 0..along.len() {
        for o in chunks.list[along[i]].houses.iter() {
            if o.house && o.lot_x == lx && o.lot_y == ly && !moving(o.lot_x, o.lot_y, skip) {
                return Some(*o);
            }
        }
    }
    None
}

// A building that no line removes: an outpost's, an airfield's hangar or tower, a wall.
fn stays(o: &Obstacle) -> bool {
    !o.house || worldgen::civic::fixed(o.civic)
}

// A house as a thing to aim at: its middle, and how far its box reaches; `n` is 1 for one that stays.
fn house_thing(o: &Obstacle) -> Thing {
    Thing { kind: edits::HOUSE, x: o.x, y: o.y, cx: edits::chunk_of(o.x), cy: edits::chunk_of(o.y), n: if stays(o) { 1 } else { 0 }, r: (o.hu * o.hu + o.hv * o.hv).sqrt(), z0: o.z0, top: o.top + o.rise }
}

// What the ray meets in the open houses `shown` (their chunk's slot and their place in it) before `stop`: a piece first, else the
// floor or the wall that `wall_at` names, the house that stops it. The pieces are the copies', the walls what is shown.
// None: the aim of edit mode, and a house along the way is still to be furnished (Copies::ready).
fn look_indoors(game: &mut Game, copies: &mut Copies, shown: &Vec<(usize, usize)>, wall_at: Option<(usize, usize)>, eye: [f64; 3], end: [f64; 3], stop: f64, reach: f64) -> Option<Option<(f64, Met)>> {
    // the houses that the look enters near enough
    let mut near: Vec<(usize, usize)> = Vec::new();
    let mut need: Vec<town::HouseSpec> = Vec::new();
    for i in 0..shown.len() {
        let (j, k) = shown[i];
        let h = &game.world.slots[j].open[k];
        let (pa, pf) = housewalk::to_local(&h.spec, eye[0], eye[1]);
        let (qa, qf) = housewalk::to_local(&h.spec, end[0], end[1]);
        let entered = indoors::house_along(h, [pa, pf, eye[2]], [qa, qf, end[2]]) * reach;
        if entered <= ROOMS_SEEN.min(stop) {
            near.push((j, k));
            need.push(h.spec);
        }
    }
    if copies.paced {
        // (and the house whose wall or floor is met: a piece in the hand is put there by its plan)
        if let Some((j, k)) = wall_at {
            if !near.contains(&(j, k)) {
                need.push(game.world.slots[j].open[k].spec);
            }
        }
        if !copies.ready(&game.world, &need) {
            return None;
        }
    }
    let mut best: Option<(f64, Met)> = None;
    for i in 0..near.len() {
        let (j, k) = near[i];
        let h = &game.world.slots[j].open[k];
        let (pa, pf) = housewalk::to_local(&h.spec, eye[0], eye[1]);
        let (qa, qf) = housewalk::to_local(&h.spec, end[0], end[1]);
        let (from, to) = ([pa, pf, eye[2]], [qa, qf, end[2]]);
        let spec = h.spec;
        let through = if copies.without_at == (spec.lcx, spec.lcy) { copies.without.clone() } else { Vec::new() };
        let slot = match copies.get(&game.world, &spec) {
            Some(v) => v,
            None => continue,
        };
        if let Some((t, n)) = indoors::piece_along(slot, from, to, &through) {
            let d = t * reach;
            let nearer = match &best {
                Some(b) => d < b.0,
                None => d <= stop + 0.01,
            };
            if nearer {
                let p = [eye[0] + (end[0] - eye[0]) * t, eye[1] + (end[1] - eye[1]) * t, eye[2] + (end[2] - eye[2]) * t];
                best = Some((d, indoors::on_piece(slot, n, p)));
            }
        }
    }
    if best.is_some() {
        return Some(best);
    }
    let (j, k) = match wall_at {
        Some(v) => v,
        None => return Some(None),
    };
    let t = stop / reach;
    let p = [eye[0] + (end[0] - eye[0]) * t, eye[1] + (end[1] - eye[1]) * t, eye[2] + (end[2] - eye[2]) * t];
    Some(indoors::surface(&game.world.slots[j].open[k], p).map(|m| (stop, m)))
}

// The ray through the middle of the view: the first thing of `kind` (None: any that has a name) before the ground and the houses, else
// the house it meets, else the thing nearest to where it meets the ground. `skip`: the house being moved. `rooms`: the pieces of the
// open houses are met too, and what the look ends on indoors is told.
fn look(game: &mut Game, chunks: &mut Chunks, kind: Option<u8>, eye: [f64; 3], dir: [f64; 3], reach: f64, skip: Option<(f64, f64)>, rooms: Option<&mut Copies>) -> Option<Seen> {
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
    let mut wall: Option<Obstacle> = None; // the box of the house that stops the look
    let mut wall_at: Option<(usize, usize)> = None; // and the open house, if it is its rooms' walls or floors that do
    let mut open_seen: Vec<(usize, usize)> = Vec::new(); // the open houses the ray goes by
    let end = at(eye, dir, reach);
    let line = [end[0] - eye[0], end[1] - eye[1], end[2] - eye[2]];
    for i in 0..along.len() {
        let c = &chunks.list[along[i]];
        for k in 0..c.houses.len() {
            let o = &c.houses[k];
            if o.house && moving(o.lot_x, o.lot_y, skip) {
                continue;
            }
            // an open house hides with its roof here, with its walls below
            let roof_only = game.world.houses && game.world.opened(o);
            let f = crate::collide::sight_enter(o, eye, line, roof_only);
            if f > 0.0 && f <= 1.0 && f * reach < house {
                house = f * reach;
                wall = Some(*o);
                wall_at = None;
            }
            // (a house can be listed here and be another chunk's)
            if roof_only && o.civic != sites::SHED {
                if let Some(j) = game.world.get(o.own_cx, o.own_cy) {
                    let open = &game.world.slots[j].open;
                    for n in 0..open.len() {
                        if open[n].spec.lcx == o.lot_x && open[n].spec.lcy == o.lot_y && !open_seen.contains(&(j, n)) {
                            open_seen.push((j, n));
                        }
                    }
                }
            }
        }
        if game.world.houses {
            if let Some(j) = game.world.get(c.cx, c.cy) {
                let open = &game.world.slots[j].open;
                for k in 0..open.len() {
                    if open[k].spec.civic == sites::SHED || moving(open[k].spec.lcx, open[k].spec.lcy, skip) {
                        continue; // a shed is itself a thing to aim at
                    }
                    if !open_seen.contains(&(j, k)) {
                        open_seen.push((j, k));
                    }
                }
            }
        }
    }
    for i in 0..open_seen.len() {
        let (j, k) = open_seen[i];
        let h = &game.world.slots[j].open[k];
        let f = h.sight(eye, end);
        if f < 1.0 && f * reach < house {
            house = f * reach;
            wall = Some(town::house_obstacle(&h.spec));
            wall_at = Some((j, k));
        }
    }
    let mut stop = ground.min(house);
    let mut indoor: Option<Met> = None;
    if let Some(copies) = rooms {
        let at_wall = if house <= ground { wall_at } else { None };
        if let Some((d, met)) = look_indoors(game, copies, &open_seen, at_wall, eye, end, stop, reach)? {
            if met.piece.is_some() {
                stop = d;
                house = d;
                ground = ground.max(d + 1.0);
                wall = Some(town::house_obstacle(&met.house));
            }
            indoor = Some(met);
        }
    }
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
    // the house aimed at: the one whose wall or roof stops the look, else the one whose floor or furniture it ends on
    let mut hit = if house < ground { wall } else { None };
    if hit.is_none() && ground < reach {
        let p = at(eye, dir, ground);
        hit = standing(chunks, &along, p[0], p[1], skip);
    }
    if let Some(o) = hit {
        if o.house && o.civic == sites::SHED {
            hit = None;
        } else if o.rooftop {
            // what stands on a roof is that house's, and what is overhead beside one (a station's canopy) is its lot's
            hit = standing(chunks, &along, o.x, o.y, skip).or_else(|| of_lot(chunks, &along, o.lot_x, o.lot_y, skip)).or(Some(o));
        }
    }
    if thing.is_none() && wanted(edits::HOUSE) {
        thing = hit.map(|o| house_thing(&o));
    }
    if thing.is_none() && hit.is_none() && ground < house && kind != Some(NOTHING) {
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
    // (a thing before the piece or the wall is what was met)
    if thing.is_some() && best.is_some() {
        indoor = None;
    }
    if indoor.map_or(false, |m| m.piece.is_some()) && best.is_none() {
        thing = None;
    }
    Some(Seen { thing: thing, point: point, house: house < ground, hit: hit, indoor: indoor })
}

// A command's look: as far as typing reaches, and it builds what it needs.
fn look_now(game: &mut Game, chunks: &mut Chunks, kind: Option<u8>, eye: [f64; 3], dir: [f64; 3], rooms: Option<&mut Copies>) -> Seen {
    chunks.allow = u32::MAX;
    match look(game, chunks, kind, eye, dir, REACH, None, rooms) {
        Some(s) => s,
        None => Seen { thing: None, point: None, house: false, hit: None, indoor: None },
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
            if inside(o, x, y, gap) {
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

pub(crate) fn sky() -> String {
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

// A house in the hand, or one named without its place: how large it is and how it will turn where it would stand.
#[derive(Clone, Copy)]
pub(crate) struct Footing {
    pub(crate) w: f64,
    pub(crate) d: f64,
    pub(crate) own: Option<f64>, // the turn it keeps, degrees; None: it faces you, to the nearest `step`
    pub(crate) add: f64,         // what the wheel has added
    pub(crate) step: f64,
    pub(crate) skip: Option<(f64, f64)>, // the house being moved
}

impl Footing {
    // The turn of its line at (x, y).
    pub(crate) fn turn(&self, eye: [f64; 3], x: f64, y: f64) -> f64 {
        let from = match self.own {
            Some(v) => v,
            None => (facing(eye, x, y) / self.step).round() * self.step,
        };
        (from + self.add) % 360.0
    }

    // Its footprint at (x, y), as a box.
    fn footprint(&self, eye: [f64; 3], x: f64, y: f64) -> Obstacle {
        let a = self.turn(eye, x, y) * (3.141592653589793 / 180.0);
        let mut o = Obstacle::new(KIND_BOX);
        o.x = x;
        o.y = y;
        o.ux = -js_sin(a);
        o.uy = js_cos(a);
        o.hu = self.w * 0.5;
        o.hv = self.d * 0.5;
        o
    }
}

// Do two boxes' footprints meet? (They do not if they are apart along one of the four directions of their sides.)
fn boxes_meet(a: &Obstacle, b: &Obstacle) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let axes = [[a.ux, a.uy], [-a.uy, a.ux], [b.ux, b.uy], [-b.uy, b.ux]];
    for k in 0..4 {
        let (x, y) = (axes[k][0], axes[k][1]);
        let of = |o: &Obstacle| (x * o.ux + y * o.uy).abs() * o.hu + (y * o.ux - x * o.uy).abs() * o.hv;
        if (dx * x + dy * y).abs() > of(a) + of(b) {
            return false;
        }
    }
    true
}

// Where a house would be put by what a look met: on the ground there, or, at a house, the first place on the way back to the eye where
// all of its footprint is free. None: a listing for that may not be built yet.
fn house_spot(w: &mut World, chunks: &mut Chunks, seen: &Seen, eye: [f64; 3], f: &Footing) -> Option<Result<(f64, f64), String>> {
    let hit = match seen.point {
        Some(v) => v,
        None => return Some(Err(sky())),
    };
    if !seen.house {
        return Some(Ok((hit[0].round(), hit[1].round())));
    }
    let dx = eye[0] - hit[0];
    let dy = eye[1] - hit[1];
    let d = (dx * dx + dy * dy).sqrt();
    let mut s = 0.0;
    while s < d {
        let (x, y) = ((hit[0] + dx / d * s).round(), (hit[1] + dy / d * s).round());
        // (a chunk's listing has every house that reaches near it)
        let i = chunks.try_get(w, edits::chunk_of(x), edits::chunk_of(y))?;
        let here = f.footprint(eye, x, y);
        // (every box: a hangar, a tower and an outpost's wall take room too)
        if !chunks.list[i].houses.iter().any(|o| !(o.house && moving(o.lot_x, o.lot_y, f.skip)) && boxes_meet(&here, o)) {
            return Some(Ok((x, y)));
        }
        s += 10.0;
    }
    Some(Err(String::from("you are looking at a house: no room for it there")))
}

pub(crate) fn step_back() -> String {
    String::from("you are standing there: step back")
}

const BOAT_REACH: f64 = 100.0; // about half the longer boat

// Where the player stands, or the car he drives or the plane he sits in on the ground, and how far round that it reaches. None: in
// the air. (With the free camera the figure stays where it was left.)
pub(crate) fn stands(game: &Game) -> Option<(f64, f64, f64)> {
    let (x, y) = (game.ch.x, game.ch.y);
    if game.driving() {
        return Some((x, y, (HALF_LENGTH * HALF_LENGTH + HALF_WIDTH * HALF_WIDTH).sqrt()));
    }
    if game.boating() {
        return Some((x, y, BOAT_REACH));
    }
    if game.aboard() {
        return if game.ch.z - game.world.base(x, y).0 > PLANE_CLEAR { None } else { Some((x, y, PLANE_ROUND)) };
    }
    Some((x, y, BODY_RADIUS))
}

// Is the player, or the eye (a flying camera), in the house of a box: then neither a click nor a bare `remove` takes it from round him.
pub(crate) fn holds_player(game: &Game, o: &Obstacle) -> bool {
    let eye = game.view().0;
    if inside(o, eye[0], eye[1], 0.0) && eye[2] < o.top + o.rise && eye[2] > o.z0 {
        return true;
    }
    match stands(game) {
        Some((x, y, margin)) => inside(o, x, y, margin) && game.ch.z < o.top + o.rise && game.ch.z > o.z0 - 60.0,
        None => false,
    }
}

// Before the edits change while playing: no house may rise where the player is. What else stands under one is moved by `make_way`.
fn raised(game: &mut Game, e: &Edits) -> Result<Raised, String> {
    let r = Raised::new(game.world.cache.edits.clone(), e.clone());
    if let Some((x, y, margin)) = stands(game) {
        if r.over(&mut game.world, x, y, margin).is_some() {
            return Err(step_back());
        }
    }
    Ok(r)
}

// Nothing that moves is left shut in a new house: the cars the player left and the animals go beside it. (The zombies and the dead are
// survival's, survive.rs `follow_houses`.)
fn make_way(game: &mut Game, r: &Raised) {
    if let Some(c) = game.cars.as_mut() {
        c.make_way(&mut game.world, r);
    }
    if let Some(s) = game.survival.as_mut() {
        s.wildlife.make_way(&mut game.world, r);
    }
}

// The end of the answer to a house placed: what goes with it.
fn goes(n: usize) -> String {
    if n == 0 {
        String::new()
    } else if n == 1 {
        String::from(", and 1 thing that stood there goes")
    } else {
        format!(", and {} things that stood there go", n)
    }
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
        Editor { lines: Vec::new(), file: String::new(), known: Vec::new(), past: Vec::new(), saved: Vec::new(), ids: 0, sealed: false, chunks: Chunks::new(), copies: Copies::new() }
    }

    // The file the game started with (editfile::from_env): its path and its text, which parses.
    pub fn open(&mut self, path: &str, text: &str) {
        *self = Editor::new();
        for line in text.lines() {
            self.lines.push(String::from(line));
        }
        self.file = String::from(path);
        // as it is on disk: the lines lose its CRs
        self.known.push((String::from(path), String::from(text)));
    }

    fn known_at(&self, path: &str) -> Option<usize> {
        for i in 0..self.known.len() {
            if self.known[i].0 == path {
                return Some(i);
            }
        }
        None
    }

    // How many houses are kept furnished (the checks).
    pub fn kept_houses(&self) -> usize {
        self.copies.len()
    }

    // The kept listings, and dropping them (for the checks: what is kept must not change an answer).
    pub fn listed(&self) -> &Chunks {
        &self.chunks
    }

    pub fn forget(&mut self) {
        self.chunks = Chunks::new();
        self.copies = Copies::new();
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
    pub(crate) fn here(&self, game: &Game) -> Result<(), String> {
        if self.lines.len() == 0 {
            return Ok(());
        }
        let e = parsed(&self.lines)?;
        if e.world != seed_name(game.world.seed_idx) || e.organic != game.world.organic {
            return Err(format!("the edits are for {} {}, this is {} {}: no editing here", e.world, towns(e.organic), seed_name(game.world.seed_idx), towns(game.world.organic)));
        }
        Ok(())
    }

    // A new text, if it parses; `done` says what it did.
    pub(crate) fn change(&mut self, game: &mut Game, lines: Vec<String>, done: String) -> Result<String, String> {
        let e = parsed(&lines)?;
        let r = raised(game, &e)?;
        if self.rises_in_room(game, &e) {
            return Err(step_back());
        }
        let left = indoors::left_behind(&mut game.world, &e);
        let done = if left == 0 { done } else { format!("{}; {} line{} of furniture {} for the house as it was", done, left, if left == 1 { "" } else { "s" }, if left == 1 { "was" } else { "were" }) };
        let old = std::mem::replace(&mut self.lines, lines);
        self.ids += 1;
        self.past.push(Step { lines: old, id: self.ids, done: done.clone() });
        game.world.change_edits(e);
        make_way(game, &r);
        Ok(format!("{} ({})", done, self.not_saved()))
    }

    // The text without the lines numbered in `out`, and with `add` at its end; the first edit writes the `world` line before it.
    pub(crate) fn with(&self, game: &Game, out: &[u32], add: Option<&str>) -> Vec<String> {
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

    pub(crate) fn line_text(&self, n: u32) -> String {
        String::from(self.lines[(n - 1) as usize].trim())
    }

    // A command's look that meets what stands in the rooms.
    pub(crate) fn look_rooms(&mut self, game: &mut Game, chunks: &mut Chunks, kind: Option<u8>, eye: [f64; 3], dir: [f64; 3]) -> Seen {
        let mut copies = std::mem::replace(&mut self.copies, Copies::new());
        let rooms = if game.world.houses { Some(&mut copies) } else { None };
        let seen = look_now(game, chunks, kind, eye, dir, rooms);
        self.copies = copies;
        seen
    }

    fn place(&mut self, game: &mut Game, chunks: &mut Chunks, w: &[&str], eye: [f64; 3], dir: [f64; 3]) -> Result<String, String> {
        self.here(game)?;
        let fixed = if w.len() > 1 && (w[1] == "tree" || w[1] == "car" || w[1] == "house") { 3 } else { 2 };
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
        let typed = probe(game, &line)?;
        if typed.pieces_placed.len() > 0 {
            return self.place_piece(game, chunks, &words, typed.pieces_placed[0], has_xy, eye, dir);
        }
        let p = outdoor(game, &line)?;
        refused(game, p.kind)?;
        let (mut x, mut y) = (p.x, p.y);
        if !has_xy {
            let seen = look_now(game, chunks, None, eye, dir, None);
            let at = if p.kind == edits::HOUSE {
                let (wide, deep) = p.dimensions();
                let own = if words.contains(&"turn") { Some(p.turn) } else { None };
                let foot = Footing { w: wide, d: deep, own: own, add: 0.0, step: 1.0, skip: None };
                match house_spot(&mut game.world, chunks, &seen, eye, &foot) {
                    Some(v) => v?,
                    None => return Err(sky()),
                }
            } else {
                spot(chunks, &seen, eye, p.kind)?
            };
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
        let going = self.going(game, chunks, &out)?;
        let lines = self.with(game, &[], Some(&out));
        self.change(game, lines, format!("{}: adds 1{}", out, goes(going)))
    }

    // How many of the things that are there a house of `line` would take. 0 for what is not a house.
    fn going(&self, game: &mut Game, chunks: &mut Chunks, line: &str) -> Result<usize, String> {
        let p = outdoor(game, line)?;
        if p.kind != edits::HOUSE {
            return Ok(0);
        }
        let e = parsed(&self.lines)?;
        let list = things::under_house(&mut game.world, chunks, &p);
        let mut n = 0;
        for i in 0..list.len() {
            let t = list[i];
            // (not what the file placed: that stays)
            if placed_by(&e, &t).is_none() && (t.kind == edits::BUSH || shown(game, &t)) {
                n += 1;
            }
        }
        Ok(n)
    }

    // Takes one thing that was looked at: its `place` line, or a `remove` line that takes it alone if it can.
    fn take(&mut self, game: &mut Game, chunks: &mut Chunks, t: Thing) -> Result<String, String> {
        if t.kind == edits::HOUSE && t.n != 0 {
            return Err(String::from("that building is part of a larger thing and stays"));
        }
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
            let seen = self.look_rooms(game, chunks, None, eye, dir);
            if let Some(m) = seen.indoor {
                if seen.thing.is_none() && m.piece.is_some() {
                    return self.take_piece(game, &m);
                }
            }
            // the house one is in is not taken from round one
            if let (Some(t), Some(o)) = (seen.thing, seen.hit) {
                if t.kind == edits::HOUSE && t.n == 0 && holds_player(game, &o) {
                    return Err(step_back());
                }
            }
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
        let typed = probe(game, &test)?;
        if typed.pieces_gone.len() > 0 {
            return self.remove_pieces(game, chunks, w, typed.pieces_gone[0], has_xy, eye, dir);
        }
        let r = typed.removals[0];
        refused(game, r.kind)?;
        let within = w.len() > first;
        if r.kind == edits::ALL && !within {
            return Err(String::from("remove all needs within R"));
        }
        let (mut x, mut y) = (r.x, r.y);
        if !has_xy {
            let seen = self.look_rooms(game, chunks, if within { None } else { Some(r.kind) }, eye, dir);
            if !within {
                if let Some(t) = seen.thing {
                    return self.take(game, chunks, t);
                }
                if let Some(said) = self.meant_indoors(r.kind, &seen) {
                    return Err(said);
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
            if r.kind == edits::HOUSE && things::fixed_within(&mut game.world, x, y, r.r) {
                return Err(format!("{}: takes nothing, no line added; an outpost's building, hangar or tower stays", line));
            }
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
        let seen = self.look_rooms(game, chunks, None, eye, dir);
        self.tell(game, &seen, eye)
    }

    // What a look met, in words.
    fn tell(&self, game: &Game, seen: &Seen, eye: [f64; 3]) -> Result<String, String> {
        let far = |x: f64, y: f64| metres_from(eye, x, y);
        if let Some(m) = seen.indoor {
            if seen.thing.is_none() && m.piece.is_some() {
                let p = seen.point.unwrap_or(eye);
                return Ok(self.tell_piece(game, &m, far(p[0], p[1])));
            }
        }
        if let Some(t) = seen.thing {
            if t.kind == edits::HOUSE && t.n != 0 {
                return Ok(format!("a building at {} {}, {} m away: an outpost's, a hangar or a tower, it stays", t.x.round(), t.y.round(), far(t.x, t.y)));
            }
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
        let n = self.past.len();
        if n == 0 {
            return Err(String::from("nothing to undo"));
        }
        let e = parsed(&self.past[n - 1].lines)?;
        let r = raised(game, &e)?;
        if self.rises_in_room(game, &e) {
            return Err(step_back());
        }
        let step = self.past.pop().unwrap();
        self.lines = step.lines;
        game.world.change_edits(e);
        make_way(game, &r);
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
        let known = self.known_at(&path);
        // a file that is gone is written anew; one that cannot be read counts as changed
        if !over && std::fs::metadata(path.as_str()).is_ok() {
            let i = match known {
                Some(i) => i,
                None => return Err(format!("{} is there already and was neither read nor written: save {} over", path, path)),
            };
            let same = match std::fs::read_to_string(path.as_str()) {
                Ok(now) => now == self.known[i].1,
                Err(_) => false,
            };
            if !same {
                return Err(format!("{} was changed outside the game: save {} over replaces it", path, path));
            }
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
        match known {
            Some(i) => self.known[i].1 = text,
            None => self.known.push((path.clone(), text)),
        }
        self.file = path.clone();
        let e = parsed(&self.lines)?;
        let n = e.removals.len() + e.places.len() + e.pieces_gone.len() + e.pieces_placed.len();
        Ok(format!("saved {} edit{} to {}", n, if n == 1 { "" } else { "s" }, path))
    }

    fn count(&self) -> Result<String, String> {
        let e = parsed(&self.lines)?;
        let file = if self.file.len() == 0 { String::from("no file yet") } else { format!("file {}", self.file) };
        let removes = e.removals.len() + e.pieces_gone.len();
        let places = e.places.len() + e.pieces_placed.len();
        let n = removes + places;
        Ok(format!("{} edit{} ({} remove, {} place lines), {}, {}", n, if n == 1 { "" } else { "s" }, removes, places, self.not_saved(), file))
    }

    // ---- the pointer's way in (pointer.rs) ----

    // The pointer's look, no farther than `reach`, with the kept listings and at most one more built: None until they are all there.
    // `held`: the kind in the hand. With one no thing is looked for, and the second value is where it would be put, or why it cannot be.
    // `foot`: a house in the hand. `piece`: a piece of furniture is in the hand: no thing and no place outdoors is looked for. With
    // an empty hand or a piece the look meets what stands in the rooms, and furnishes at most one house a call (Copies::ready);
    // the pieces named in `copies.without` are looked through.
    pub(crate) fn point(&mut self, game: &mut Game, eye: [f64; 3], dir: [f64; 3], reach: f64, held: Option<u8>, foot: Option<Footing>, piece: bool) -> Option<(Seen, Result<(f64, f64), String>)> {
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.keep(&game.world, eye[0], eye[1]);
        chunks.allow = 1;
        let kind = if piece { Some(NOTHING) } else { held.map(|_| NOTHING) };
        let met = game.world.houses && (piece || held.is_none());
        let mut out = None;
        self.copies.paced = true;
        let rooms = if met { Some(&mut self.copies) } else { None };
        if let Some(seen) = look(game, &mut chunks, kind, eye, dir, reach, foot.and_then(|f| f.skip), rooms) {
            let put = match foot {
                _ if piece => Some(Ok((0.0, 0.0))),
                Some(f) => house_spot(&mut game.world, &mut chunks, &seen, eye, &f),
                None => Some(spot(&chunks, &seen, eye, held.unwrap_or(edits::ROCK))),
            };
            if let Some(p) = put {
                out = Some((seen, p));
            }
        }
        self.copies.paced = false;
        self.copies.without.clear();
        self.chunks = chunks;
        out
    }

    // May the world shown be edited? (The text may be for another.)
    pub(crate) fn may_edit(&self, game: &Game) -> Result<(), String> {
        self.here(game)
    }

    // `hit`: the box of the house aimed at.
    pub(crate) fn click_remove(&mut self, game: &mut Game, thing: Option<Thing>, point: Option<[f64; 3]>, hit: Option<Obstacle>) -> Result<String, String> {
        if let (Some(t), Some(o)) = (thing, hit) {
            if t.kind == edits::HOUSE && t.n == 0 && holds_player(game, &o) {
                return Err(step_back());
            }
        }
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.allow = u32::MAX;
        let said = self.remove_seen(game, &mut chunks, thing, point);
        self.chunks = chunks;
        said
    }

    // A `place` line with its X and Y (and a turn, for what takes one), as typed: nothing is looked for.
    pub(crate) fn click_place(&mut self, game: &mut Game, line: &str) -> Result<String, String> {
        let w: Vec<&str> = line.split_whitespace().collect();
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.allow = u32::MAX;
        let said = self.place(game, &mut chunks, &w, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
        self.chunks = chunks;
        said
    }

    // A placed thing put elsewhere: its line is replaced where it stands (a note after it stays), so that one `undo` brings it back.
    pub(crate) fn click_move(&mut self, game: &mut Game, from: Thing, line: &str) -> Result<String, String> {
        self.here(game)?;
        let kind = outdoor(game, line)?.kind;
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
        let mut chunks = std::mem::replace(&mut self.chunks, Chunks::new());
        chunks.allow = u32::MAX;
        let going = self.going(game, &mut chunks, line);
        self.chunks = chunks;
        self.change(game, lines, format!("{}: moved from {} {}{}", line, from.x.round(), from.y.round(), goes(going?)))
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

// For the checks: what a look with an empty hand meets (the thing, where it ends, the house's box) with the pieces of the rooms met,
// or without them; and whether it was a piece.
pub fn looked(game: &mut Game, eye: [f64; 3], dir: [f64; 3], rooms: bool) -> (String, bool, Option<[f64; 3]>) {
    let mut chunks = Chunks::new();
    let mut copies = Copies::new();
    let seen = look_now(game, &mut chunks, None, eye, dir, if rooms { Some(&mut copies) } else { None });
    let thing = seen.thing.map(|t| (t.kind, t.x, t.y));
    let hit = seen.hit.map(|o| (o.x, o.y, o.z0));
    let piece = seen.indoor.map_or(false, |m| m.piece.is_some());
    (format!("{:?} {:?} {:?}", thing, seen.point, hit), piece, seen.point)
}

// What there is along `dir` (of length 1), in words, and how far it is (level; infinite: the sky). For a report: it has listings of its own,
// since those the editor keeps decide when edit mode's aim is ready, and a report must leave the game as it was.
pub fn glance(game: &mut Game, eye: [f64; 3], dir: [f64; 3]) -> (String, f64) {
    let mut chunks = Chunks::new();
    let seen = look_now(game, &mut chunks, None, eye, dir, None);
    let far = match (&seen.thing, &seen.point) {
        // (a house's middle is behind the wall one sees: what stands between them is nearer)
        (Some(t), _) if t.kind != edits::HOUSE => Some((t.x, t.y)),
        (_, Some(p)) => Some((p[0], p[1])),
        (Some(t), None) => Some((t.x, t.y)),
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
