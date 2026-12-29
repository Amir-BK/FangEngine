// A house of one's own (survival::framing, worldlib's survive_raise.rs, frames.rs, cellways.rs): what its pieces cost and bear; planned, fed
// and hammered with the keys, and taken down again; what stops sight, shots and bodies, and what does not; its door, that opens, shuts and
// is barred; that zombies come in at an open door, round the house if need be, and beat down what is shut, and that none gets through a
// wall; axes and bullets; that whatever is pressed nothing is lost or made; and all of it kept in the text of a base and from one life to
// the next.

use fang::batch::Batch;
use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_B, KEY_E, KEY_RESTART, KEY_T, KEY_UP};
use fang::math::{atan2, cos, sin};
use survival::blast;
use survival::building::{self, SIDE};
use survival::foe;
use survival::framing::{self, BARRED, DECK, DOORWAY, FAR_SIDE, FLOOR, HUNG, OPEN, PLATED, WALL, WINDOW};
use survival::item::{self, ItemId};
use survival::mode::HARDCORE;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::structure::MAX_PARTS;
use survival::weapon;
use worldlib::blocks::{Blocks, Built, Plan};
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, seen, survival, survival_mut, Check};

const USED: [ItemId; 4] = [item::WOOD, item::NAILS, item::SCRAP, item::TAPE];

pub(crate) fn start() -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = HARDCORE;
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    calm(&mut g, 0, 0, 0.0, 60);
    let s = survival_mut(&mut g);
    s.bag.clear();
    s.loot.ground.clear();
    s.bag.add(item::TACTICAL_PACK, 1);
    g
}

// Frames in which nobody is about and the player neither tires nor starves; the camera keeps this tilt.
pub(crate) fn calm(g: &mut Game, keys: u64, buttons: u8, tilt: f32, frames: u32) {
    for _n in 0..frames {
        let s = survival_mut(g);
        s.foes.list.clear();
        s.needs = Needs::new();
        g.boom.tilt = tilt;
        frame(g, &input(keys, buttons));
    }
}

pub(crate) fn put(g: &mut Game, x: f64, y: f64, fx: f64, fy: f64) {
    let yaw = atan2(-fx as f32, -fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.stand(x, y, 1.0e6);
    g.boom = Boom::new(yaw);
    calm(g, 0, 0, 0.0, 3);
}

// Turns the view until the crosshair is on a piece that stands (it is over the shoulder, so not where the figure looks).
pub(crate) fn look(g: &mut Game, tilt: f32) -> bool {
    let yaw = g.boom.yaw;
    for n in 0..24 {
        g.boom.yaw = yaw + 0.05 * ((n / 2) as f32) * if n % 2 == 0 { 1.0 } else { -1.0 };
        calm(g, 0, 0, tilt, 4);
        if survival(g).raise.piece.is_some() {
            return true;
        }
    }
    false
}

pub(crate) fn give(g: &mut Game, wood: u16, nails: u16, scrap: u16, tape: u16) -> bool {
    let b = &mut survival_mut(g).bag;
    let n = b.add(item::WOOD, wood) + b.add(item::NAILS, nails) + b.add(item::SCRAP, scrap) + b.add(item::TAPE, tape);
    n == wood + nails + scrap + tape
}

// So many of a thing there are: in the bag, on the ground, brought to plans, and in what stands.
pub(crate) fn counts(g: &Game) -> [u32; 4] {
    let mut out = [0; 4];
    let s = survival(g);
    for (n, id) in USED.iter().enumerate() {
        out[n] = s.bag.count(*id) + s.loot.ground.iter().filter(|t| t.stack.item == *id).map(|t| t.stack.count as u32).sum::<u32>();
        for p in g.world.blocks.plans.iter() {
            out[n] += p.brought().iter().filter(|m| m.0 == *id).map(|m| m.1 as u32).sum::<u32>();
        }
        for b in g.world.blocks.list.iter() {
            for k in 0..framing::stage_of(b.kind) {
                out[n] += framing::stage(framing::kind_of(b.kind), k).parts.iter().filter(|p| p.item == *id).map(|p| p.count as u32).sum::<u32>();
            }
        }
    }
    out
}

// Level open ground near the figure.
pub(crate) fn field(g: &Game) -> Option<(f64, f64)> {
    let mut scratch = Vec::new();
    for ring in 0..40 {
        for k in 0..16 {
            let a = (k as f32) * 0.3927;
            let far = 60.0 + 40.0 * (ring as f64);
            let (x, y) = (((g.ch.x + (cos(a) as f64) * far) / SIDE).round() * SIDE, ((g.ch.y + (sin(a) as f64) * far) / SIDE).round() * SIDE);
            if !g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                continue;
            }
            let z = g.world.footing(x, y);
            let level = (0..169).all(|n| (g.world.footing(x + SIDE * ((n % 13 - 6) as f64), y + SIDE * ((n / 13 - 6) as f64)) - z).abs() < 7.0);
            g.world.obstacles_near(x, y, 260.0, &mut scratch);
            if level && z > g.world.water(x, y) + 1.0 && scratch.is_empty() {
                return Some((x, y));
            }
        }
    }
    None
}

pub(crate) fn piece(g: &Game, kind: u8, stage: u8, x: f64, y: f64, across: bool, z: f64) -> Built {
    let ground = g.world.footing(x, y);
    Built { kind: framing::code(kind, stage), x: x, y: y, ux: if across { 0.0 } else { 1.0 }, uy: if across { 1.0 } else { 0.0 }, z: z, foot: ground.min(z) - 2.0, turn: 0, over: Blocks::is_over(z, ground), left: 1.0, hid: 0 }
}

// A hut of three tiles by three about (x, y): the doorway is in the east wall (x + 60), the window in the west one. How many pieces stand?
pub(crate) fn hut(g: &mut Game, x: f64, y: f64, walls: u8, door: u8, boards: u8) -> usize {
    g.world.blocks.clear();
    let mut high = -1.0e9f64;
    for n in 0..49 {
        high = high.max(g.world.footing(x - 60.0 + 20.0 * ((n % 7) as f64), y - 60.0 + 20.0 * ((n / 7) as f64)));
    }
    let z = high + framing::RAISED - DECK;
    for i in -1..2 {
        for j in -1..2 {
            let b = piece(g, FLOOR, 1, x + SIDE * (i as f64), y + SIDE * (j as f64), false, z);
            g.world.blocks.add(b);
        }
    }
    let z = z + DECK;
    for k in -1..2 {
        let at = SIDE * (k as f64);
        for side in [-60.0, 60.0] {
            let b = piece(g, WALL, walls, x + at, y + side, false, z);
            g.world.blocks.add(b);
        }
        let b = if k == 0 { piece(g, DOORWAY, door, x + 60.0, y, true, z) } else { piece(g, WALL, walls, x + 60.0, y + at, true, z) };
        g.world.blocks.add(b);
        let b = if k == 0 { piece(g, WINDOW, 1 + boards, x - 60.0, y, true, z) } else { piece(g, WALL, walls, x - 60.0, y + at, true, z) };
        g.world.blocks.add(b);
    }
    g.world.blocks.list.len()
}

pub(crate) fn door(g: &Game) -> Built {
    g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == DOORWAY).copied().unwrap_or(g.world.blocks.list[0])
}

pub(crate) fn set_door(g: &mut Game, stage: u8, turn: u8) {
    if let Some(i) = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == DOORWAY) {
        g.world.blocks.become_kind(i, framing::code(DOORWAY, stage), turn, 1.0);
    }
}

fn rules(c: &mut Check) {
    let mut good = true;
    let mut last = 0;
    for kind in 0..framing::KINDS {
        for n in 1..=framing::stands(kind) {
            let k = framing::code(kind, n);
            good = good && framing::is(k) && framing::kind_of(k) == kind && framing::stage_of(k) == n && k > last;
            last = k;
            let whole = framing::strength(kind, n);
            good = good && framing::standing(kind, n, whole) == n && framing::standing(kind, n, 0.0) == 0 && framing::standing(kind, n, framing::strength(kind, n - 1)) == n - 1;
            good = good && survival::building::def(k).hp == whole && framing::whole_enough(kind, n, 1.0);
        }
        good = good && !framing::is(framing::code(kind, framing::stands(kind) + 1)) && !framing::is(framing::code(kind, 0));
    }
    c.line(good && !framing::is(0) && !framing::is(2), "every stage of every piece has a number of its own, apart from the cubes', and falls when it is worn that far");
    let of = |id: ItemId| -> u16 { (0..3).map(|n| framing::stage(WALL, n).parts.iter().filter(|p| p.item == id).map(|p| p.count).sum::<u16>()).sum() };
    let wall: Vec<u16> = USED.iter().map(|id| of(*id)).collect();
    let (planks, metal) = (framing::strength(WALL, 2), framing::strength(WALL, 3));
    c.line(planks == 18.0 && metal == 36.0 && framing::strength(FLOOR, 1) == 20.0 && framing::strength(DOORWAY, 1) == 12.0 && wall == vec![4, 10, 2, 1], "a wall takes 4 wood, 10 nails, 2 scrap and a tape in all, and they bear what the plan says");
}

