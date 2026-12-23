// Furniture changed while playing (docs/design/edits.md, "Furniture", slice C): after every change of the edits the world is what it
// would be with that text from the start; only the chunk of an open house that a line meets is built again, in one step with the
// house's pieces; nothing outdoors is touched.

use worldgen::edits::{self, chunk_of, Edits, FURNITURE};
use worldgen::furnish::{stands_on, Piece, NIGHTSTAND, OF_SEED, PICTURE, RUG, TABLE_LAMP};
use worldlib::editfile;
use worldlib::editor;
use worldlib::game::Game;
use worldlib::housewalk::{self, piece_at, to_world};
use worldlib::indoors;
use worldlib::things::Chunks;
use worldlib::town::{house_centre, HouseSpec};
use worldlib::world::World;

use crate::indoor::{self, tenth};
use crate::same;
use crate::Tally;

const CCX: i32 = 1; // the camera's chunk, by the start town
const CCY: i32 = -2;

pub(crate) fn read(text: &str) -> Edits {
    match editfile::parse(&format!("world dead-signal grid\n{}", text)) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

// The nine chunks round the camera, with rooms. `text`: the edits from the start.
pub(crate) fn walled(text: &str) -> World {
    let mut w = indoor::world(0, false, false, Some(read(text)));
    w.radius = 1;
    w.set_houses(true);
    w
}

// Every chunk and every room there is to make from (cx, cy).
pub(crate) fn settle(w: &mut World, cx: i32, cy: i32) {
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
pub(crate) fn opened(w: &World) -> Vec<HouseSpec> {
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

pub(crate) fn pieces_of(w: &World, s: &HouseSpec) -> Vec<Piece> {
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
pub(crate) fn fresh(t: &mut Tally, w: &World, cx: i32, cy: i32, text: &str, what: &str) {
    let mut f = walled(text);
    f.seed.civic = w.seed.civic;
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

// ---- the console ----

// A game in the start town with rooms round (CCX, CCY), and what it says to a command looked from `eye` to `at`.
pub(crate) struct Play {
    pub(crate) g: Game,
    pub(crate) s: HouseSpec,
    pub(crate) said: Vec<String>, // every answer, for the font
}

impl Play {
    pub(crate) fn say(&mut self, line: &str, eye: [f64; 3], at: [f64; 3]) -> String {
        let out = match editor::command(&mut self.g, line, eye, [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]]) {
            Some(v) => v[0].clone(),
            None => String::from("(not the editor's)"),
        };
        self.said.push(out.clone());
        out
    }

    // A command whose view does not matter.
    pub(crate) fn tell(&mut self, line: &str) -> String {
        self.say(line, [0.0, 0.0, 3000.0], [0.0, 0.0, 0.0])
    }

    pub(crate) fn floor_z(&self, k: usize) -> f64 {
        self.s.base + housewalk::GROUND_UP + (k as f64) * 90.0
    }

    // Straight down at (x, y) from under the ceiling of storey k.
    pub(crate) fn down(&mut self, line: &str, x: f64, y: f64, k: usize) -> String {
        let z = self.floor_z(k);
        self.say(line, [x, y, z + 60.0], [x, y, z])
    }

    pub(crate) fn settle(&mut self) {
        settle(&mut self.g.world, CCX, CCY);
    }

    pub(crate) fn text(&self) -> String {
        let text = self.g.editor.text();
        let mut out = String::new();
        for line in text.lines().skip(1) {
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    pub(crate) fn pieces(&mut self) -> Vec<Piece> {
        self.settle();
        pieces_of(&self.g.world, &self.s)
    }

    // Undo everything, to the world without edits.
    pub(crate) fn all_back(&mut self) {
        while self.tell("undo").starts_with("undone") {}
        self.said.pop();
        self.settle();
    }
}

pub(crate) fn play() -> Option<Play> {
    let mut g = crate::things::grid_game();
    g.world.set_rich(true);
    g.world.radius = 2;
    g.world.set_houses(true);
    settle(&mut g.world, CCX, CCY);
    for s in opened(&g.world).iter() {
        let list = pieces_of(&g.world, s);
        if s.civic != 0 || s.storeys < 2 {
            continue;
        }
        let has = |kind: u8| list.iter().any(|p| p.kind == kind);
        if has(NIGHTSTAND) && has(RUG) && on_floor(&list, 0).len() >= 3 {
            return Some(Play { g: g, s: *s, said: Vec::new() });
        }
    }
    None
}

// The middle of a piece in the world, to a tenth, as the console writes it.
pub(crate) fn mid(s: &HouseSpec, p: &Piece) -> (String, String, f64, f64) {
    let (x, y) = piece_at(s, p);
    (tenth(x), tenth(y), x, y)
}

// A place on storey k where the line `place KIND X Y floor N` is without a warning.
pub(crate) fn free(p: &mut Play, kind: &str, k: usize) -> Option<(f64, f64)> {
    let s = p.s;
    let mut j = 40.0;
    while j < s.d - 30.0 {
        let mut i = 40.0;
        while i < s.w - 30.0 {
            let (x, y) = to_world(&s, s.shift - s.w * 0.5 + i, s.front_b - s.d + j);
            let e = read(&format!("place {} {} {} floor {}\n", kind, tenth(x), tenth(y), k + 1));
            let (wrong, _, stands) = indoors::check_placed(&mut p.g.world, &e, &e.pieces_placed[0]);
            if stands && !wrong {
                return Some((x, y));
            }
            i += 16.0;
        }
        j += 16.0;
    }
    None
}

fn typed(t: &mut Tally, p: &mut Play) {
    let (x, y) = match free(p, "plant", 0) {
        Some(v) => v,
        None => {
            t.check(false, "a free place for a plant");
            return;
        }
    };
    let (xs, ys) = (tenth(x), tenth(y));
    let line = format!("place plant {} {} floor 1", xs, ys);
    let said = p.tell(&format!("place plant {} {} turn 0", xs, ys));
    t.check(said.starts_with(&format!("place plant {} {} turn 0 floor 1: adds 1 (1 change not saved)", xs, ys)), &format!("place with its place typed: {}", said));
    p.settle();
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "`place` typed");
    let said = p.down("what", x, y, 0);
    t.check(said == format!("plant at {} {} floor 1, {} m away, placed by line 2: {} {}", xs, ys, 0, "place plant", &text.trim_end()[12..]), &format!("what on a placed piece: {}", said));
    let said = p.tell(&format!("remove plant {} {} within 1", xs, ys));
    t.check(said.contains(": takes out 1 placing line (2 changes not saved)"), &format!("remove typed takes the file's line: {}", said));
    let said = p.tell(&format!("remove plant {} {} within 1", xs, ys));
    t.check(said.contains("takes nothing, no line added; nothing there"), &format!("and then takes nothing: {}", said));
    p.all_back();
    fresh(t, &p.g.world, CCX, CCY, "", "undone");
    let _ = line;

    // what the seed has upstairs, all of it
    let list = p.pieces();
    let count = list.iter().filter(|q| q.floor == 1).count();
    let lamps = list.iter().filter(|q| q.floor == 1 && q.kind == TABLE_LAMP).count();
    let (hx, hy) = house_centre(&p.s);
    let said = p.tell(&format!("remove furniture {} {} floor 2", tenth(hx), tenth(hy)));
    t.check(said == format!("remove furniture {} {} floor 2: takes {} (1 change not saved)", tenth(hx), tenth(hy), count) && count > 0 && lamps <= count, &format!("remove furniture of a floor: {}", said));
    p.settle();
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "`remove furniture`");
    p.all_back();

    // without its place: the house one stands in, else the one looked at
    let kept = (p.g.ch.x, p.g.ch.y, p.g.ch.z);
    p.g.ch.x = hx;
    p.g.ch.y = hy;
    p.g.ch.z = p.floor_z(0);
    let want = format!("remove furniture {} {} floor 2: takes {} (1 change not saved)", tenth(hx), tenth(hy), count);
    let said = p.tell("remove furniture floor 2");
    t.check(said == want, &format!("the house one stands in: {}", said));
    p.all_back();
    p.g.ch.x = kept.0;
    p.g.ch.y = kept.1;
    p.g.ch.z = kept.2;
    let (x, y) = free(p, "plant", 0).unwrap_or((hx, hy));
    let said = p.down("remove furniture floor 2", x, y, 0);
    t.check(said == want, &format!("else the house looked at: {}", said));
    p.all_back();
}

// An eye 40 before a piece at half its height, and the piece's middle.
pub(crate) fn front(s: &HouseSpec, q: &Piece) -> ([f64; 3], [f64; 3]) {
    let (x, y) = piece_at(s, q);
    let (vx, vy) = housewalk::looks(s, q.turn);
    let z = s.base + housewalk::GROUND_UP + (q.floor as f64) * 90.0 + q.base + q.height * 0.5;
    ([x + vx * 40.0, y + vy * 40.0, z], [x, y, z])
}

fn by_look(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    let list = p.pieces();
    // a nightstand without a lamp that is seen from before it, with the seed's sizes
    let mut found = None;
    for q in list.iter() {
        if q.kind == NIGHTSTAND && found.is_none() && !list.iter().any(|l| stands_on(l, q)) {
            let (eye, at) = front(&s, q);
            let (xs, ys, _, _) = mid(&s, q);
            if p.say("what", eye, at).starts_with(&format!("nightstand at {} {} floor {}, ", xs, ys, q.floor + 1)) {
                found = Some(*q);
            }
        }
    }
    let stand = match found {
        Some(v) => v,
        None => {
            t.check(false, "a nightstand seen from before it");
            return;
        }
    };
    let (xs, ys, x, y) = mid(&s, &stand);
    let (eye, at) = front(&s, &stand);
    let k = stand.floor;
    let top = p.floor_z(k) + stand.height;

    // bare `remove` takes it
    let said = p.say("remove", eye, at);
    t.check(said == format!("remove nightstand {} {} floor {}: takes 1 (1 change not saved)", xs, ys, k + 1), &format!("bare remove takes the piece looked at: {}", said));
    p.settle();
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "a piece taken by look");
    p.all_back();

    // a lamp of the file's on it: looked at its top, and taken along with it
    let said = p.say("place table-lamp", [x, y, top + 20.0], [x, y, top]);
    t.check(said.contains(&format!(" up {}: adds 1 (", stand.height)) && said.contains(&format!(" floor {} turn ", k + 1)), &format!("a table lamp looked at the top of a piece stands on it: {}", said));
    p.settle();
    let said = p.say("what", [x, y, top + 30.0], [x, y, top]);
    t.check(said.starts_with("table-lamp at ") && said.contains("placed by line 2: "), &format!("what on the lamp: {}", said));
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "a lamp on its stand");
    let said = p.say("remove nightstand", [x, y, top + 30.0], [x, y, top]);
    t.check(said.starts_with("you are looking at no nightstand; "), &format!("the lamp comes first: {}", said));
    let said = p.say("remove nightstand", eye, at);
    t.check(said == format!("remove nightstand {} {} floor {}: takes 1, and the lamp on it (2 changes not saved)", xs, ys, k + 1), &format!("`remove KIND` by look, the stand's lamp with it: {}", said));
    t.check(!p.text().contains("place "), "the lamp's line is gone");
    p.settle();
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "the seed's stand and the file's lamp taken");
    p.tell("undo");
    let said = p.tell(&format!("remove nightstand {} {} floor {}", xs, ys, k + 1));
    t.check(said.contains(": takes 1, and the lamp on it (2 changes"), &format!("typed, the same: {}", said));
    p.all_back();

    // the file's own stand with a lamp: one change takes both lines
    let (fx, fy) = match free(p, "nightstand", 0) {
        Some(v) => v,
        None => {
            t.check(false, "a free place for a nightstand");
            return;
        }
    };
    p.tell(&format!("place nightstand {} {}", tenth(fx), tenth(fy)));
    p.settle();
    let said = p.down("place table-lamp", fx, fy, 0);
    t.check(said.contains(" up ") && said.contains(": adds 1 (2 changes"), &format!("a lamp on a placed stand: {}", said));
    p.settle();
    let said = p.tell(&format!("remove nightstand {} {} within 1", tenth(fx), tenth(fy)));
    t.check(said.contains(": takes out 1 placing line, and the lamp on it (3 changes"), &format!("the file's stand takes the file's lamp: {}", said));
    t.check(!p.text().contains("place "), "both lines are gone");
    p.settle();
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "the file's stand and lamp taken");
    p.tell("undo");
    p.settle();
    let said = p.say("remove nightstand", [fx, fy, p.floor_z(0) + 80.0], [fx, fy, p.floor_z(0)]);
    t.check(said.starts_with("you are looking at no nightstand"), &format!("and by look from above, the lamp is first: {}", said));
    let said = p.down("remove", fx, fy, 0);
    t.check(said.contains("place table-lamp ") && said.contains(": line taken out (3 changes"), &format!("a placed piece by look loses its line: {}", said));
    p.all_back();

    // a rug, where nothing on it is hit first
    let mut seen = String::new();
    for q in list.iter() {
        if q.kind != RUG || seen.len() > 0 {
            continue;
        }
        for c in [(-0.8, -0.8), (0.8, -0.8), (-0.8, 0.8), (0.8, 0.8), (0.0, 0.0)] {
            let (x, y) = to_world(&s, s.shift - s.w * 0.5 + q.x + q.hx * c.0, s.front_b - s.d + q.y + q.hy * c.1);
            let said = p.down("what", x, y, q.floor);
            if said.starts_with("rug at ") {
                seen = said;
                break;
            }
        }
    }
    t.check(seen.len() > 0, &format!("a rug is met where nothing on it is: {}", seen));
}

