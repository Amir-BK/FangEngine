// Furniture changed while playing (docs/design/edits.md, "Furniture", slice C): after every change of the edits the world is what it
// would be with that text from the start; only the chunk of an open house that a line meets is built again, in one step with the
// house's pieces; nothing outdoors is touched.

use worldgen::edits::{Edits, FURNITURE};
use worldgen::furnish::{Piece, OF_SEED};
use worldlib::editfile;
use worldlib::housewalk::{self, piece_at};
use worldlib::town::HouseSpec;
use worldlib::world::World;

use crate::indoor::{self, tenth};
use crate::same;
use crate::Tally;

const CCX: i32 = 1; // the camera's chunk, by the start town
const CCY: i32 = -2;

fn read(text: &str) -> Edits {
    match editfile::parse(&format!("world dead-signal grid\n{}", text)) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

// The nine chunks round the camera, with rooms. `text`: the edits from the start.
fn walled(text: &str) -> World {
    let mut w = indoor::world(0, false, false, Some(read(text)));
    w.radius = 1;
    w.set_houses(true);
    w
}

// Every chunk and every room there is to make from (cx, cy).
fn settle(w: &mut World, cx: i32, cy: i32) {
    let (mut idle, mut rounds) = (0, 0);
    while idle < 3 && rounds < 20000 {
        rounds += 1;
        let made = w.plans_made;
        w.prefetch_house(cx, cy);
        let built = w.build_next(cx, cy);
        let busy = built || w.plans_made != made || w.plans.iter().any(|p| !p.ready());
        idle = if busy { 0 } else { idle + 1 };
    }
}

fn built(w: &World) -> u32 {
    w.built_detail + w.built_far
}

// The open houses of a world.
fn opened(w: &World) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for i in 0..w.slots.len() {
        if w.slots[i].live {
            for k in 0..w.slots[i].open.len() {
                out.push(w.slots[i].open[k].spec);
            }
        }
    }
    out
}

fn pieces_of(w: &World, s: &HouseSpec) -> Vec<Piece> {
    match housewalk::find_plan(&w.plans, s) {
        Some(i) => w.plans[i].pieces.clone(),
        None => Vec::new(),
    }
}

fn alike(a: &Piece, b: &Piece) -> bool {
    a.kind == b.kind && a.floor == b.floor && a.room == b.room && a.x == b.x && a.y == b.y && a.hx == b.hx && a.hy == b.hy && a.base == b.base
        && a.height == b.height && a.turn == b.turn && a.blocks == b.blocks && a.house == b.house && a.tint == b.tint && a.state == b.state
}

fn all_alike(a: &Vec<Piece>, b: &Vec<Piece>) -> bool {
    a.len() == b.len() && (0..a.len()).all(|i| alike(&a[i], &b[i]))
}

// What stops a walker in each open house: its furniture's boxes.
fn stops(w: &World, s: &HouseSpec) -> Vec<[f64; 6]> {
    let mut out = Vec::new();
    for i in 0..w.slots.len() {
        for k in 0..w.slots[i].open.len() {
            let h = &w.slots[i].open[k];
            if w.slots[i].live && h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                for b in h.pieces.iter() {
                    out.push([b.a0, b.a1, b.f0, b.f1, b.z0, b.z1]);
                }
            }
        }
    }
    out
}

// The chunks of the nine round (cx, cy) that are not the same in the two worlds.
fn unlike(a: &World, b: &World, cx: i32, cy: i32) -> usize {
    let mut n = 0;
    for dy in -1..2 {
        for dx in -1..2 {
            match (a.get(cx + dx, cy + dy), b.get(cx + dx, cy + dy)) {
                (Some(i), Some(j)) => {
                    let (p, q) = (&a.slots[i], &b.slots[j]);
                    n += (p.detail != q.detail || p.inner != q.inner || same::chunk_print(p) != same::chunk_print(q)) as usize;
                }
                _ => n += 1,
            }
        }
    }
    n
}