// With the keys and the mouse alone.
fn by_hand(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    put(&mut g, x, y, 1.0, 0.0);
    let had = give(&mut g, 14, 60, 4, 3);
    let before = counts(&g);
    calm(&mut g, KEY_T, 0, 0.5, 1);
    calm(&mut g, 0, 0, 0.5, 20);
    let line = survival(&g).raise_line();
    c.line(had && survival(&g).building.on && !line.1 && line.0.starts_with("Floor"), &format!("T begins to plan, a floor first ({})", line.0));
    let mut ghost = Batch::new();
    survival(&g).draw_raise_spot(g.ox, g.oy, &mut ghost);
    calm(&mut g, 0, BUTTON_LEFT, 0.5, 1);
    calm(&mut g, 0, 0, 0.5, 2);
    let planned = g.world.blocks.plans.len();
    c.line(planned == 1 && ghost.triangle_count() > 0 && counts(&g) == before && survival(&g).bag.count(item::WOOD) == 14 && g.world.blocks.list.is_empty(), "the left button plans it for nothing");
    let at = g.world.blocks.plans.first().map(|p| p.b);
    calm(&mut g, KEY_T, 0, 0.5, 1);
    calm(&mut g, 0, 0, 0.5, 20);
    let off = !survival(&g).building.on;
    let words = survival(&g).use_prompt().unwrap_or_default();
    calm(&mut g, KEY_E, 0, 0.5, 1);
    calm(&mut g, 0, 0, 0.5, 3);
    let brought = g.world.blocks.plans.first().map_or(false, |p| p.ready()) && g.world.blocks.list.is_empty();
    let then = survival(&g).use_prompt().unwrap_or_default();
    c.line(off && words.starts_with("Bring 3 wood") && brought && then == "Hold E: build the floor", &format!("T ends it, and E brings what it takes (\"{}\", \"{}\")", words, then));
    let mut heard = 0;
    let mut long = 0;
    while g.world.blocks.list.is_empty() && long < 400 {
        calm(&mut g, KEY_E, 0, 0.5, 1);
        heard += seen(&g, EventKind::CraftTick);
        long += 1;
    }
    calm(&mut g, 0, 0, 0.5, 2);
    let same = at.map_or(false, |a| g.world.blocks.at(a.x, a.y, a.z).is_some());
    c.line(same && heard >= 3 && long > 100 && counts(&g) == before && g.world.blocks.plans.is_empty(), &format!("held on it is hammered together, in {:.1} s and with {} blows that are heard", (long as f64) / 60.0, heard));
    // a wall on its far edge, and the planks after the studs
    let on = match at {
        Some(a) => a,
        None => return,
    };
    calm(&mut g, KEY_T, 0, 0.3, 1);
    calm(&mut g, 0, 0, 0.3, 2);
    let mut i = input(0, 0);
    i.wheel = 1;
    frame(&mut g, &i);
    calm(&mut g, 0, 0, 0.35, 20);
    let line = survival(&g).raise_line();
    calm(&mut g, 0, BUTTON_LEFT, 0.35, 1);
    calm(&mut g, KEY_T, 0, 0.35, 1);
    calm(&mut g, 0, 0, 0.2, 10);
    let wall = g.world.blocks.plans.first().map(|p| p.b);
    let edge = wall.map_or(false, |w| framing::kind_of(w.kind) == WALL && (w.z - on.top()).abs() < 0.01 && ((w.x - on.x).abs() + (w.y - on.y).abs() - SIDE * 0.5).abs() < 0.01);
    c.line(line.0.starts_with("Wall") && edge, &format!("the wheel goes on to the wall, which stands on an edge of the floor ({})", line.0));
    if let Some(w) = wall {
        put(&mut g, w.x - 40.0, w.y, 1.0, 0.0);
        calm(&mut g, 0, 0, 0.2, 20);
        println!("      before it: {:?}", survival(&g).use_prompt());
    }
    let mut long = 0;
    while g.world.blocks.list.len() < 2 && long < 400 {
        calm(&mut g, KEY_E, 0, 0.2, 1);
        long += 1;
    }
    let studs = g.world.blocks.list.get(1).map_or(0, |b| framing::stage_of(b.kind));
    let more = long;
    while g.world.blocks.list.get(1).map_or(0, |b| framing::stage_of(b.kind)) < 2 && long < 800 {
        calm(&mut g, KEY_E, 0, 0.2, 1);
        long += 1;
    }
    calm(&mut g, KEY_E, 0, 0.2, 200);
    calm(&mut g, 0, 0, 0.2, 3);
    let stage = g.world.blocks.list.get(1).map_or(0, |b| framing::stage_of(b.kind));
    c.line(studs == 1 && stage == 2 && counts(&g) == before && g.world.blocks.plans.is_empty(), &format!("with E held the planks follow on the studs ({:.1} and {:.1} s), the metal does not", (more as f64) / 60.0, ((long - more) as f64) / 60.0));
    let looks = look(&mut g, 0.2);
    let hint = survival(&g).fort_hint();
    calm(&mut g, KEY_T, 0, 0.2, 1);
    calm(&mut g, 0, 0, 0.2, 2);
    let plan = g.world.blocks.plans.len();
    calm(&mut g, KEY_T, 0, 0.2, 1);
    calm(&mut g, 0, 0, 0.2, 2);
    let dropped = g.world.blocks.plans.is_empty();
    calm(&mut g, KEY_T, 0, 0.2, 1);
    calm(&mut g, KEY_E, 0, 0.2, 200);
    calm(&mut g, 0, 0, 0.2, 3);
    let stage = g.world.blocks.list.get(1).map_or(0, |b| framing::stage_of(b.kind));
    c.line(looks && hint == Some("metal on the wall") && plan == 1 && dropped && stage == 3 && counts(&g) == before, "T at the wall plans the metal, T again drops that, and E puts it on");
    // and down again
    // (nothing more goes on the wall that is looked at: so T begins to plan again)
    calm(&mut g, KEY_T, 0, 0.2, 1);
    calm(&mut g, 0, 0, 0.2, 5);
    let mode = survival(&g).building.on;
    calm(&mut g, 0, BUTTON_RIGHT, 0.2, 220);
    calm(&mut g, 0, 0, 0.2, 2);
    let left = g.world.blocks.list.len();
    c.line(mode && left == 1 && counts(&g) == before && survival(&g).bag.count(item::WOOD) == 11, &format!("the right button held takes the wall down stage by stage, for all it cost ({} pieces left)", left));
}

// Several plans, and E held once.
fn on_and_on(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    give(&mut g, 11, 30, 0, 0);
    let _ = hut(&mut g, x, y, 1, 1, 0);
    let list = g.world.blocks.list.clone();
    g.world.blocks.clear();
    for b in list.iter().filter(|b| (b.x - x).abs() < 41.0 && (b.y - y).abs() < 41.0).take(4) {
        g.world.blocks.plans.push(Plan { b: *b, filled: [0; MAX_PARTS], progress: 0.0 });
    }
    put(&mut g, x - 20.0, y - 20.0, 0.7, 0.7);
    let before = counts(&g);
    let _ = calm(&mut g, KEY_E, 0, 0.9, 900);
    calm(&mut g, 0, 0, 0.9, 2);
    c.line(g.world.blocks.list.len() == 3 && g.world.blocks.plans.len() == 1 && counts(&g) == before && survival(&g).bag.count(item::WOOD) == 2, &format!("E held once goes on from plan to plan, as long as there is material for a whole one ({} of 4)", g.world.blocks.list.len()));
}