// The inner faces of the house's walls on storey k: a point on the face, and the way it looks.
pub(crate) fn faces(w: &World, s: &HouseSpec, k: usize) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = Vec::new();
    for i in 0..w.slots.len() {
        for n in 0..w.slots[i].open.len() {
            let h = &w.slots[i].open[n];
            if !(w.slots[i].live && h.spec.lcx == s.lcx && h.spec.lcy == s.lcy) {
                continue;
            }
            for r in h.walls.iter() {
                if r.floor != k {
                    continue;
                }
                let b = r.b;
                let sides = if r.along_i { [((b.a0 + b.a1) * 0.5, b.f0, 0.0, -1.0), ((b.a0 + b.a1) * 0.5, b.f1, 0.0, 1.0)] } else { [(b.a0, (b.f0 + b.f1) * 0.5, -1.0, 0.0), (b.a1, (b.f0 + b.f1) * 0.5, 1.0, 0.0)] };
                for c in sides {
                    for step in [-60.0, 0.0, 60.0] {
                        let (a, f) = if r.along_i { (c.0 + step, c.1) } else { (c.0, c.1 + step) };
                        if h.inside_footprint(a + c.2 * 30.0, f + c.3 * 30.0) && b.has(a - c.2, f - c.3) {
                            out.push(([a, f], [c.2, c.3]));
                        }
                    }
                }
            }
        }
    }
    out
}