// Is `w` what a world with `text` from the start is: chunks, what stops a walker in the open houses, and their lists of pieces?
fn fresh(t: &mut Tally, w: &World, cx: i32, cy: i32, text: &str, what: &str) {
    let mut f = walled(text);
    settle(&mut f, cx, cy);
    let chunks = unlike(w, &f, cx, cy);
    let houses = opened(&f);
    let mut wrong = 0;
    for s in houses.iter() {
        // (a plan is forgotten when the camera has been far, while its chunk may keep the house open)
        let listed = housewalk::find_plan(&w.plans, s).is_some();
        wrong += (stops(w, s) != stops(&f, s) || (listed && !all_alike(&pieces_of(w, s), &pieces_of(&f, s)))) as usize;
    }
    let same = chunks == 0 && wrong == 0 && houses.len() > 0;
    t.check(same, &format!("{}: as a world with that text from the start ({} chunks and {} of {} houses differ)", what, chunks, wrong, houses.len()));
}

// The pieces of a house's ground floor that stop a walker, by place in its list.
fn on_floor(list: &Vec<Piece>, floor: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for i in 0..list.len() {
        if list[i].floor == floor && list[i].blocks && list[i].state == OF_SEED {
            out.push(i);
        }
    }
    out
}

fn named(s: &HouseSpec, p: &Piece) -> String {
    let (x, y) = piece_at(s, p);
    format!("remove {} {} {} floor {} within 1\n", FURNITURE[p.kind as usize], tenth(x), tenth(y), p.floor + 1)
}

fn put(s: &HouseSpec, p: &Piece, kind: &str) -> String {
    let (x, y) = piece_at(s, p);
    format!("place {} {} {} floor {}\n", kind, tenth(x), tenth(y), p.floor + 1)
}