// A piece chosen in the list beside the bag: that click plans nothing. A doorway gets its door in one go, or it is said what that takes.
fn chosen(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    put(&mut g, x, y, 1.0, 0.0);
    survival_mut(&mut g).raise_begin(DOORWAY);
    calm(&mut g, 0, BUTTON_LEFT, 0.7, 40);
    let none = g.world.blocks.plans.is_empty();
    calm(&mut g, 0, 0, 0.7, 2);
    calm(&mut g, 0, BUTTON_LEFT, 0.7, 1);
    calm(&mut g, KEY_T, 0, 0.7, 1);
    calm(&mut g, 0, 0, 0.7, 2);
    let one = g.world.blocks.plans.len() == 1;
    // from too far off, E says so
    let at = g.world.blocks.plans.first().map_or((0.0, 0.0), |p| (p.b.x, p.b.y));
    put(&mut g, at.0 - 95.0, at.1, 1.0, 0.0);
    calm(&mut g, 0, 0, 0.3, 4);
    calm(&mut g, KEY_E, 0, 0.3, 1);
    let far = survival(&g).fort.notice_left > 0.0 && survival(&g).fort.notice == "Step closer to build it";
    c.line(far, &format!("from too far off E says to step closer ({})", survival(&g).fort.notice));
    put(&mut g, x, y, 1.0, 0.0);
    calm(&mut g, 0, 0, 0.7, 140);
    give(&mut g, 2, 8, 0, 0);
    calm(&mut g, 0, 0, 0.7, 2);
    let mut told = String::new();
    for _n in 0..200 {
        calm(&mut g, KEY_E, 0, 0.7, 1);
        if survival(&g).fort.notice_left > 0.0 {
            told = survival(&g).fort.notice.to_string();
        }
    }
    let bare = g.world.blocks.list.len() == 1 && framing::stage_of(door(&g).kind) == 1;
    // (the words are as the piece's stage has it)
    let right = framing::stage(DOORWAY, 1).parts.iter().filter(|p| p.count > 0).all(|p| told.contains(&format!("{} {}", p.count, item::def(p.item).name.to_lowercase())));
    c.line(none && one && bare && told.starts_with("A door") && right, &format!("the click that chooses a piece plans none, and a doorway says what its door takes ({})", told));
    let _ = g.world.blocks.remove(0);
    give(&mut g, 4, 8, 1, 0);
    survival_mut(&mut g).raise_begin(DOORWAY);
    calm(&mut g, 0, 0, 0.7, 2);
    calm(&mut g, 0, BUTTON_LEFT, 0.7, 1);
    calm(&mut g, KEY_T, 0, 0.7, 1);
    calm(&mut g, 0, 0, 0.7, 2);
    calm(&mut g, KEY_E, 0, 0.7, 400);
    calm(&mut g, 0, 0, 0.7, 2);
    let hung = g.world.blocks.list.len() == 1 && framing::stage_of(door(&g).kind) == HUNG && !door(&g).open();
    c.line(hung, "and with all of it at hand the door follows on its frame");
}

fn stops(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let n = hut(g, x, y, 1, 1, 0);
    c.line(n == 21, &format!("a hut of nine tiles and twelve walls stands, none in the way of another ({})", n));
    let z = door(g).z;
    let mut scratch = Vec::new();
    let mut clear = |g: &Game, a: [f64; 3], b: [f64; 3]| g.world.sight_blocked(a, b, &mut scratch).is_none();
    let (inside, north) = ([x, y, z + 50.0], [x, y + 200.0, z + 50.0]);
    let (west, east) = ([x - 200.0, y, z + 50.0], [x + 200.0, y, z + 50.0]);
    let studs = clear(g, inside, north);
    let through = g.world.blocks.struck(inside, north).0 < 1.0;
    c.line(studs && through, "one sees and shoots through a frame of studs, and an axe meets it");
    let mut good = clear(g, inside, west) && clear(g, inside, east);
    let _ = hut(g, x, y, 2, HUNG, 0);
    good = good && !clear(g, inside, north) && !clear(g, inside, east) && clear(g, inside, west);
    set_door(g, HUNG, OPEN);
    good = good && clear(g, inside, east);
    let mut boards = Vec::new();
    for k in 0..5 {
        let _ = hut(g, x, y, 2, HUNG, k);
        boards.push((0..12).filter(|h| clear(g, [x, y, z + 39.5 + 3.0 * (*h as f64)], [x - 200.0, y, z + 39.5 + 3.0 * (*h as f64)])).count());
    }
    good = good && boards[0] == 12 && boards[4] == 0 && (1..5).all(|k| boards[k] <= boards[k - 1]) && boards[1] > 0;
    c.line(good, &format!("planks and a shut door stop sight and shots, an open one and a window do not, and each board closes some of it ({:?})", boards));
    // in by the door, on foot
    let _ = hut(g, x, y, 2, 1, 0);
    put(g, x + 160.0, y, -1.0, 0.0);
    calm(g, KEY_UP, 0, 0.0, 60);
    let stopped = g.ch.x - x;
    c.line(stopped > -50.0 && stopped < 20.0 && (g.ch.z - z).abs() < 0.5, &format!("one walks in through the doorway and up onto the floor ({:.0} from the middle, {:.1} off it)", stopped, g.ch.z - z));
    calm(g, KEY_UP, 0, 0.0, 60);
    c.line(g.ch.x > x - 58.0 && g.ch.x < x - 40.0, &format!("and is stopped by the window wall ({:.1})", g.ch.x - x));
    for stage in 1..4 {
        let _ = hut(g, x, y, stage, 1, 0);
        put(g, x, y - 160.0, 0.0, 1.0);
        calm(g, KEY_UP, 0, 0.0, 90);
        if g.ch.y > y - 70.0 {
            println!("      stage {}: {:.1}", stage, g.ch.y - y);
            good = false;
        }
    }
    c.line(good, "nobody walks through a wall, of studs or of planks");
    let mut solid = Batch::new();
    let _ = hut(g, x, y, 3, HUNG, 2);
    g.world.blocks.draw(x, y, x, y, &mut solid);
    let still = solid.triangle_count();
    g.world.draw_doors(x, y, x, y, &mut solid);
    c.line(still > 500 && still < 20000 && solid.triangle_count() > still, &format!("it is drawn ({} triangles), and its door with what moves", still));
}

fn doors(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let _ = hut(g, x, y, 2, HUNG, 0);
    put(g, x + 20.0, y, 1.0, 0.0);
    calm(g, 0, 0, 0.0, 10);
    let words = survival(g).use_prompt().unwrap_or_default();
    calm(g, KEY_UP, 0, 0.0, 40);
    let kept = g.ch.x < x + 60.0;
    calm(g, KEY_E, 0, 0.0, 1);
    let sound = seen(g, EventKind::Door);
    calm(g, 0, 0, 0.0, 30);
    let open = door(g).open();
    let out = door(g).turn & FAR_SIDE != 0;
    let d = door(g);
    c.line(words == "Open door" && kept && sound == 1 && open, &format!("E opens the door one could not walk through (\"{}\")", words));
    // (away from who opens it: v grows to the west, where the player is)
    c.line(out == (d.local(g.ch.x, g.ch.y).1 < 0.0), "away from who opens it");
    let then = survival(g).use_prompt().unwrap_or_default();
    calm(g, KEY_E, 0, 0.0, 1);
    calm(g, 0, 0, 0.0, 30);
    let shut = !door(g).open();
    let offer = survival(g).fort_bar_prompt().unwrap_or_default();
    calm(g, KEY_B, 0, 0.0, 1);
    calm(g, 0, 0, 0.0, 30);
    let working = survival(g).fort_progress().map(|p| p.1);
    calm(g, 0, 0, 0.0, 120);
    let barred = framing::stage_of(door(g).kind) == BARRED;
    c.line(then == "Close door" && shut && offer == "bar the door" && working == Some("barring the door") && barred, &format!("E shuts it and B bars it (\"{}\")", offer));
    let words = survival(g).use_prompt().unwrap_or_default();
    put(g, x + 90.0, y, -1.0, 0.0);
    calm(g, 0, 0, 0.0, 10);
    let from = survival(g).use_prompt().unwrap_or_default();
    calm(g, KEY_E, 0, 0.0, 1);
    calm(g, 0, 0, 0.0, 5);
    let still = framing::stage_of(door(g).kind) == BARRED;
    put(g, x + 20.0, y, 1.0, 0.0);
    calm(g, 0, 0, 0.0, 10);
    calm(g, KEY_E, 0, 0.0, 1);
    calm(g, 0, 0, 0.0, 5);
    c.line(words == "Take the bars off" && from == "Barred from the other side" && still && framing::stage_of(door(g).kind) == HUNG && !door(g).open(), &format!("the bars come off from inside only (\"{}\")", from));
    // bars mend nothing: a door that is beaten is as it was when they come off again, by hand or by blows
    let hp = |g: &Game| door(g).left * framing::strength(DOORWAY, framing::stage_of(door(g).kind));
    if let Some(i) = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == DOORWAY) {
        g.world.blocks.list[i].left = 15.0 / 22.0;
    }
    let mut had = Vec::new();
    for _n in 0..3 {
        calm(g, KEY_B, 0, 0.0, 1);
        calm(g, 0, 0, 0.0, 150);
        had.push((framing::stage_of(door(g).kind) == BARRED, door(g).holds()));
        calm(g, KEY_E, 0, 0.0, 1);
        calm(g, 0, 0, 0.0, 5);
        had.push((framing::stage_of(door(g).kind) == HUNG, hp(g)));
    }
    let same = had.iter().enumerate().all(|(n, h)| h.0 && if n % 2 == 0 { h.1 > 11.0 && h.1 < 12.01 } else { h.1 > 13.9 && h.1 < 15.01 });
    calm(g, KEY_B, 0, 0.0, 1);
    calm(g, 0, 0, 0.0, 150);
    for _n in 0..10 {
        if let Some(i) = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == DOORWAY) {
            let part = 1.0 / building::def(g.world.blocks.list[i].kind).hp;
            let _ = g.survival.as_mut().unwrap().wear_frame(&mut g.world, i, part, false);
        }
    }
    let after = (framing::stage_of(door(g).kind), hp(g));
    c.line(same && after.0 == HUNG && after.1 > 12.0 && after.1 < 14.01, &format!("bars mend no door ({:?}, then {:?})", had.iter().map(|h| (h.1 * 10.0).round() / 10.0).collect::<Vec<f64>>(), after));
    // somebody stands in it
    set_door(g, HUNG, OPEN);
    put(g, x + 60.0, y, 1.0, 0.0);
    calm(g, 0, 0, 0.0, 10);
    calm(g, KEY_E, 0, 0.0, 1);
    calm(g, 0, 0, 0.0, 5);
    c.line(door(g).open(), "it does not shut on who stands in it");
}