// At walls, at floors, through a window, at an upper storey and down a stair.
fn put_by_look(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    p.settle();
    let walls = faces(&p.g.world, &s, 0);
    // flat on a wall, the back to it, at the height looked at
    let (mut picture, mut sofa) = (String::new(), String::new());
    let mut wrongs = String::new();
    for &(at, n) in walls.iter() {
        let (x, y) = to_world(&s, at[0], at[1]);
        let (ex, ey) = to_world(&s, at[0] + n[0] * 50.0, at[1] + n[1] * 50.0);
        let z = p.floor_z(0);
        if picture.len() == 0 {
            let said = p.say("place picture", [ex, ey, z + 50.0], [x, y, z + 50.0]);
            if said.contains(": adds 1 (") {
                picture = said;
                let q = p.pieces().pop().unwrap();
                let (a, f) = (s.shift - s.w * 0.5 + q.x, s.front_b - s.d + q.y);
                let off = (a - at[0]) * n[0] + (f - at[1]) * n[1];
                let deep = if n[0] != 0.0 { q.hx } else { q.hy };
                t.check(q.kind == PICTURE && (off - deep - 0.5).abs() < 0.2 && (q.base + q.height * 0.5 - 50.0).abs() < 0.2, &format!("a picture at a wall hangs flat on it at the height looked at: {} ({} off, {} up)", picture, off - deep, q.base));
                p.all_back();
            } else {
                wrongs = said;
                p.tell("undo");
            }
        }
        if sofa.len() == 0 {
            let said = p.say("place plant", [ex, ey, z + 30.0], [x, y, z + 30.0]);
            if said.contains(": adds 1 (") {
                sofa = said;
                let q = p.pieces().pop().unwrap();
                let (a, f) = (s.shift - s.w * 0.5 + q.x, s.front_b - s.d + q.y);
                let off = (a - at[0]) * n[0] + (f - at[1]) * n[1];
                let deep = if n[0] != 0.0 { q.hx } else { q.hy };
                let (fa, ff) = worldgen::furnish::front_of(q.turn);
                t.check((off - deep - 4.0).abs() < 0.2 && fa == n[0] && ff == n[1], &format!("a piece at a wall stands 4 off it with its back to it: {} ({} off)", sofa, off - deep));
                p.all_back();
            } else {
                wrongs = said;
                p.tell("undo");
            }
        }
        if picture.len() > 0 && sofa.len() > 0 {
            break;
        }
    }
    t.check(picture.len() > 0 && sofa.len() > 0, &format!("a wall to hang a picture on and one to stand a plant at (of {} places): {}", walls.len(), wrongs));
    p.all_back();

    // on a floor, front to the eye
    let (x, y) = free(p, "armchair", 0).unwrap_or((s.lcx, s.lcy));
    let z = p.floor_z(0);
    for c in [(40.0, 0.0), (-40.0, 0.0), (0.0, 40.0), (0.0, -40.0)] {
        let q = housewalk::quarter(&s, indoors::degrees(c.0, c.1));
        let (vx, vy) = housewalk::looks(&s, q);
        let said = p.say("place plant", [x + c.0, y + c.1, z + 60.0], [x, y, z]);
        let want = format!("place plant {} {} floor 1 turn {}: adds ", tenth(x), tenth(y), indoors::degrees(vx, vy));
        t.check(said.starts_with(&want), &format!("on a floor, front to the eye: {}", said));
        p.all_back();
    }
    let said = p.say("place plant turn 100 look 7", [x + 40.0, y, z + 60.0], [x, y, z]);
    let q = housewalk::quarter(&s, 100.0);
    let (vx, vy) = housewalk::looks(&s, q);
    t.check(said.contains(&format!(" turn {} look 7:", indoors::degrees(vx, vy))), &format!("a typed turn is kept, to the exact quarter: {}", said));
    p.all_back();

    // upstairs
    let (ux, uy) = free(p, "plant", 1).unwrap_or((s.lcx, s.lcy));
    let said = p.down("place plant", ux, uy, 1);
    t.check(said.contains(" floor 2 turn ") && said.contains(": adds 1 ("), &format!("at an upper floor: {}", said));
    p.settle();
    let said = p.down("what", ux, uy, 1);
    t.check(said.starts_with("plant at ") && said.contains(" floor 2, "), &format!("what upstairs: {}", said));
    let text = p.text();
    fresh(t, &p.g.world, CCX, CCY, &text, "placed upstairs by look");
    p.all_back();

    // from outside through a window
    let mut through = String::new();
    let mut windows = Vec::new();
    for i in 0..p.g.world.slots.len() {
        for h in p.g.world.slots[i].open.iter() {
            if h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                for c in h.cuts.iter() {
                    if !c.door && c.side >= 0 && c.floor == 0 {
                        windows.push(*c);
                    }
                }
            }
        }
    }
    for c in windows.iter() {
        let m = (c.lo + c.hi) * 0.5;
        let n = [[0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]][c.side as usize];
        let (a, f) = if c.along_i { (m, (c.t0 + c.t1) * 0.5) } else { ((c.t0 + c.t1) * 0.5, m) };
        let mz = (c.z0 + c.z1) * 0.5;
        let (ex, ey) = to_world(&s, a + n[0] * 60.0, f + n[1] * 60.0);
        let (tx, ty) = to_world(&s, a - n[0] * 60.0, f - n[1] * 60.0);
        let said = p.say("place plant", [ex, ey, mz + 30.0], [tx, ty, mz - 30.0]);
        if said.contains(" floor 1 turn ") && said.contains(": adds 1") {
            through = said;
            break;
        }
        p.tell("undo");
    }
    t.check(through.len() > 0, &format!("through a window, from outside ({} windows): {}", windows.len(), through));
    p.all_back();

    // down the stairs' opening to the floor below
    let mut stair = None;
    for i in 0..p.g.world.slots.len() {
        for h in p.g.world.slots[i].open.iter() {
            if h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                for f in h.stairs.iter() {
                    if f.floor == 0 {
                        stair = Some(f.b);
                    }
                }
            }
        }
    }
    let mut down = String::new();
    if let Some(b) = stair {
        for i in 1..12 {
            for j in 1..12 {
                let (a, f) = (b.a0 + (b.a1 - b.a0) * (i as f64) / 12.0, b.f0 + (b.f1 - b.f0) * (j as f64) / 12.0);
                let (x, y) = to_world(&s, a, f);
                let z = p.floor_z(1);
                if down.len() == 0 {
                    let said = p.say("place plant", [x, y, z + 40.0], [x, y, z - 90.0]);
                    if said.contains(" floor 1 turn ") {
                        down = said;
                    }
                    p.tell("undo");
                }
            }
        }
    }
    t.check(down.len() > 0, &format!("down a stair, the storey is that of what was hit: {}", down));
    p.all_back();
}