fn changes(t: &mut Tally) {
    let mut w = walled("");
    settle(&mut w, CCX, CCY);
    let mut home = None;
    for s in opened(&w).iter() {
        if home.is_none() && s.civic == 0 && s.storeys >= 2 && on_floor(&pieces_of(&w, s), 0).len() >= 3 && on_floor(&pieces_of(&w, s), 1).len() >= 1 {
            home = Some(*s);
        }
    }
    let s = match home {
        Some(v) => v,
        None => {
            t.check(false, "an open house of two storeys by the start town");
            return;
        }
    };
    let list = pieces_of(&w, &s);
    let (low, high) = (on_floor(&list, 0), on_floor(&list, 1));
    let a = named(&s, &list[low[0]]);
    let b = named(&s, &list[low[1]]);
    let c = put(&s, &list[low[0]], "wardrobe");
    let d = put(&s, &list[high[0]], "plant");
    let all = format!("remove furniture {} {}\n", tenth(piece_at(&s, &list[low[0]]).0), tenth(piece_at(&s, &list[low[0]]).1));

    // one line, and as long as the chunk is not built again nothing of the house has changed
    let (stamp, walk, made) = (w.edits_stamp, stops(&w, &s), built(&w));
    w.change_edits(read(&a));
    let waits = all_alike(&pieces_of(&w, &s), &list) && stops(&w, &s) == walk;
    w.prefetch_house(CCX, CCY);
    let still = all_alike(&pieces_of(&w, &s), &list) && stops(&w, &s) == walk && w.rebuilding();
    t.check(waits && still, "a line for a house with rooms: its pieces and what stops a walker change with its chunk, not before");
    let apart = !w.touched(stamp, [-1.0e18, -1.0e18, 1.0e18, 1.0e18]) && w.houses_changed_since(stamp).len() == 0;
    settle(&mut w, CCX, CCY);
    t.check(built(&w) == made + 1 && apart, &format!("one piece taken: one chunk built again ({}), and nothing outdoors is touched", built(&w) - made));
    fresh(t, &w, CCX, CCY, &a, "a piece taken");

    // two lines before the chunk is built again, and a line with its undoing
    let two = format!("{}{}{}", a, c, d);
    w.change_edits(read(&format!("{}{}", a, c)));
    w.change_edits(read(&two));
    let made = built(&w);
    settle(&mut w, CCX, CCY);
    t.check(built(&w) == made + 1, "two changes before the chunk is built: built once");
    fresh(t, &w, CCX, CCY, &two, "two pieces placed, one upstairs");
    w.change_edits(read(&format!("{}{}", two, b)));
    w.change_edits(read(&two));
    settle(&mut w, CCX, CCY);
    fresh(t, &w, CCX, CCY, &two, "a change and its undoing in one frame");
    w.change_edits(read(&all));
    settle(&mut w, CCX, CCY);
    fresh(t, &w, CCX, CCY, &all, "`remove furniture`");
    w.change_edits(read(""));
    settle(&mut w, CCX, CCY);
    fresh(t, &w, CCX, CCY, "", "every line taken out");

    // a chunk with rooms that is out of view is built when it is seen again
    settle(&mut w, CCX + 9, CCY);
    let made = built(&w);
    w.change_edits(read(&two));
    let later = !w.rebuilding() && built(&w) == made;
    settle(&mut w, CCX, CCY);
    t.check(later && built(&w) == made + 1, "a line for a chunk out of view: it is built when it is seen again");
    fresh(t, &w, CCX, CCY, &two, "seen again");

    // a house far from the camera closes, and opens again with the lines
    w.change_edits(read(""));
    settle(&mut w, CCX, CCY);
    w.radius = 8;
    settle(&mut w, CCX + 7, CCY);
    let shut = stops(&w, &s).len() == 0;
    let made = built(&w);
    w.change_edits(read(&two));
    settle(&mut w, CCX + 7, CCY);
    let none = built(&w) == made;
    w.radius = 1;
    settle(&mut w, CCX, CCY);
    t.check(shut && none && stops(&w, &s).len() > 0, "a house closed by distance: no chunk is built for a line, and it opens with it");
    fresh(t, &w, CCX, CCY, &two, "closed and opened again");

    // a line for no open house builds nothing
    let made = built(&w);
    w.change_edits(read(&format!("{}place sofa {} {}\nremove furniture 90000 90000\n", two, tenth(s.lcx + 30000.0), tenth(s.lcy))));
    settle(&mut w, CCX, CCY);
    t.check(built(&w) == made, "lines where no open house is: no chunk is built again");

    // a house furnished ahead has the lines there are
    let mut w = walled(&two);
    let mut f = walled(&two);
    settle(&mut f, CCX, CCY);
    while w.build_next(CCX, CCY) {}
    let mut rounds = 0;
    while rounds < 20000 && !housewalk::find_plan(&w.plans, &s).map_or(false, |i| w.plans[i].ready()) {
        rounds += 1;
        w.prefetch_house(CCX, CCY);
    }
    t.check(stops(&w, &s).len() == 0 && all_alike(&pieces_of(&w, &s), &pieces_of(&f, &s)), "a house being furnished ahead takes the lines as its rooms are made");

    // furnished and not open yet
    let mut w = walled("");
    while w.build_next(CCX, CCY) {}
    let mut rounds = 0;
    while rounds < 20000 && !housewalk::find_plan(&w.plans, &s).map_or(false, |i| w.plans[i].ready()) {
        rounds += 1;
        w.prefetch_house(CCX, CCY);
    }
    let ready = stops(&w, &s).len() == 0 && pieces_of(&w, &s).len() == list.len();
    w.change_edits(read(&two));
    let held = all_alike(&pieces_of(&w, &s), &list);
    settle(&mut w, CCX, CCY);
    t.check(ready && held, "a house furnished and not open yet when the lines come");
    fresh(t, &w, CCX, CCY, &two, "and then opened");
}

pub fn run(t: &mut Tally) {
    changes(t);
}