// Somebody of that kind so far off, the player in the hut: seconds until it is in there too, the pieces it broke, and the blows.
fn comes(g: &mut Game, x: f64, y: f64, who: foe::FoeKind, from: (f64, f64), most: f64) -> (Option<f64>, u32) {
    put(g, x, y, 1.0, 0.0);
    let (fx, fy) = (x + from.0, y + from.1);
    let z = g.world.footing(fx, fy);
    survival_mut(g).foes.spawn(who, fx, fy, z, 0.0, Mind::Hunt, true);
    let mut blows = 0;
    for n in 0..(most * 60.0) as u32 {
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.truncate(1);
        for f in s.foes.list.iter_mut() {
            f.hunt = 60.0;
            f.mind = Mind::Hunt;
        }
        frame(g, &input(0, 0));
        blows += seen(g, EventKind::Chop);
        if survival(g).foes.list.iter().any(|f| (f.x - x).abs() < 56.0 && (f.y - y).abs() < 56.0) {
            return (Some((n as f64) / 60.0), blows);
        }
    }
    (None, blows)
}

fn siege(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let mut good = true;
    let mut told = String::new();
    for who in [foe::WALKER, foe::FERAL, foe::BRUTE] {
        for from in [(200.0, 0.0), (-200.0, 10.0), (0.0, 220.0), (30.0, -240.0)] {
            let _ = hut(g, x, y, 3, HUNG, 4);
            set_door(g, HUNG, OPEN);
            let (t, blows) = comes(g, x, y, who, from, 40.0);
            good = good && t.is_some() && blows == 0;
            told.push_str(&format!(" {:.0}{}", t.unwrap_or(-1.0), if blows > 0 { "!" } else { "" }));
        }
    }
    c.line(good, &format!("through an open door they come in from every side, and break nothing (s:{})", told));
    // two rooms and a wall with a gap before the door: round it
    let _ = hut(g, x, y, 2, HUNG, 4);
    set_door(g, HUNG, OPEN);
    let z = door(g).z;
    for k in -2..3 {
        let b = piece(g, WALL, 3, x + 140.0, y + SIDE * (k as f64), true, z);
        g.world.blocks.add(b);
    }
    let (t, blows) = comes(g, x, y, foe::WALKER, (260.0, 0.0), 60.0);
    c.line(t.is_some() && blows == 0, &format!("and round a wall that stands before it ({:.1} s, {} blows)", t.unwrap_or(-1.0), blows));
    // the player outside, with the house or a wall between: round it, not up to it and no farther
    let mut told = String::new();
    let mut good = true;
    for (whole, off) in [(true, 130.0), (true, 200.0), (true, 400.0), (false, 130.0), (false, 300.0)] {
        let _ = hut(g, x, y, 3, BARRED, 4);
        let z = door(g).z;
        if !whole {
            g.world.blocks.clear();
            for k in -2..3 {
                let b = piece(g, WALL, 3, x + 20.0, y + SIDE * (k as f64), true, z);
                g.world.blocks.add(b);
            }
        }
        for from in [-160.0, -300.0] {
            put(g, x + off, y, -1.0, 0.0);
            let z = g.world.footing(x + from, y);
            survival_mut(g).foes.spawn(foe::WALKER, x + from, y, z, 0.0, Mind::Hunt, true);
            let mut t = -1.0;
            for n in 0..2400 {
                let s = survival_mut(g);
                s.needs = Needs::new();
                s.foes.list.truncate(1);
                for f in s.foes.list.iter_mut() {
                    f.hunt = 60.0;
                    f.mind = Mind::Hunt;
                }
                frame(g, &input(0, 0));
                if survival(g).foes.list.iter().any(|f| (f.x - g.ch.x).abs() + (f.y - g.ch.y).abs() < 50.0) {
                    t = (n as f64) / 60.0;
                    break;
                }
            }
            good = good && t >= 0.0;
            told.push_str(&format!(" {:.0}", t));
        }
    }
    c.line(good, &format!("nobody is safe from them behind a house or a wall: they come round it (s:{})", told));
    // shut
    let mut times = Vec::new();
    for (walls, stage, boards) in [(3, HUNG, 4), (3, BARRED, 4), (1, HUNG, 0), (2, HUNG, 0)] {
        let _ = hut(g, x, y, walls, stage, boards);
        let (t, blows) = comes(g, x, y, foe::WALKER, (200.0, 0.0), 120.0);
        for b in g.world.blocks.list.iter().filter(|b| b.left < 1.0) {
            println!("        {} stage {} at {:.0} {:.0}: {:.2}", framing::told_name(b.kind), framing::stage_of(b.kind), b.x - x, b.y - y, b.left);
        }
        println!("      walls of stage {}, door {}: in after {:.1} s and {} blows", walls, stage, t.unwrap_or(-1.0), blows);
        times.push(t.unwrap_or(-1.0));
    }
    c.line(times[0] > 10.0 && times[1] > times[0], "a shut door holds a walker for a while, a barred one longer");
    let _ = hut(g, x, y, 2, HUNG, 0);
    let (t, blows) = comes(g, x, y, foe::WALKER, (-200.0, 0.0), 120.0);
    c.line(t.map_or(false, |t| t > 8.0) && blows > 5, &format!("nobody climbs in at the window of one's own: it is beaten down ({:.1} s)", t.unwrap_or(-1.0)));
    // a crowd round metal walls: nobody gets through, however it throws itself at them
    let n = hut(g, x, y, 3, BARRED, 0);
    if let Some(i) = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == WINDOW) {
        let turn = g.world.blocks.list[i].turn;
        g.world.blocks.become_kind(i, framing::code(PLATED, 2), turn, 1.0);
    }
    put(g, x + 46.0, y + 46.0, 1.0, 0.0);
    for k in 0..8 {
        let a = (k as f32) * 0.785;
        let (fx, fy) = (x + (cos(a) as f64) * 150.0, y + (sin(a) as f64) * 150.0);
        let z = g.world.footing(fx, fy);
        survival_mut(g).foes.spawn(if k % 2 == 0 { foe::FERAL } else { foe::WALKER }, fx, fy, z, 0.0, Mind::Hunt, true);
    }
    let mut inside = 0;
    for _n in 0..600 {
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.truncate(8);
        for f in s.foes.list.iter_mut() {
            f.hunt = 60.0;
        }
        for b in g.world.blocks.list.iter_mut() {
            b.left = 1.0;
        }
        frame(g, &input(0, 0));
        inside += survival(g).foes.list.iter().filter(|f| (f.x - x).abs() < 57.0 && (f.y - y).abs() < 57.0).count();
    }
    c.line(inside == 0 && g.world.blocks.list.len() == n, &format!("eight that throw themselves at walls that hold do not get through them ({})", inside));
}