fn refusals(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    let (hx, hy) = house_centre(&s);
    // outside: the ground by the eye's side of nothing
    let ground = p.g.world.surface(hx, hy);
    let mut out = None;
    for d in 1..60 {
        let (x, y) = (hx + (d as f64) * 40.0, hy);
        if out.is_none() && indoors::houses(&mut p.g.world, x, y, 60.0).len() == 0 {
            out = Some((x, y));
        }
    }
    let (ox, oy) = out.unwrap_or((hx + 4000.0, hy));
    let said = p.say("place sofa", [ox, oy, ground + 300.0], [ox, oy + 1.0, ground]);
    t.check(said == "furniture stands in a house: look at a floor or a wall indoors", &format!("nothing indoors met: {}", said));
    let said = p.tell(&format!("place sofa {} {}", tenth(ox), tenth(oy)));
    t.check(said.ends_with("adds nothing, no line added; in no house"), &format!("typed where no house is: {}", said));
    let said = p.tell(&format!("place sofa {} {} floor 9", tenth(hx), tenth(hy)));
    t.check(said.contains("adds nothing, no line added; no such floor, the house there has "), &format!("a floor the house has not: {}", said));
    let said = p.tell(&format!("remove sofa {} {} floor 9", tenth(hx), tenth(hy)));
    t.check(said.contains("takes nothing, no line added; no such floor"), &format!("removing on it: {}", said));
    let said = p.tell(&format!("remove furniture {} {}", tenth(ox), tenth(oy)));
    t.check(said.ends_with("takes nothing, no line added; in no house"), &format!("remove furniture where no house is: {}", said));
    let said = p.tell("place sofa 1 2 wide 500");
    t.check(said.starts_with("expected a width"), &format!("a size out of range: {}", said));

    // the player: a piece that would stand round him
    let (x, y) = free(p, "wardrobe", 0).unwrap_or((s.lcx, s.lcy));
    let kept = (p.g.ch.x, p.g.ch.y, p.g.ch.z);
    p.g.ch.x = x;
    p.g.ch.y = y;
    p.g.ch.z = p.floor_z(0);
    let line = format!("place wardrobe {} {}", tenth(x), tenth(y));
    let said = p.tell(&line);
    t.check(said == "you are standing there: step back" && p.text() == "", &format!("place round the figure: {}", said));
    let said = p.tell(&format!("place rug {} {}", tenth(x), tenth(y)));
    t.check(said.contains("adds 1"), &format!("a rug stops nobody: {}", said));
    p.all_back();
    p.g.ch.z = p.floor_z(1);
    let said = p.tell(&line);
    t.check(said.contains("adds 1"), &format!("on another storey than the figure's: {}", said));
    let said = p.tell(&format!("remove wardrobe {} {} within 1", tenth(x), tenth(y)));
    t.check(said.contains("takes out 1"), &format!("removing is never refused: {}", said));
    p.g.ch.z = p.floor_z(0);
    let said = p.tell("undo");
    t.check(said == "you are standing there: step back", &format!("undo that brings it back round the figure: {}", said));
    p.g.ch.x = kept.0;
    p.g.ch.y = kept.1;
    p.g.ch.z = kept.2;
    p.all_back();

    // a house with furniture lines that is taken
    p.tell(&format!("place rug {} {}", tenth(x), tenth(y)));
    p.tell(&format!("remove furniture {} {} floor 2", tenth(hx), tenth(hy)));
    let said = p.tell(&format!("remove house {} {}", tenth(hx), tenth(hy)));
    t.check(said.contains("; 2 lines of furniture were for the house as it was ("), &format!("the house the lines were for is taken: {}", said));
    p.all_back();

    // a wall is the house, and not while one is in it
    p.settle();
    let walls = faces(&p.g.world, &s, 0);
    let mut said = String::new();
    p.g.ch.x = hx;
    p.g.ch.y = hy;
    p.g.ch.z = p.floor_z(0);
    for &(at, n) in walls.iter() {
        let (x, y) = to_world(&s, at[0], at[1]);
        let (ex, ey) = to_world(&s, at[0] + n[0] * 40.0, at[1] + n[1] * 40.0);
        let z = p.floor_z(0) + 75.0;
        if said.len() == 0 && p.say("what", [ex, ey, z], [x, y, z]).starts_with("house at ") {
            said = p.say("remove", [ex, ey, z], [x, y, z]);
        }
    }
    t.check(said == "you are standing there: step back", &format!("remove at a wall of the house one is in: {}", said));
    p.g.ch.x = kept.0;
    p.g.ch.y = kept.1;
    p.g.ch.z = kept.2;
    p.all_back();
}