// Zombies about the house: what a blow or a bullet meant for them does, and what is said of a wall that they beat.
fn fray(c: &mut Check, x: f64, y: f64) {
    let at = |g: &mut Game, fx: f64, fy: f64| {
        let z = g.world.stand(fx, fy, g.ch.z);
        let s = survival_mut(g);
        s.foes.list.clear();
        s.foes.spawn(foe::WALKER, fx, fy, z, 0.0, Mind::Hunt, true);
    };
    // (all twelve walls with their planks, but for the window and the door)
    let whole = |g: &Game| g.world.blocks.list.iter().all(|b| b.left == 1.0 && (framing::kind_of(b.kind) != WALL || framing::stage_of(b.kind) == 2));
    // blows at nobody, with the floor under one: that takes no harm by itself
    let mut g = start();
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    survival_mut(&mut g).bag.add(item::HATCHET, 1);
    let _ = crate::harness::take_in_hand(survival_mut(&mut g), item::HATCHET);
    put(&mut g, x - 40.0, y, 1.0, 0.0);
    calm(&mut g, 0, BUTTON_LEFT, 0.0, 240);
    c.line(whole(&g), "blows into the air do the floor under one no harm");
    // one that misses who is behind the wall, and the same with nobody there
    let mut worn = Vec::new();
    let mut chops = Vec::new();
    for near in [true, false] {
        let mut g = start();
        let _ = hut(&mut g, x, y, 2, HUNG, 0);
        survival_mut(&mut g).bag.add(item::HATCHET, 1);
        let _ = crate::harness::take_in_hand(survival_mut(&mut g), item::HATCHET);
        put(&mut g, x, y + 40.0, 0.0, 1.0);
        let mut n = 0;
        for _n in 0..120 {
            if near {
                at(&mut g, x, y + 76.0);
            } else {
                survival_mut(&mut g).foes.list.clear();
            }
            g.boom.tilt = 0.0;
            survival_mut(&mut g).needs = Needs::new();
            frame(&mut g, &input(0, BUTTON_LEFT));
            n += seen(&g, EventKind::Chop);
        }
        chops.push(n);
        worn.push(!whole(&g));
    }
    c.line(worn == vec![false, true] && chops[0] > 1, &format!("a blow that misses a zombie does one's own wall no harm, else it does ({:?}, {:?} blows)", worn, chops));
    // bullets at who presses against the other side: of a shut door, of studs
    let mut hurt = Vec::new();
    for (walls, ballistic) in [(2, true), (2, false), (1, true), (1, false)] {
        let mut g = start();
        g.set_ballistics(Some(ballistic));
        let _ = hut(&mut g, x, y, walls, HUNG, 0);
        survival_mut(&mut g).bag.add(item::PISTOL, 1);
        let _ = crate::harness::take_in_hand(survival_mut(&mut g), item::PISTOL);
        put(&mut g, x, y - 20.0, 0.0, 1.0);
        let mut hits = 0;
        for n in 0..300 {
            at(&mut g, x, y + 72.0);
            let s = survival_mut(&mut g);
            s.fight.loaded[weapon::PISTOL as usize] = 9;
            s.needs = Needs::new();
            g.boom.tilt = 0.0;
            frame(&mut g, &input(0, if n % 30 < 2 { BUTTON_LEFT } else { 0 }));
            hits += seen(&g, EventKind::Hit);
        }
        hurt.push(hits);
    }
    c.line(hurt[0] == 0 && hurt[1] == 0 && hurt[2] > 0 && hurt[3] > 0, &format!("bullets do not reach who is behind planks, however near, and do between the studs ({:?} hits)", hurt));
    // a wall that is beaten is told with where it is
    let mut g = start();
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    put(&mut g, x, y, 1.0, 0.0);
    let i = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == WALL && b.x == x && b.y == y + 60.0);
    let b = i.map(|i| g.world.blocks.list[i]);
    if let Some(b) = b {
        survival_mut(&mut g).building.thumps.push(([b.x, b.y, b.z], 2.0));
        g.survival.as_mut().unwrap().thump_blocks(&mut g.world);
    }
    let told = survival(&g).breaking.at;
    c.line(b.is_some() && told == b.map(|b| [b.x, b.y, b.z]) && survival(&g).breaking.told > 0.0, "a wall that zombies beat is told, and where it is");
    // a gap in the wall is what the next wall goes into
    let mut g = start();
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    if let Some(i) = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == WALL && b.x == x && b.y == y + 60.0) {
        let _ = g.world.blocks.remove(i);
    }
    put(&mut g, x, y - 20.0, 0.0, 1.0);
    survival_mut(&mut g).raise_begin(WALL);
    let mut gaps = 0;
    let mut all = 0;
    for n in 0..5 {
        calm(&mut g, 0, 0, -0.55 + 0.1 * (n as f32), 20);
        if let Some(s) = survival(&g).building.spot {
            all += 1;
            gaps += if (s.block.x - x).abs() < 1.0 && (s.block.y - y - 60.0).abs() < 1.0 { 1 } else { 0 };
        }
    }
    println!("      looked at: {} of {} the gap", gaps, all);
    c.line(gaps >= 3, "a new wall goes into the gap there is, before the edges between the tiles");
}

fn ablaze(c: &mut Check, x: f64, y: f64) {
    // a fire bottle's fire at the foot of a wall of planks: all of the hut goes, piece by piece
    let mut g = start();
    let n = hut(&mut g, x, y, 2, HUNG, 0);
    calm(&mut g, 0, 0, 0.0, 30);
    let b = match g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == WALL).copied() {
        Some(b) => b,
        None => return c.line(false, "the hut has a wall"),
    };
    let held = |g: &mut Game| survival_mut(g).blaze.held = Some(([0.0, 0.0], 0.0)); // no wind, no rain
    held(&mut g);
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, [b.x, b.y, b.z + 2.0], 20.0, 10.0);
    let mut thin = false;
    let mut half = 0;
    for t in 0..180 {
        put_off(&mut g, x, y);
        held(&mut g);
        calm(&mut g, 0, 0, 0.0, 60);
        thin = thin || survival(&g).blaze.parts.iter().any(|p| p.at == [b.x, b.y, b.z] && p.high > 80.0 && p.half.0.min(p.half.1) < 3.0);
        if t == 45 {
            half = g.world.blocks.list.len();
        }
        if g.world.blocks.list.is_empty() {
            break;
        }
    }
    let left = g.world.blocks.list.len();
    c.line(n > 8 && thin && half < n && left == 0, &format!("fire: a hut of {} pieces burns down from one wall ({} after 45 s, {} in the end), and a wall burns as high as it is", n, half, left));
    // metal on its walls does not burn, nor what is behind it
    let mut g = start();
    let _ = hut(&mut g, x, y, 3, HUNG, 0);
    let walls = |g: &Game| g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == WALL && framing::stage_of(b.kind) == 3).count();
    let before = walls(&g);
    let b = g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == WALL).copied().unwrap_or(g.world.blocks.list[0]);
    held(&mut g);
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, [b.x, b.y, b.z + 40.0], 20.0, 10.0);
    let metal = |g: &Game| survival(g).blaze.parts.iter().any(|p| g.world.blocks.at(p.at[0], p.at[1], p.at[2]).map_or(false, |i| building::def(g.world.blocks.list[i].kind).stuff == survival::breaking::PLATE));
    let mut caught = metal(&g);
    for _t in 0..20 {
        put_off(&mut g, x, y);
        held(&mut g);
        calm(&mut g, 0, 0, 0.0, 60);
        caught = caught || metal(&g);
    }
    c.line(before > 4 && !caught, &format!("fire: none of {} walls with metal on them catches", before));
    // a grenade: a thin wall is reached where it stands, whichever way it stands, and up to its top
    let mut took = [0; 3];
    for (k, up) in [(0, 10.0), (1, 10.0), (2, 85.0)] {
        let mut g = start();
        let _ = hut(&mut g, x, y, 2, HUNG, 0);
        let across = k == 1;
        let b = match g.world.blocks.list.iter().find(|b| framing::kind_of(b.kind) == WALL && (b.ux.abs() < 0.5) == across).copied() {
            Some(b) => b,
            None => return c.line(false, "the hut has walls both ways"),
        };
        let out = if (b.world(0.0, 12.0).0 - x).abs() + (b.world(0.0, 12.0).1 - y).abs() > (b.world(0.0, -12.0).0 - x).abs() + (b.world(0.0, -12.0).1 - y).abs() { 12.0 } else { -12.0 };
        let at = b.world(0.0, out);
        put_off(&mut g, x, y);
        let whole: f64 = g.world.blocks.list.iter().map(|b| b.left * building::def(b.kind).hp).sum();
        let s = g.survival.as_mut().unwrap();
        s.blast(&mut g.world, survival::blast::GRENADE, [at.0, at.1, b.z + up], 0);
        calm(&mut g, 0, 0, 0.0, 30);
        let rest: f64 = g.world.blocks.list.iter().map(|b| b.left * building::def(b.kind).hp).sum();
        took[k] = (whole - rest).round() as i32;
    }
    c.line(took.iter().all(|t| *t > 10) && (took[0] - took[1]).abs() < 12, &format!("a grenade at a wall takes {} and {} of the hut, by the way the wall runs, and {} at its top", took[0], took[1], took[2]));
}

// The figure stands well away from the hut.
fn put_off(g: &mut Game, x: f64, y: f64) {
    if (g.ch.x - x).abs() + (g.ch.y - y).abs() < 380.0 {
        put(g, x + 420.0, y, -1.0, 0.0);
    }
}

fn broken(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let _ = hut(&mut g, x, y, 3, HUNG, 0);
    put(&mut g, x, y, 0.0, 1.0);
    let at = |g: &Game| g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == WALL && b.x == x && b.y == y + 60.0);
    let stage = |g: &Game| at(g).map_or(0, |i| framing::stage_of(g.world.blocks.list[i].kind));
    let z = door(&g).z + 45.0;
    let shoot = |g: &mut Game, n: u32| {
        for _n in 0..n {
            g.survival.as_mut().unwrap().chip(&mut g.world, [x, y + 57.5, z], [0.0, 1.0, 0.0], weapon::RIFLE);
        }
    };
    shoot(&mut g, 60);
    let metal = at(&g).map_or(0.0, |i| g.world.blocks.list[i].left);
    c.line(stage(&g) == 3 && metal == 1.0, "bullets do a wall with metal on it no harm");
    if let Some(i) = at(&g) {
        let b = g.world.blocks.list[i];
        g.world.blocks.become_kind(i, framing::code(WALL, 2), b.turn, 1.0);
    }
    let mut n = 0;
    while stage(&g) == 2 && n < 400 {
        shoot(&mut g, 1);
        n += 1;
    }
    let mut scratch = Vec::new();
    let open = g.world.sight_blocked([x, y, z], [x, y + 200.0, z], &mut scratch).is_none();
    c.line(n > 2 && n < 200 && stage(&g) == 1 && open, &format!("planks are shot to pieces by {} of them, and then one sees through the studs", n));
    // with the hatchet, down to nothing
    let mut g = start();
    let _ = hut(&mut g, x, y, 3, HUNG, 0);
    survival_mut(&mut g).bag.add(item::HATCHET, 1);
    let plan = at(&g).map(|i| g.world.blocks.list[i]);
    let _ = crate::harness::take_in_hand(survival_mut(&mut g), item::HATCHET);
    put(&mut g, x, y + 30.0, 0.0, 1.0);
    let mut stages = vec![3];
    let mut blows = 0;
    for _n in 0..3000 {
        calm(&mut g, 0, BUTTON_LEFT, 0.0, 1);
        blows += seen(&g, EventKind::Chop);
        if stages.last() != Some(&stage(&g)) {
            stages.push(stage(&g));
        }
        if at(&g).is_none() {
            break;
        }
    }
    println!("      told: {}", survival(&g).breaking.named);
    c.line(plan.is_some() && stages == vec![3, 2, 1, 0] && blows > 5, &format!("a hatchet takes a wall apart stage by stage ({:?}, {} blows)", stages, blows));
}

// Whatever is done, nothing is lost and nothing comes from nowhere.
fn muddle(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let mut seed = 4711u32;
    let mut next = |n: u32| -> u32 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 12) % n
    };
    put(&mut g, x, y, 1.0, 0.0);
    give(&mut g, 24, 60, 6, 3);
    let before = counts(&g);
    let (mut wrong, mut most, mut planned, mut high) = (0, 0, 0, 0u32);
    let mut tilt = 0.4;
    let mut bad = 0;
    for _round in 0..500 {
        if next(5) == 0 {
            let a = (next(63) as f32) * 0.1;
            let far = 20.0 + next(80) as f64;
            put(&mut g, x + (cos(a) as f64) * far, y + (sin(a) as f64) * far, -cos(a) as f64, -sin(a) as f64);
        }
        if next(3) == 0 {
            tilt = 0.1 + 0.1 * (next(8) as f32);
        }
        let hold = [2, 10, 90, 200][next(4) as usize];
        match next(10) {
            0 => calm(&mut g, KEY_T, 0, tilt, 1),
            1 | 2 => {
                let kind = next(4) as u8;
                survival_mut(&mut g).raise_begin(kind);
                calm(&mut g, 0, 0, tilt, 8);
                calm(&mut g, 0, BUTTON_LEFT, tilt, 1);
            }
            3 | 4 | 5 | 6 => calm(&mut g, KEY_E, 0, tilt, hold),
            7 => calm(&mut g, 0, BUTTON_RIGHT, tilt, hold),
            8 => calm(&mut g, KEY_B, 0, tilt, hold),
            _ => {
                let what = USED[next(4) as usize];
                if let Some(cell) = survival(&g).bag.find(what) {
                    survival_mut(&mut g).act(worldlib::survive::Action::Drop(cell));
                }
            }
        }
        calm(&mut g, 0, 0, tilt, 2);
        wrong += (counts(&g) != before) as i32;
        most = most.max(g.world.blocks.list.len());
        planned = planned.max(g.world.blocks.plans.len());
        high = high.max(g.world.blocks.list.iter().map(|b| framing::stage_of(b.kind) as u32).sum());
        for i in 0..g.world.blocks.list.len() {
            bad += (0..i).filter(|k| g.world.blocks.list[i].meets(&g.world.blocks.list[*k])).count();
        }
    }
    println!("      500 things done: up to {} pieces of {} stages, {} plans; {:?} of {:?}", most, high, planned, counts(&g), before);
    c.line(wrong == 0 && most >= 4 && planned >= 3 && bad == 0, "whatever is pressed, nothing is lost, nothing comes from nowhere, and no piece is in another");
}