// A walk-in shed stays a thing where there are rooms: its walls are not a house's.
fn shed(t: &mut Tally, p: &mut Play) {
    let mut chunks = Chunks::new();
    let (hx, hy) = house_centre(&p.s);
    let mut list = chunks.within(&mut p.g.world, edits::SHED, hx, hy, 3000.0);
    list.truncate(12);
    let (mut seen, mut wrong) = (0, String::new());
    for (_far, q) in list.iter() {
        // (open only near the camera)
        settle(&mut p.g.world, chunk_of(q.x), chunk_of(q.y));
        for c in [(90.0, 0.0), (-90.0, 0.0), (0.0, 90.0), (0.0, -90.0)] {
            let said = p.say("what", [q.x + c.0, q.y + c.1, q.z0 + 25.0], [q.x, q.y, q.z0 + 25.0]);
            seen += said.starts_with("shed at ") as usize;
            if said.starts_with("house at ") {
                wrong = said;
            }
        }
    }
    p.settle();
    t.check(seen > 0 && wrong.is_empty(), &format!("a walk-in shed is a shed where there are rooms ({} looks at {} sheds): {}", seen, list.len(), wrong));
}

// A garden's name for what is indoors.
fn hint(t: &mut Tally, p: &mut Play) {
    let s = p.s;
    let (x, y) = free(p, "dining-table", 0).unwrap_or((s.lcx, s.lcy));
    p.tell(&format!("place dining-table {} {}", tenth(x), tenth(y)));
    p.settle();
    let said = p.down("remove table", x, y, 0);
    t.check(said == "you are looking at no table; indoors that is a dining-table: remove dining-table", &format!("a garden's name indoors: {}", said));
    p.all_back();
}