// Floors planned all about, on slopes and beside houses.
fn ground(c: &mut Check) {
    let mut g = start();
    let (mut laid, mut wrong, mut why) = (0, 0, Vec::new());
    let (cx, cy) = (g.ch.x, g.ch.y);
    for n in 0..160 {
        let a = (n as f32) * 2.4;
        let far = 60.0 + 9.0 * (n as f64);
        let (x, y) = (cx + (cos(a) as f64) * far, cy + (sin(a) as f64) * far);
        if !g.world.has((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) || g.world.inside_building(x, y, g.world.footing(x, y) + 10.0, &mut Vec::new()) {
            continue;
        }
        g.world.blocks.clear();
        put(&mut g, x, y, cos(a) as f64, sin(a) as f64);
        for kind in [FLOOR, FLOOR, FLOOR, WALL] {
            survival_mut(&mut g).raise_begin(kind);
            calm(&mut g, 0, 0, 0.45, 6);
            match survival(&g).building.spot {
                Some(s) if s.why.len() == 0 => calm(&mut g, 0, BUTTON_LEFT, 0.45, 1),
                Some(s) => {
                    if !why.contains(&s.why) {
                        why.push(s.why);
                    }
                }
                None => why.push("nothing"),
            }
            calm(&mut g, 0, 0, 0.45, 14);
        }
        for p in g.world.blocks.plans.iter() {
            laid += 1;
            let floor = framing::kind_of(p.b.kind) == FLOOR;
            for k in 0..9 {
                let (u, v) = (((k % 3) as f64 - 1.0) * 18.0, if floor { ((k / 3) as f64 - 1.0) * 18.0 } else { 0.0 });
                let (qx, qy) = p.b.world(u, v);
                let ground = g.world.footing(qx, qy);
                // no floor under the ground, and no foot over it
                if (floor && ground > p.b.top()) || p.b.foot > ground + 1.0 || (!floor && ground > p.b.z + 30.0) {
                    wrong += 1;
                    println!("      kind {} at {:.0} {:.0}: z {:.1}, foot {:.1}, ground {:.1}", p.b.kind, qx, qy, p.b.z, p.b.foot, ground);
                }
            }
        }
    }
    println!("      {} pieces planned; else: {:?}", laid, why);
    c.line(laid > 150 && wrong == 0, "wherever they are planned, a floor is over the ground and its feet are in it");
}

fn keeping(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    let n = hut(&mut g, x, y, 2, HUNG, 2);
    set_door(&mut g, HUNG, OPEN | FAR_SIDE);
    // a plan with something brought, one on a wall, and one that is only thought of
    let z = door(&g).z;
    let mut plan = Plan { b: piece(&g, WALL, 1, x, y + 200.0, false, z), filled: [1, 3, 0], progress: 0.0 };
    g.world.blocks.plans.push(plan);
    plan.b = piece(&g, WALL, 3, x, y + 60.0, false, z);
    plan.filled = [0; MAX_PARTS];
    plan.filled[0] = framing::stage(WALL, 2).parts[0].count.min(1);
    plan.filled[1] = framing::stage(WALL, 2).parts[1].count.min(1);
    g.world.blocks.plans.push(plan);
    plan.b = piece(&g, WALL, 1, x, y + 300.0, false, z);
    plan.filled = [0; MAX_PARTS];
    g.world.blocks.plans.push(plan);
    let text = g.kept();
    let lines = |t: &str, what: &str| t.lines().filter(|l| l.starts_with(what)).count();
    let mut h = start();
    let took = h.take_kept(&text);
    c.line(lines(&text, "block ") == n && lines(&text, "frame ") == 2 && took == n + 2 && h.kept() == text && door(&h).open(), &format!("a hut and what was brought to plans is in the text of a base, and comes out of it the same ({} things)", took));
    survival_mut(&mut h).dead = true;
    calm(&mut h, KEY_RESTART, 0, 0.0, 1);
    calm(&mut h, 0, 0, 0.0, 100);
    c.line(!survival(&h).dead && h.world.blocks.list.len() == n && h.world.blocks.plans.len() == 2 && h.world.blocks.framed, "it is there in the next life");
    let mut bad = String::from(text.lines().next().unwrap_or(""));
    bad.push('\n');
    for l in ["block 16 0 0 1 0 0 0 0 0 1", "block 18 0 0 1 0 0 0 0 0 1", "block 200 0 0 1 0 0 0 0 0 1", "frame 17 0 0 1 0 0 0 0 0 1 9 0 0 0", "frame 17 0 0 1 0 0 0 0 0 1 0 0 0 0", "frame 26 900 900 1 0 0 0 0 0 1 1 0 0 0", "frame", "frame 1 0 0 1 0 0 0 0 0 1 1 0 0 0"] {
        bad.push_str(l);
        bad.push('\n');
    }
    let mut h = start();
    let _ = h.take_kept(&bad);
    c.line(h.world.blocks.list.is_empty() && h.world.blocks.plans.is_empty(), "a line that makes no sense puts nothing there");
}

// The door barred from inside, and its man dead or the game closed: whoever begins again begins outside, and gets in.
fn unlocked(c: &mut Check, x: f64, y: f64) {
    let stage = |g: &Game| framing::stage_of(door(g).kind);
    let mut told = String::new();
    let (mut kept, mut lived, mut same, mut entered) = (0, 0, true, 0);
    let mut words = String::new();
    for worn in [1.0, 15.0 / 22.0] {
        let mut g = start();
        let _ = hut(&mut g, x, y, 2, HUNG, 2);
        if let Some(i) = g.world.blocks.list.iter().position(|b| framing::kind_of(b.kind) == DOORWAY) {
            g.world.blocks.list[i].left = worn;
        }
        let before = door(&g);
        put(&mut g, x + 20.0, y, 1.0, 0.0);
        calm(&mut g, KEY_B, 0, 0.0, 1);
        calm(&mut g, 0, 0, 0.0, 150);
        let barred = stage(&g) == BARRED;
        let whole = counts(&g);
        let text = g.kept();
        // closed and begun again
        let mut h = start();
        let _ = h.take_kept(&text);
        kept += (barred && stage(&h) == HUNG && !door(&h).open()) as u32;
        // (the bars mend nothing, however often this goes on)
        let near = |b: Built| (b.left - before.left).abs() < 0.05 && b.left <= before.left + 1.0e-9;
        same = same && near(door(&h)) && h.world.blocks.list.len() == g.world.blocks.list.len();
        let again = h.kept();
        let mut k = start();
        let _ = k.take_kept(&again);
        same = same && k.kept() == again;
        // the next life
        survival_mut(&mut g).bag.clear();
        survival_mut(&mut g).dead = true;
        calm(&mut g, KEY_RESTART, 0, 0.0, 1);
        calm(&mut g, 0, 0, 0.0, 60);
        lived += (!survival(&g).dead && stage(&g) == HUNG && !door(&g).open()) as u32;
        same = same && near(door(&g)) && counts(&g)[1] == whole[1];
        told.push_str(&format!(" {:.2} {:.2} {:.2}", before.left, door(&h).left, door(&g).left));
        for g in [&mut g, &mut h] {
            put(g, x + 100.0, y, -1.0, 0.0);
            calm(g, 0, 0, 0.0, 10);
            words = survival(g).use_prompt().unwrap_or_default();
            calm(g, KEY_E, 0, 0.0, 1);
            calm(g, 0, 0, 0.0, 30);
            calm(g, KEY_UP, 0, 0.0, 60);
            entered += (door(g).open() && g.ch.x < x + 45.0) as u32;
        }
    }
    c.line(kept == 2 && lived == 2, &format!("a door barred from inside is shut, but not barred, when the game is begun again ({} of 2) and in the next life ({} of 2)", kept, lived));
    c.line(same, &format!("it is as worn as it was, and nothing else changed (of its strength:{})", told));
    c.line(entered == 4 && words == "Open door", &format!("and one opens it from outside and walks in ({} of 4, \"{}\")", entered, words));
    // with nobody in it a door without bars is no worse off: they leave it be
    let mut g = start();
    let _ = hut(&mut g, x, y, 2, HUNG, 0);
    put(&mut g, x + 900.0, y, 1.0, 0.0);
    for n in 0..8 {
        let (fx, fy) = (x + 170.0 * cos((n as f32) * 0.785) as f64, y + 170.0 * sin((n as f32) * 0.785) as f64);
        let z = g.world.footing(fx, fy);
        survival_mut(&mut g).foes.spawn(foe::WALKER, fx, fy, z, 0.0, if n % 2 == 0 { Mind::Idle } else { Mind::Hunt }, true);
    }
    let stood = g.world.blocks.list.clone();
    for _n in 0..3600 {
        let s = survival_mut(&mut g);
        s.needs = Needs::new();
        frame(&mut g, &input(0, 0));
    }
    let hurt = g.world.blocks.list.iter().zip(stood.iter()).filter(|(a, b)| a.left != b.left || a.kind != b.kind).count();
    c.line(g.world.blocks.list.len() == stood.len() && hurt == 0 && !door(&g).open(), &format!("eight walkers round it for a minute, and its man outside, strike none of it ({} pieces)", hurt));
}

// One piece alone on the field: a wall of planks, or what `kind` and `stage` say, its long way at the angle `turn`.
fn alone(g: &mut Game, kind: u8, stage: u8, x: f64, y: f64, turn: f32) -> Built {
    g.world.blocks.clear();
    let mut b = piece(g, kind, stage, x, y, false, g.world.footing(x, y));
    b.ux = cos(turn) as f64;
    b.uy = sin(turn) as f64;
    g.world.blocks.add(b);
    b
}

pub fn boom(g: &mut Game, kind: u8, at: [f64; 3]) {
    if let Some(mut s) = g.survival.take() {
        s.blast(&mut g.world, kind, at, 0);
        g.survival = Some(s);
    }
}

// A blast takes of a wall what its distance says, whichever way that stands, and at its top as at its foot.
fn blasts(c: &mut Check, g: &mut Game, x: f64, y: f64) {
    let grenade = blast::def(blast::GRENADE);
    let d = building::def(framing::code(WALL, 2));
    let mut off = 0.0f64;
    let mut said = Vec::new();
    for (turn, high) in [(0.0, 20.0), (0.0, 80.0), (0.7854, 20.0), (0.7854, 80.0), (1.5708, 20.0)] {
        let b = alone(g, WALL, 2, x, y, turn);
        // so far from its face that a part of it is left
        let mut far = 5.0;
        while far < grenade.reach && blast::rounds(&grenade, far) / (blast::strength(d.stuff) * d.size) > 0.35 {
            far += 1.0;
        }
        let p = b.world(0.0, far + framing::THIN);
        boom(g, blast::GRENADE, [p.0, p.1, b.z + high]);
        let meant = 1.0 - blast::rounds(&grenade, far) / (blast::strength(d.stuff) * d.size);
        let left = g.world.blocks.list.first().map_or(0.0, |w| w.left * building::def(w.kind).hp / d.hp);
        off = off.max((left - meant).abs());
        said.push(format!("{:.2}", left));
    }
    c.line(off < 0.01, &format!("a grenade takes the same of a wall however that is turned and however high it goes off ({} left)", said.join(", ")));
    // in the middle of a hut, and against one wall of it from outside
    let n = hut(g, x, y, 2, HUNG, 0);
    let z = door(g).z;
    boom(g, blast::CHARGE, [x, y, z + 5.0]);
    let inside = n - g.world.blocks.list.len();
    let n = hut(g, x, y, 2, HUNG, 0);
    boom(g, blast::GRENADE, [x, y - 70.0, z + 5.0]);
    let struck = |b: &Built| b.left < 1.0 || framing::kind_of(b.kind) == WALL && framing::stage_of(b.kind) < 2;
    let near = g.world.blocks.list.iter().filter(|b| b.y < y - 50.0 && struck(b)).count() + n - g.world.blocks.list.len();
    let far = g.world.blocks.list.iter().filter(|b| b.y > y + 50.0 && struck(b)).count();
    c.line(inside >= 8 && near >= 1 && far == 0, &format!("a charge in a hut takes {} of its {} pieces; a grenade outside harms {} at that wall and none of the one behind it ({})", inside, n, near, far));
}

fn light(g: &mut Game, at: [f64; 3]) {
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, at, 4.0, 10.0);
}