// The same words whatever is loaded: a game that has built nothing answers a typed command as this one does.
fn unloaded(t: &mut Tally, p: &mut Play) {
    let (hx, hy) = house_centre(&p.s);
    let lines = [format!("place plant {} {}", tenth(hx), tenth(hy)), format!("remove furniture {} {} floor 2", tenth(hx), tenth(hy)), format!("remove rug {} {} within 2000", tenth(hx), tenth(hy))];
    let mut cold = crate::things::grid_game();
    cold.world.set_rich(true);
    cold.world.set_houses(true);
    let mut same = true;
    let mut last = String::new();
    for line in lines.iter() {
        let a = p.tell(line);
        let b = editor::command(&mut cold, line, [0.0, 0.0, 3000.0], [0.0, 0.0, -1.0]).map_or(String::new(), |v| v[0].clone());
        same = same && a == b;
        last = format!("{} / {}", a, b);
    }
    t.check(same && cold.world.get(chunk_of(hx), chunk_of(hy)).is_none(), &format!("typed commands answer the same with nothing loaded: {}", last));
    p.all_back();
    let mut off = crate::things::grid_game();
    off.world.set_rich(true);
    let said = editor::command(&mut off, &lines[0], [0.0, 0.0, 3000.0], [0.0, 0.0, -1.0]).map_or(String::new(), |v| v[0].clone());
    let other = editor::command(&mut off, &lines[1], [0.0, 0.0, 3000.0], [0.0, 0.0, -1.0]).map_or(String::new(), |v| v[0].clone());
    t.check(said == "there are no rooms here: start with FANG_HOUSES=1" && other == said, &format!("without rooms: {}", said));
    p.said.push(said);
}

fn console(t: &mut Tally) {
    let mut p = match play() {
        Some(v) => v,
        None => {
            t.check(false, "a house of two storeys with a nightstand and a rug");
            return;
        }
    };
    typed(t, &mut p);
    by_look(t, &mut p);
    put_by_look(t, &mut p);
    hint(t, &mut p);
    shed(t, &mut p);
    refusals(t, &mut p);
    unloaded(t, &mut p);
    let help = editor::command(&mut p.g, "help edit", [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap_or_default();
    let blank = fang::font::glyph_rows(b' ');
    let mut bad = String::new();
    for line in p.said.iter().chain(help.iter()) {
        for c in line.bytes() {
            if c != b' ' && fang::font::glyph_rows(c) == blank {
                bad.push(c as char);
            }
        }
    }
    t.check(bad.len() == 0 && p.said.len() > 40, &format!("the HUD's font has every character of {} answers: '{}'", p.said.len(), bad));
}

// Builds what is stale or missing, one piece of work a step: how many chunks were built, the time of all and of the longest step.
fn rebuild(w: &mut World) -> (usize, f64, f64) {
    let was: Vec<u32> = w.slots.iter().map(|s| s.made).collect();
    let (mut all, mut worst) = (0.0, 0.0f64);
    let mut n = 0;
    while n < 1000 {
        let start = std::time::Instant::now();
        w.prefetch_house(CCX, CCY);
        let built = w.build_next(CCX, CCY);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if !built {
            break;
        }
        all += ms;
        worst = worst.max(ms);
        n += 1;
    }
    let chunks = (0..was.len()).filter(|i| w.slots[*i].made != was[*i]).count();
    (chunks, all, worst)
}

// `editcheck times`: one furniture edit in the start town with rooms, and a look that meets what is in them.
pub fn times() {
    let mut p = match play() {
        Some(v) => v,
        None => return,
    };
    let s = p.s;
    let (x, y) = free(&mut p, "plant", 0).unwrap_or((s.lcx, s.lcy));
    let z = p.floor_z(0);
    let (eye, at) = ([x + 40.0, y, z + 50.0], [x, y, z]);
    let timed = |p: &mut Play, line: &str, eye: [f64; 3], at: [f64; 3]| {
        let start = std::time::Instant::now();
        let said = p.say(line, eye, at);
        (start.elapsed().as_secs_f64() * 1000.0, said)
    };
    let list = p.pieces();
    // a piece of the seed seen from before it
    let mut seen = (eye, at);
    for q in list.iter() {
        if q.kind == NIGHTSTAND {
            let (e, a) = front(&s, q);
            if p.say("what", e, a).starts_with("nightstand at ") {
                seen = (e, a);
                break;
            }
        }
    }
    p.g.editor.forget();
    let first = timed(&mut p, "what", seen.0, seen.1).0;
    let mut kept = 0.0;
    for _n in 0..20 {
        kept += timed(&mut p, "what", seen.0, seen.1).0 / 20.0;
    }
    println!("a look in a room ({} pieces in the house): the first {:.2} ms, then {:.2} ms", list.len(), first, kept);
    let line = format!("place plant {} {}", tenth(x), tenth(y));
    for (what, line, view) in [("place by look", "place plant", (eye, at)), ("remove by look", "remove", seen), ("place typed", line.as_str(), (eye, at)), ("undo", "undo", (eye, at))] {
        let (mut command, mut build, mut frame, mut chunks) = (0.0f64, 0.0f64, 0.0f64, 0);
        let mut said = String::new();
        for _n in 0..10 {
            if what == "undo" {
                timed(&mut p, "place plant", eye, at);
                rebuild(&mut p.g.world);
            }
            let (ms, answer) = timed(&mut p, line, view.0, view.1);
            let r = rebuild(&mut p.g.world);
            command += ms / 10.0;
            build += r.1 / 10.0;
            frame = frame.max(ms + r.2);
            chunks = chunks.max(r.0);
            said = answer;
            if what != "undo" {
                timed(&mut p, "undo", eye, at);
                rebuild(&mut p.g.world);
            }
        }
        println!("one furniture edit, {} ({}):", what, said);
        println!("    command {:.2} ms, {} chunk built again in {:.2} ms, command and its longest build in one frame at most {:.2} ms", command, chunks, build, frame);
    }
}

pub fn run(t: &mut Tally) {
    changes(t);
    console(t);
}