// A wall burns where it stands, and as high as it is; a hut of planks burns down from one corner of it, and metal does not catch.
fn burns(c: &mut Check, x: f64, y: f64) {
    let mut g = start();
    put(&mut g, x + 400.0, y, -1.0, 0.0);
    survival_mut(&mut g).foes.nobody = true;
    let b = alone(&mut g, WALL, 2, x, y, 0.7854);
    let foot = b.world(0.0, 0.0);
    light(&mut g, [foot.0, foot.1, b.z + 5.0]);
    calm(&mut g, 0, 0, 0.0, 60 * 14);
    let hot = |g: &Game, v: f64, up: f64| {
        let p = b.world(0.0, v);
        survival(g).blaze.sears(p.0, p.1, b.z + up).is_some()
    };
    let (at, beside, top, over) = (hot(&g, 5.0, 0.0), hot(&g, 17.0, 0.0), hot(&g, 5.0, 70.0), hot(&g, 5.0, 100.0));
    c.line(survival(&g).blaze.alight() == 1 && at && !beside && top && !over, &format!("a wall that burns sears who is at it ({}), not half a metre off ({}), and up to its top ({}, over it {})", at, beside, top, over));
    // its planks are beaten off while it burns: it is one fire still
    if let Some(mut s) = g.survival.take() {
        let _ = s.wear_block(&mut g.world, 0, 0.5, false);
        g.survival = Some(s);
    }
    calm(&mut g, 0, 0, 0.0, 60 * 5);
    let parts = survival(&g).blaze.parts.iter().filter(|p| (p.at[0] - x).abs() < 1.0 && (p.at[1] - y).abs() < 1.0).count();
    let studs = g.world.blocks.list.first().map(|b| framing::stage_of(b.kind));
    calm(&mut g, 0, 0, 0.0, 60 * 30);
    c.line(studs == Some(1) && parts == 1 && g.world.blocks.list.is_empty() && survival(&g).blaze.alight() == 0, &format!("without its planks it is still one fire ({}), and the studs go with it", parts));
    let mut left = [0; 2];
    let mut n = 0;
    for (k, walls) in [2, 3].into_iter().enumerate() {
        n = hut(&mut g, x, y, walls, HUNG, 2);
        let z = door(&g).z;
        light(&mut g, [x - 40.0, y - 65.0, z + 5.0]); // (from outside: the floor is out of its reach)
        calm(&mut g, 0, 0, 0.0, 60 * 5);
        let caught = survival(&g).blaze.alight();
        for _n in 0..240 {
            if survival(&g).blaze.alight() == 0 {
                break;
            }
            calm(&mut g, 0, 0, 0.0, 60);
        }
        left[k] = g.world.blocks.list.len();
        println!("      walls of stage {}: {} parts alight after 5 s, {} of {} pieces left", walls, caught, left[k], n);
        survival_mut(&mut g).blaze.parts.clear();
    }
    c.line(left[0] == 0 && left[1] == n, "a hut of planks burns down from one corner, and one with metal on that wall does not catch there");
    // lit from inside its floor burns away under it, and what has no metal; the metal walls stay
    n = hut(&mut g, x, y, 3, HUNG, 2);
    let metal = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == WALL && framing::stage_of(b.kind) == 3).count();
    let z = door(&g).z;
    light(&mut g, [x, y, z + 5.0]);
    calm(&mut g, 0, 0, 0.0, 60 * 5);
    for _n in 0..240 {
        if survival(&g).blaze.alight() == 0 {
            break;
        }
        calm(&mut g, 0, 0, 0.0, 60);
    }
    let stay = g.world.blocks.list.iter().filter(|b| framing::kind_of(b.kind) == WALL && framing::stage_of(b.kind) == 3).count();
    let rest = g.world.blocks.list.len();
    c.line(metal >= 9 && stay == metal && rest == metal, &format!("lit from inside, a hut with metal walls loses its floor and what has no metal: {} of {} pieces left, {} of them metal of {}", rest, n, stay, metal));
}

// An aeroplane goes through walls of planks as through a town house's, and slows; the hut is torn open.
fn flown_into(c: &mut Check, x: f64, y: f64) {
    let mut out = Vec::new();
    for walls in [2, 3] {
        let mut g = start();
        put(&mut g, x + 500.0, y, -1.0, 0.0);
        let n = hut(&mut g, x, y, walls, HUNG, 0);
        // (from the south: at three walls side by side)
        let _ = g.dive_word(&format!("{} {} 0 2.2 42 13", x, y + 60.0));
        let (mut before, mut ups) = (0, 0);
        for _n in 0..400 {
            survival_mut(&mut g).dead = false;
            calm(&mut g, 0, 0, 0.0, 1);
            let up = seen(&g, EventKind::Explodes);
            if ups == 0 {
                before = n - g.world.blocks.list.len();
            }
            ups += up;
        }
        let went = g.flight.as_ref().and_then(|f| f.ploughs[0]).map_or(0.0, |p| p.went);
        out.push((before, ups, went));
    }
    c.line(out.iter().all(|o| o.0 >= 3 && o.1 == 1 && o.2 > 4.0), &format!("an aeroplane goes in through a wall: {}", out.iter().map(|o| format!("{} pieces before it goes up, {:.1} m on", o.0, o.2)).collect::<Vec<_>>().join("; with metal ")));
}

pub fn run(c: &mut Check) {
    println!("a house of one's own:");
    rules(c);
    let mut g = start();
    let (x, y) = match field(&g) {
        Some(p) => p,
        None => {
            c.line(false, "there is level open ground near the start");
            return;
        }
    };
    by_hand(c, x, y);
    on_and_on(c, x, y);
    chosen(c, x, y);
    stops(c, &mut g, x, y);
    doors(c, &mut g, x, y);
    siege(c, &mut g, x, y);
    fray(c, x, y);
    ablaze(c, x, y);
    broken(c, x, y);
    muddle(c, x, y);
    ground(c);
    keeping(c, x, y);
    unlocked(c, x, y);
    blasts(c, &mut g, x, y);
    burns(c, x, y);
    flown_into(c, x, y);
}
