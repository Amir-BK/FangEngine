// propview - every prop of the game by itself, as triangles, for the page they are judged on (tools/prop-page.sh, docs/design/props.md).
//   propview export FILE     writes FILE.json (what each is, where it stands, its size) and FILE.bin (22 bytes a triangle: three corners of
//                            three i16 each, times the prop's `scale` in game units; the colour, 3 bytes; the material, 1)
//   propview where           prints views of the towns' props in the island, for tools/room-sheet.sh
//   propview solids [N] [plain]   prints what stops people and cars at the port, the landings and in some towns: a prop drawn anew must not change it (the
//                            same of the commit before, and diff)
//   propview near X Y        the towns' props within 160 units of a place, with their numbers
//   propview list            only prints the names and the triangles of each
// A prop here is what stands, lies or hangs in the world and is no building, vehicle, person, tree or weapon in a hand. What is drawn by a
// function of its own is asked for by itself; the set pieces of the port, the landing, the fishermen's place and the airfields are cut
// out of the island's chunks, so they are the real ones.

use fang::batch::{Batch, MAT_PLAIN};
use fang::color::Color;
use fang::math::Vec3;
use survival::craft::{PROP_BARREL, PROP_CRATE};
use survival::item;
use worldgen::airbase::{self, Solid};
use worldgen::airfield::Airfield;
use worldgen::furnish::{kind_name, Piece, BOOKSHELF, COUNTER, KINDS, OF_SEED, PICTURE, RUG, SIZES, SINK, TABLE, WARDROBE};
use worldgen::hash::Seed;
use worldgen::places::{Spot, FERRY, FISHERS, PORT};
use worldgen::terrain::Ctx;
use worldlib::beds;
use worldlib::solids::Here;
use worldlib::yardlife;
use worldlib::chunk::surf;
use worldlib::clutter;
use worldlib::doors::Doors;
use worldlib::furniture::{add_piece, Place};
use worldlib::game::Game;
use worldlib::gfx::Pal;
use worldlib::groundcover;
use worldlib::housewalk::{HouseWalk, PlanSlot};
use worldlib::mats::{MAT_ASPHALT, MAT_GRASS, MAT_GROUND, MAT_KERB, MAT_STREET, MAT_VERGE, MAT_WATER};
use worldlib::parks;
use worldlib::roomuse;
use worldlib::samples::samples;
use worldlib::shapes::pt;
use worldlib::survive_camp;
use worldlib::survive_loot::item_meshes;
use worldlib::townprops::{self as town, Prop};

struct Shown {
    id: String,
    group: &'static str,
    name: String,
    place: &'static str,
    tris: Vec<([Vec3; 3], Color, u8)>,
}

struct Book {
    all: Vec<Shown>,
}

impl Book {
    fn add(&mut self, group: &'static str, id: &str, name: &str, place: &'static str, b: &Batch) {
        let mut tris = Vec::new();
        for t in 0..b.colors.len() {
            let p = |c: usize| b.positions[b.indices[t * 3 + c] as usize];
            tris.push(([p(0), p(1), p(2)], b.colors[t], b.mats[t]));
        }
        self.put(group, id, name, place, tris);
    }

    fn put(&mut self, group: &'static str, id: &str, name: &str, place: &'static str, tris: Vec<([Vec3; 3], Color, u8)>) {
        if tris.is_empty() {
            eprintln!("propview: nothing of {}", id);
            return;
        }
        let slug: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        if self.all.iter().any(|s| s.id == slug) {
            eprintln!("propview: two of {}", slug);
            std::process::exit(1);
        }
        self.all.push(Shown { id: slug, group: group, name: name.to_string(), place: place, tris: tris });
    }
}

const ROOMS: &str = "In the rooms of houses and public buildings";

fn furniture(book: &mut Book, pal: &Pal) {
    let piece = |kind: u8, n: usize, tint: u32, used: u8, turned: bool| -> Batch {
        let all: Vec<(u8, f64, f64, f64)> = SIZES.iter().filter(|s| s.0 == kind).cloned().collect();
        let s = all[n % all.len()];
        let p = Piece { kind: kind, floor: 0, room: 0, x: 0.0, y: 0.0, hx: s.1 * 0.5, hy: s.2 * 0.5, base: 0.0, height: s.3, turn: 0, blocks: true, house: 7, tint: tint, state: OF_SEED };
        // (as town::draw_pieces has it: +u on the viewer's left)
        let ux = if turned { -1.0 } else { 1.0 };
        let at = Place { x: 0.0, y: 0.0, ux: ux, uy: 0.0, vx: 0.0, vy: 1.0, z: 0.0, storey: 100.0, used: used };
        let mut b = Batch::new();
        add_piece(&mut b, &p, &at, pal);
        b
    };
    for kind in 0..KINDS as u8 {
        if kind == PICTURE {
            continue;
        }
        let name = kind_name(kind);
        let n = if kind == RUG { 2 } else { 0 };
        book.add("Furniture", &format!("furniture {}", name), name, ROOMS, &piece(kind, n, 7 * 31 + kind as u32, roomuse::HOME, true));
    }
    for tint in 0..12 {
        book.add("Pictures on walls", &format!("picture {}", tint), &format!("picture {}", tint + 1), "On the walls of homes", &piece(PICTURE, 0, tint, roomuse::HOME, true));
    }
    let uses: [(u8, u8, &str, &'static str); 10] = [
        (TABLE, roomuse::CLASS, "school desk", "Classrooms"),
        (TABLE, roomuse::MESS, "mess table", "Canteens of barracks and prison"),
        (WARDROBE, roomuse::OFFICE, "steel locker", "Offices and public buildings"),
        (BOOKSHELF, roomuse::OFFICE, "shelf of files", "Offices"),
        (BOOKSHELF, roomuse::SALES, "shop shelf", "Shops"),
        (BOOKSHELF, roomuse::STORE, "store shelf", "Stores and warehouses"),
        (BOOKSHELF, roomuse::PARTS, "shelf of parts", "Workshops, petrol station"),
        (BOOKSHELF, roomuse::LAB, "laboratory shelf", "Laboratory"),
        (COUNTER, roomuse::OFFICE, "office counter", "Police station, ticket offices"),
        (SINK, roomuse::LAB, "laboratory sink", "Laboratory"),
    ];
    for (kind, used, name, place) in uses {
        book.add("Furniture", &format!("furniture {}", name), name, place, &piece(kind, 0, 5, used, true));
    }
    // (what stands on them differs from one to the next)
    for n in 2..5u32 {
        book.add("Furniture", &format!("furniture bookshelf {}", n), &format!("bookshelf {}", n), ROOMS, &piece(BOOKSHELF, n as usize, 77 + 5 * n, roomuse::HOME, true));
    }
    for (used, name, place) in [(roomuse::OFFICE, "shelf of files", "Offices"), (roomuse::SALES, "shop shelf", "Shops"), (roomuse::STORE, "store shelf", "Stores and warehouses"), (roomuse::PARTS, "shelf of parts", "Workshops, petrol station"), (roomuse::LAB, "laboratory shelf", "Laboratory")] {
        book.add("Furniture", &format!("furniture {} 2", name), &format!("{} 2", name), place, &piece(BOOKSHELF, 0, 23, used, true));
    }
}

// The things of the towns: kind, tint, length and width as the towns lay them.
fn towns(book: &mut Book, pal: &Pal) {
    let prop = |kind: u8, tint: u8, len: f64, wid: f64, seed: i32| Prop { kind: kind, x: 0.0, y: 0.0, ux: 1.0, uy: 0.0, len: len, wid: wid, tint: tint, seed: seed };
    let street = "Along the streets of towns";
    let garden = "Gardens of houses";
    let farm = "Farms";
    let list: Vec<(&'static str, &str, &'static str, Prop)> = vec![
        ("Streets", "street bench", street, prop(town::PROP_BENCH, 1, 20.0, 20.0, 1)),
        ("Streets", "street lamp", street, prop(town::PROP_LAMP, 0, 10.0, 10.0, 1)),
        ("Streets", "power pole", street, prop(town::PROP_POLE, 0, 12.0, 12.0, 1)),
        ("Streets", "hydrant", street, prop(town::PROP_HYDRANT, 0, 14.0, 14.0, 1)),
        ("Streets", "stop sign", street, prop(town::PROP_SIGN, 3, 8.0, 8.0, 0)),
        ("Streets", "crossing sign", street, prop(town::PROP_SIGN, 4, 8.0, 8.0, 0)),
        ("Streets", "street name sign", street, prop(town::PROP_SIGN, 5, 8.0, 8.0, 0)),
        ("Streets", "speed limit sign", street, prop(town::PROP_SIGN, 6, 8.0, 8.0, 0)),
        ("Gardens", "mailbox>letter box", garden, prop(town::PROP_MAILBOX, 0, 14.0, 14.0, 1)),
        ("Gardens", "mailbox red>letter box red", garden, prop(town::PROP_MAILBOX, 1, 14.0, 14.0, 2)),
        ("Gardens", "rubbish bin>dustbin", garden, prop(town::PROP_BIN, 0, 22.0, 22.0, 1)),
        ("Gardens", "rubbish bin blue>dustbin green", garden, prop(town::PROP_BIN, 1, 22.0, 22.0, 2)),
        ("Gardens", "garden bench", garden, prop(town::PROP_BENCH, 0, 66.0, 20.0, 1)),
        ("Gardens", "garden table", garden, prop(town::PROP_TABLE, 0, 70.0, 56.0, 1)),
        ("Gardens", "garden table white>garden table green", garden, prop(town::PROP_TABLE, 1, 70.0, 56.0, 2)),
        ("Gardens", "washing line", garden, prop(town::PROP_WASHING, 0, 150.0, 10.0, 5)),
        ("Gardens", "vegetable patch", garden, prop(town::PROP_VEG, 0, 160.0, 96.0, 3)),
        ("Gardens", "flower bed", garden, prop(town::PROP_FLOWERS, 0, 110.0, 18.0, 1)),
        ("Gardens", "flower bed yellow", garden, prop(town::PROP_FLOWERS, 1, 110.0, 18.0, 2)),
        ("Gardens", "shrub", garden, prop(town::PROP_SHRUB, 1, 30.0, 30.0, 4)),
        ("Gardens", "garden shed", garden, prop(town::PROP_SHED, 0, 96.0, 74.0, 1)),
        ("Gardens", "water pump", garden, prop(town::PROP_PUMP, 0, 50.0, 50.0, 1)),
        ("Gardens", "well", garden, prop(town::PROP_WELL, 0, 98.0, 80.0, 1)),
        ("Gardens", "well of concrete", garden, prop(town::PROP_WELL, 1, 98.0, 80.0, 1)),
        ("Gardens", "garden shed 2", garden, prop(town::PROP_SHED, 1, 96.0, 74.0, 1)),
        ("Gardens", "garden shed 3", garden, prop(town::PROP_SHED, 2, 96.0, 74.0, 1)),
        ("Fences", "picket fence>lath fence", garden, prop(town::PROP_PICKET, 0x80, 80.0, 4.0, 1)),
        ("Fences", "hedge", garden, prop(town::PROP_HEDGE, 0x80, 80.0, 18.0, 1)),
        ("Fences", "rail fence", farm, prop(town::PROP_RAIL, 0x80, 80.0, 4.0, 1)),
        ("Fences", "board fence", garden, prop(town::PROP_BOARD, 0x80, 80.0, 4.0, 1)),
    ];
    for (group, name, place, p) in list.iter() {
        let mut b = Batch::new();
        if let Some(bed) = town::sample(&mut b, pal, p) {
            grown(&mut b, pal, &bed);
        }
        // (what has another name now keeps the one it was judged under)
        let two = name.split('>').collect::<Vec<&str>>();
        book.add(group, two[0], two[two.len() - 1], place, &b);
    }
    // a piece of each field: five rows with their earth
    for (tint, name) in ["wheat field", "potato field", "maize field"].iter().enumerate() {
        let mut tris = Vec::new();
        for row in 0..5 {
            for kind in [town::PROP_FURROW, town::PROP_CROP] {
                let mut b = Batch::new();
                if let Some(bed) = town::sample(&mut b, pal, &prop(kind, tint as u8, 200.0, if kind == town::PROP_CROP { 14.0 } else { 30.0 }, 40 + row)) {
                    grown(&mut b, pal, &bed);
                }
                let by = pt(0.0, 0.0, (row as f64 - 2.0) * 56.0);
                for t in 0..b.colors.len() {
                    let p = |c: usize| b.positions[b.indices[t * 3 + c] as usize] + by;
                    tris.push(([p(0), p(1), p(2)], b.colors[t], b.mats[t]));
                }
            }
        }
        book.put("Fields", name, name, farm, tris);
    }
}

// The small things that stand with the props of the towns (yardlife.rs), each by itself.
fn small(book: &mut Book, pal: &Pal) {
    let h = Here::new(0.0, 0.0, 0.0, 1.0, 0.0);
    let place = [("scarecrow", "Fields and vegetable patches"), ("bean poles", "Vegetable patches"), ("watering can", "By beds of vegetables and flowers"), ("bricks round a flower bed", "Flower beds before houses"), ("tools against a shed", "Garden sheds"), ("washing basket", "Under washing lines"),
        ("unfinished chess", "Garden tables"), ("tea things", "Garden tables"), ("newspaper", "Benches"), ("pail", "Water pumps"), ("loudspeakers", "Power poles"), ("high voltage plate", "Power poles")];
    for (n, (name, place)) in place.iter().enumerate() {
        let mut b = Batch::new();
        match n {
            0 => yardlife::scarecrow(&mut b, pal, &h, 3),
            1 => yardlife::bean_poles(&mut b, pal, &h, 34.0, 1),
            2 => yardlife::watering_can(&mut b, pal, &h),
            3 => yardlife::edging(&mut b, pal, &h, 55.0, 0.0, 2, &|_: f64, _: f64| 0.0),
            4 => yardlife::tools(&mut b, pal, &h),
            5 => yardlife::basket(&mut b, pal, &h, 1),
            6 => yardlife::chess(&mut b, pal, &h, 4),
            7 => yardlife::tea(&mut b, pal, &h),
            8 => yardlife::paper(&mut b, pal, &h, true),
            9 => yardlife::pail(&mut b, pal, &h, pal.hex(0x5b6a76)),
            10 => yardlife::horns(&mut b, pal, &h, 0.0),
            _ => yardlife::warning(&mut b, pal, &h, 0.0, 0.0),
        }
        book.add("Small things of the towns", name, name, place, &b);
    }
}

// The plants of a bed, which the game draws instanced, as triangles in `b`.
fn grown(b: &mut Batch, pal: &Pal, bed: &beds::Bed) {
    let mut list = Vec::new();
    beds::grow(pal, &[0.0; 121], bed, &mut list);
    b.finish();
    for p in list.iter() {
        let t = groundcover::template(p.kind as usize);
        let a = p.turn as f32 * (6.2831853 / 256.0);
        let (c, s, k) = (a.cos(), a.sin(), p.size as f32 * 0.01);
        let foot = pt(p.x, p.h, p.y);
        for n in 0..t.colors.len() {
            let at = |c3: usize| t.indices[n * 3 + c3] as usize;
            let v = |c3: usize| {
                let q = t.positions[at(c3)];
                foot + Vec3::new((q.x * c + q.z * s) * k, q.y * k, (q.z * c - q.x * s) * k)
            };
            let own = t.smooth_colors[at(2)];
            let by = |x: u8, y: u8| ((x as u32 * y as u32) / 200).min(255) as u8;
            let col = if t.mats[n] == MAT_PLAIN { own } else { Color::rgb(by(own.r, p.col.r), by(own.g, p.col.g), by(own.b, p.col.b)) };
            let i = b.add_vertex(v(0));
            b.add_vertex(v(1));
            b.add_vertex(v(2));
            // (from both sides, as the game shows them)
            b.mat = t.mats[n];
            b.add_tri(i, i + 1, i + 2, col);
            b.add_tri(i, i + 2, i + 1, col);
        }
    }
    b.mat = MAT_PLAIN;
}

fn plants(book: &mut Book, pal: &Pal) {
    let list = [(groundcover::FLOWER_WHITE, "white wild flower", 0x5a7a3a), (groundcover::FLOWER_YELLOW, "yellow wild flower", 0x5a7a3a), (groundcover::FLOWER_VIOLET, "violet wild flower", 0x5a7a3a), (groundcover::FERN, "fern", 0x4d6e34), (groundcover::REED, "reed", 0x7f8650), (groundcover::SHRUB, "undergrowth bush", 0x4d6b38)];
    for (kind, name, hex) in list {
        let mut b = groundcover::template(kind);
        let own = pal.hex(hex);
        for t in 0..b.colors.len() {
            if b.mats[t] != MAT_PLAIN {
                let q = b.colors[t];
                let by = |x: u8, y: u8| ((x as u32 * y as u32) / 200).min(255) as u8;
                b.colors[t] = Color::rgb(by(q.r, own.r), by(q.g, own.g), by(q.b, own.b));
            }
        }
        // (a shape is in units of its plant's size)
        let size = if kind == groundcover::SHRUB { 0.42 } else { 0.2 };
        for p in b.positions.iter_mut() {
            *p = *p * size;
        }
        book.add("Wild plants", name, name, "Meadows, woods and shores", &b);
    }
}

fn litter(book: &mut Book, pal: &Pal) {
    let seed = Seed::new("dda");
    let mut best: Vec<Vec<clutter::Item>> = Vec::new();
    for _ in 0..clutter::NAMES.len() {
        best.push(Vec::new());
    }
    for s in samples(6).iter() {
        let s = &s.spec;
        if !clutter::wanted(s) {
            continue;
        }
        let mut slot = PlanSlot::new(&seed, s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&seed, s);
        }
        let mut cache = worldgen::terrain::Cache::new();
        let ctx = Ctx::new(&seed, &mut cache, 0, 0);
        let h = HouseWalk::new(&ctx, s, &slot.plan, s.base, true, &Doors::none());
        for it in clutter::place(pal, &h, &slot.plan, &slot.pieces) {
            let k = it.kind as usize;
            if best[k].len() < 40 {
                best[k].push(it);
            }
        }
    }
    for k in 0..best.len() {
        let mut had: Vec<usize> = Vec::new();
        for it in best[k].iter() {
            // two that differ in how they are made
            if had.len() == 2 || had.contains(&it.faces.len()) {
                continue;
            }
            had.push(it.faces.len());
            let mut b = Batch::new();
            let at = |p: [f64; 3]| pt(p[0], p[2], p[1]);
            for q in it.faces.iter() {
                b.mat = q.mat;
                if q.corners == 4 {
                    worldlib::shapes::quad_pts(&mut b, at(q.p[0]), at(q.p[1]), at(q.p[2]), at(q.p[3]), at(q.inside), q.col);
                } else {
                    worldlib::shapes::tri_pts(&mut b, at(q.p[0]), at(q.p[1]), at(q.p[2]), at(q.inside), q.col);
                }
            }
            let name = format!("{}{}", clutter::NAMES[k], if had.len() > 1 { " 2" } else { "" });
            book.add("Left in the rooms", &format!("clutter {}", name), &name, "Homes, barracks, police station, school", &b);
        }
    }
}

fn things(book: &mut Book) {
    let (meshes, _) = item_meshes();
    for id in 0..item::COUNT {
        let name = item::def(id as u8).name;
        book.add("Things to pick up", &format!("item {} {}", id, name), name, "Loot: indoors, crates, the dead", &meshes[id]);
    }
    for (kind, name) in [(PROP_CRATE, "crafted crate"), (PROP_BARREL, "crafted barrel")] {
        let mut b = Batch::new();
        survive_camp::draw_prop(&mut b, kind, 0.0, 0.0, 0.0, 0.0);
        book.add("Built by the player", name, name, "Survival: crafted and put down", &b);
    }
}

// What stands in a box of the world (its frame `at`, half sizes, heights over `at.z`), out of the chunks that are there: every triangle that
// lies in it whole, but for ground, water and roads.
fn scoop(g: &Game, at: &Spot, ha: f64, ho: f64, low: f64, high: f64) -> Vec<([Vec3; 3], Color, u8)> {
    let mut out = Vec::new();
    for s in g.world.slots.iter().filter(|s| s.live) {
        let b = &s.land;
        let (ox, oy) = (s.cx as f64 * 1000.0, s.cy as f64 * 1000.0);
        for t in 0..b.colors.len() {
            let m = b.mats[t];
            if [MAT_GROUND, MAT_WATER, MAT_STREET, MAT_KERB, MAT_VERGE, MAT_ASPHALT, MAT_GRASS].contains(&m) || (b.indices[t * 3] as usize) < b.smooth_colors.len() {
                continue;
            }
            let mut q = [Vec3::ZERO; 3];
            let mut whole = true;
            for c in 0..3 {
                let p = b.positions[b.indices[t * 3 + c] as usize];
                let (a, o) = at.of(p.x as f64 * 100.0 + ox, p.z as f64 * 100.0 + oy);
                let h = p.y as f64 * 100.0 - at.z;
                whole = whole && a.abs() <= ha && o.abs() <= ho && h >= low && h <= high;
                q[c] = Vec3::new((a * 0.01) as f32, (h * 0.01) as f32, (o * 0.01) as f32);
            }
            if whole {
                out.push((q, b.colors[t], m));
            }
        }
    }
    out
}

fn pieces(book: &mut Book) {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.world.set_rich(true);
    let net = match g.world.cache.laid(&g.world.seed) {
        Some(n) => (n.places.clone(), n.fields.clone()),
        None => return,
    };
    // quay, name, where along it (a, o), half sizes, how low and high, and whether it stands on the deck and not on the yard's ground
    let list: [(u8, &str, f64, f64, f64, f64, f64, f64, bool); 23] = [
        (PORT, "container", -240.0, -1250.0, 44.0, 124.0, -2.0, 100.0, false),
        (PORT, "open container", -350.0, -1560.0, 124.0, 48.0, -2.0, 100.0, false),
        (PORT, "heap of crates", -180.0, 440.0, 60.0, 60.0, -2.0, 90.0, false),
        (PORT, "coil of rope", 780.0, -1100.0, 24.0, 24.0, -0.5, 20.0, false),
        (PORT, "oil barrels", -640.0, -502.0, 40.0, 42.0, -0.5, 50.0, false),
        (PORT, "fish boxes", -680.0, 1235.0, 60.0, 70.0, -2.0, 60.0, true),
        (PORT, "fork lift", 430.0, 760.0, 100.0, 36.0, -2.0, 130.0, false),
        (PORT, "boat on trestles", -170.0, -1700.0, 110.0, 46.0, -2.0, 70.0, false),
        (PORT, "harbour lamp", 700.0, 483.0, 16.0, 52.0, -2.0, 190.0, false),
        (PORT, "suitcases on the quay", 780.0, 1265.0, 60.0, 115.0, 0.4, 40.0, false),
        (PORT, "hand cart", -275.0, 300.0, 65.0, 150.0, -1.0, 40.0, false),
        (FISHERS, "fishing nets on poles", -1390.0, 345.0, 12.0, 105.0, -8.0, 110.0, false),
        (FISHERS, "rack of split fish", -950.0, -760.0, 125.0, 45.0, -8.0, 110.0, false),
        (FISHERS, "lobster pots", -770.0, 180.0, 26.0, 18.0, -3.0, 70.0, false),
        (FISHERS, "wooden barrels", -1110.0, -738.0, 40.0, 40.0, -3.0, 50.0, false),
        (FISHERS, "camp fire with benches", -930.0, -290.0, 95.0, 95.0, -12.0, 60.0, false),
        (FISHERS, "stacked firewood", -1510.0, -850.0, 26.0, 78.0, -12.0, 60.0, false),
        (FISHERS, "jetty lamp", 1806.0, 0.0, 30.0, 14.0, -0.5, 180.0, true),
        (FERRY, "ferry sign", -780.0, 0.0, 20.0, 310.0, -8.0, 240.0, false),
        (FERRY, "ferry timetable", -880.0, -360.0, 80.0, 8.0, -8.0, 140.0, false),
        (FERRY, "landing lamp", -690.0, 293.0, 12.0, 34.0, -8.0, 180.0, false),
        (FERRY, "landing bench", 640.0, 545.0, 36.0, 11.0, -0.5, 40.0, true),
        (FERRY, "landing bollard", 780.0, 253.0, 8.0, 8.0, -0.5, 20.0, true),
    ];
    for (kind, name, a, o, ha, ho, low, high, deck) in list {
        if let Some(q) = net.0.quay(kind) {
            let (x, y) = q.at.at(a, o);
            let ground = land(&mut g, x, y);
            let z = if deck || kind == PORT { q.at.z + if kind == PORT && a > -700.0 || deck && kind != PORT { worldlib::deck::LIFT } else { 0.0 } } else { ground };
            let at = Spot { x: x, y: y, z: z, ux: q.at.ux, uy: q.at.uy };
            let (group, place) = if kind == PORT { ("Port", "The port") } else if kind == FISHERS { ("Fishermen's place", "The fishermen's place") } else { ("Ferry landing", "The ferry's landings") };
            book.put(group, name, name, place, scoop(&g, &at, ha, ho, low, high));
        }
    }
    airfields(book, &mut g, &net.1);
}

// The chunks about a place are built; the height of the ground there.
fn land(g: &mut Game, x: f64, y: f64) -> f64 {
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    g.world.stream(cx, cy, 1, 0);
    match g.world.get(cx, cy) {
        Some(i) => surf(&g.world.slots[i].hn, x - cx as f64 * 1000.0, y - cy as f64 * 1000.0),
        None => 0.0,
    }
}

// One of each solid of an airfield's compound.
fn airfields(book: &mut Book, g: &mut Game, fields: &Vec<Airfield>) {
    let names: [(u8, &str, f64); 12] = [
        (airbase::GATE_POST, "gate post", 2.0), (airbase::GATE_LEAF, "gate leaf", 2.0), (airbase::BARRIER, "barrier", 330.0), (airbase::STOP_SIGN, "airfield stop sign", 45.0), (airbase::WARN_SIGN, "warning board", 3.0),
        (airbase::BLOCK, "concrete block", 2.0), (airbase::BUND, "fuel bund", 2.0), (airbase::TANK, "fuel tank", 8.0), (airbase::PUMP, "fuel pump", 22.0), (airbase::MAST, "light mast", 45.0), (airbase::CRATE, "airfield crate", 4.0),
        (airbase::BAGS, "sandbags", 4.0),
    ];
    let f = match fields.iter().find(|f| f.fenced) {
        Some(f) => *f,
        None => return,
    };
    let mut all: Vec<Solid> = Vec::new();
    airbase::solids(&f, &mut all);
    for (kind, name, more) in names {
        if let Some(s) = all.iter().find(|s| s.kind == kind) {
            let z = land(g, s.x, s.y);
            let at = Spot { x: s.x, y: s.y, z: z, ux: s.ux, uy: s.uy };
            book.put("Airfield", name, name, "The airfields' compounds", scoop(g, &at, s.hu + more, s.hv + more, -14.0, s.h + if kind == airbase::BARRIER { 330.0 } else { 62.0 }));
        }
    }
}

// Views of the towns' and farms' props where the default island has them, two of each kind: the lines room-sheet.sh takes (VIEWS=FILE).
fn places() {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.world.set_rich(true);
    let seed = g.world.seed.clone();
    // kind, its name, how far off and how high the eye is, and how many are passed over between the two
    let wanted: [(u8, &str, f64, f64, i32); 19] = [
        (town::PROP_BENCH, "bench", 110.0, 50.0, 9), (town::PROP_LAMP, "lamp", 230.0, 55.0, 60), (town::PROP_POLE, "pole", 260.0, 55.0, 40), (town::PROP_HYDRANT, "hydrant", 80.0, 45.0, 9),
        (town::PROP_MAILBOX, "mailbox", 90.0, 50.0, 30), (town::PROP_BIN, "bin", 90.0, 50.0, 30), (town::PROP_TABLE, "table", 120.0, 55.0, 9), (town::PROP_WASHING, "washing", 200.0, 55.0, 9),
        (town::PROP_VEG, "veg", 150.0, 60.0, 9), (town::PROP_FLOWERS, "flowers", 120.0, 50.0, 30), (town::PROP_SHRUB, "shrub", 120.0, 50.0, 30), (town::PROP_PICKET, "picket", 130.0, 55.0, 90),
        (town::PROP_RAIL, "rail", 130.0, 55.0, 60), (town::PROP_BOARD, "board", 130.0, 55.0, 60), (town::PROP_CROP, "wheat", 170.0, 60.0, 0), (town::PROP_CROP, "potato", 170.0, 60.0, 0), (town::PROP_CROP, "maize", 170.0, 60.0, 0),
        (town::PROP_WELL, "well", 170.0, 60.0, 3), (town::PROP_SHED, "shed", 190.0, 58.0, 4),
    ];
    // the port and the ferry's landing: the eye and what it looks at, both (along the quay, across, over its deck)
    if let Some(n) = g.world.cache.laid(&seed) {
        let views: [(u8, &str, [f64; 3], [f64; 3]); 8] = [
            (PORT, "lift", [560.0, 620.0, 62.0], [440.0, 760.0, 44.0]), (PORT, "lift-far", [150.0, 500.0, 62.0], [430.0, 760.0, 40.0]), (PORT, "crates", [-60.0, 300.0, 60.0], [-190.0, 440.0, 30.0]), (PORT, "drums", [-560.0, -420.0, 58.0], [-640.0, -502.0, 20.0]),
            (PORT, "coil", [700.0, 260.0, 52.0], [770.0, 320.0, 4.0]), (PORT, "cart", [-200.0, 180.0, 58.0], [-300.0, 270.0, 16.0]), (PORT, "cases", [690.0, 1200.0, 55.0], [780.0, 1290.0, 8.0]), (FERRY, "landing", [560.0, 420.0, 55.0], [640.0, 545.0, 18.0]),
        ];
        for (kind, name, eye, to) in views {
            if let Some(q) = n.places.quay(kind) {
                let (e, t) = (q.at.at(eye[0], eye[1]), q.at.at(to[0], to[1]));
                let (dx, dy) = (t.0 - e.0, t.1 - e.1);
                println!("port-{} {:.0} {:.0} {:.0} {:.0} {:.0}", name, e.0, e.1, q.at.z + worldlib::deck::LIFT + eye[2], dx.atan2(-dy).to_degrees().rem_euclid(360.0), (to[2] - eye[2]).atan2((dx * dx + dy * dy).sqrt()).to_degrees());
            }
        }
    }
    // and the fishermen's racks
    let quay = g.world.cache.laid(&seed).and_then(|n| n.places.quay(FISHERS).map(|q| (q.at.at(-880.0, -640.0), q.at.at(-950.0, -760.0))));
    if let Some((e, t)) = quay {
        let (dx, dy) = (t.0 - e.0, t.1 - e.1);
        let z = land(&mut g, e.0, e.1);
        println!("fish {:.0} {:.0} {:.0} {:.0} 3", e.0, e.1, z + 58.0, dx.atan2(-dy).to_degrees().rem_euclid(360.0));
    }
    let mut found = [0; 19];
    let mut parks_seen = 0;
    let mut few = [0; 9];
    let r = 45; // (chunks: the towns and farms round the middle)
    for n in 0..(2 * r) * (2 * r) {
        let (cx, cy) = (n % (2 * r) - r, n / (2 * r) - r);
        let mut list = Vec::new();
        let ctx = Ctx::new(&seed, &mut g.world.cache, cx, cy);
        town::list_props(&ctx, cx, cy, &mut list);
        // the first few town squares and playgrounds: the planter with a bench behind it, and the whole
        let mut lots = Vec::new();
        parks::lots(&ctx, &mut lots);
        for s in lots.iter().filter(|s| s.lcx >= cx as f64 * 1000.0 && s.lcx < cx as f64 * 1000.0 + 1000.0 && s.lcy >= cy as f64 * 1000.0 && s.lcy < cy as f64 * 1000.0 + 1000.0) {
            let square = s.civic == worldgen::civic::SQUARE;
            let (x, y) = worldlib::town::house_centre(s);
            let at = |u: f64, v: f64| (x - s.fy * u + s.fx * v, y + s.fx * u + s.fy * v);
            if parks_seen >= 3 {
                continue;
            }
            parks_seen += 1;
            let (hw, hd) = (s.w * 0.5, s.d * 0.5);
            for (name, eye, to, up) in [("whole", (0.0, hd + 220.0), (0.0, 0.0), 150.0), ("near", (-hw + 150.0, hd + 40.0), (-hw + 56.0, hd - 60.0), 60.0), ("bench", (60.0, -hd + 130.0), (108.0, -hd + 20.0), 50.0)] {
                let (e, t) = (at(eye.0, eye.1), at(to.0, to.1));
                let (dx, dy) = (t.0 - e.0, t.1 - e.1);
                println!("{}{}-{} {:.0} {:.0} {:.0} {:.0} {:.0}", if square { "square" } else { "play" }, parks_seen, name, e.0, e.1, s.base + up, dx.atan2(-dy).to_degrees().rem_euclid(360.0), (30.0 - up).atan2((dx * dx + dy * dy).sqrt()).to_degrees());
            }
        }
        for p in list.iter() {
            // the small things by the props, by the same numbers as yardlife::beside: where one is, how high, and from which side and how far one looks
            let sd = town::own_seed(p);
            let (d, hu, hv) = (yardlife::roll(sd, 0), p.len * 0.5, p.wid * 0.5);
            let small: [(u8, bool, &str, [f64; 3], [f64; 2]); 9] = [
                (town::PROP_VEG, d >= 0.5 && d < 0.68, "scarecrow", [0.0, 0.0, 34.0], [60.0, 120.0]), (town::PROP_VEG, d < 0.5 && yardlife::roll(sd, 4) < 0.5, "beans", [0.0, 0.0, 14.0], [-40.0, 120.0]),
                (town::PROP_SHED, d < 0.7, "tools", [hu, 0.0, 24.0], [46.0, -14.0]), (town::PROP_LAMP, d < 0.08, "horns", [0.0, 0.0, 100.0], [70.0, 60.0]), (town::PROP_POLE, d > 0.6, "plate", [0.0, 0.0, 66.0], [10.0, -60.0]),
                (town::PROP_TABLE, d < 0.3, "chess", [0.0, -4.0, 24.0], [24.0, 44.0]), (town::PROP_BENCH, d < 0.3, "paper", [0.0, 0.0, 17.0], [16.0, 60.0]), (town::PROP_FLOWERS, d < 0.65 && yardlife::roll(sd, 4) < 0.2, "edging", [0.0, -hv, 6.0], [20.0, -70.0]),
                (town::PROP_PUMP, d < 0.6, "pail", [0.0, -12.0, 12.0], [30.0, -70.0]),
            ];
            for (k, q) in small.iter().enumerate() {
                if p.kind != q.0 || !q.1 || few[k] >= 2 {
                    continue;
                }
                few[k] += 1;
                let at = |u: f64, v: f64| (p.x + p.ux * u - p.uy * v, p.y + p.uy * u + p.ux * v);
                let (t, e) = (at(q.3[0], q.3[1]), at(q.3[0] + q.4[0], q.3[1] + q.4[1]));
                let foot = land(&mut g, t.0, t.1);
                let eye = land(&mut g, e.0, e.1).max(foot) + 52.0;
                let (dx, dy) = (t.0 - e.0, t.1 - e.1);
                println!("{}-{} {:.0} {:.0} {:.0} {:.0} {:.0}", q.2, few[k], e.0, e.1, eye, dx.atan2(-dy).to_degrees().rem_euclid(360.0), (foot + q.3[2] - eye).atan2((dx * dx + dy * dy).sqrt()).to_degrees());
            }
            for (k, q) in wanted.iter().enumerate() {
                let crop = if q.1 == "wheat" { 0 } else if q.1 == "potato" { 1 } else if q.1 == "maize" { 2 } else { p.tint % 3 };
                if p.kind != q.0 || crop != p.tint % 3 || (q.0 == town::PROP_CROP && p.len < 60.0) {
                    continue;
                }
                found[k] += 1;
                if found[k] != 1 && found[k] != 2 + q.4 {
                    continue;
                }
                // (from its front, a little to one side)
                // (what stands against the front of a house has its face the other way)
                let turn = if q.0 == town::PROP_FLOWERS || q.0 == town::PROP_BIN || q.0 == town::PROP_PICKET || q.0 == town::PROP_SHED { -0.86 } else { 0.86 };
                let (vx, vy) = (-p.uy * turn + p.ux * 0.5, p.ux * turn + p.uy * 0.5);
                let (x, y) = (p.x + vx * q.2, p.y + vy * q.2);
                let foot = land(&mut g, p.x, p.y);
                let eye = land(&mut g, x, y).max(foot) + q.3;
                let heading = (-vx).atan2(vy).to_degrees().rem_euclid(360.0);
                let aim = foot + if q.1 == "lamp" || q.1 == "pole" { 90.0 } else if q.1 == "shed" { 48.0 } else { 20.0 };
                println!("{}{} {:.0} {:.0} {:.0} {:.0} {:.0}", q.1, if found[k] == 1 { "-a" } else { "-b" }, x, y, eye, heading, (aim - eye).atan2(q.2).to_degrees());
            }
        }
    }
}

// The towns' props round a place.
fn near(x: f64, y: f64) {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.world.set_rich(true);
    let seed = g.world.seed.clone();
    let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
    for n in 0..9 {
        let mut list = Vec::new();
        let ctx = Ctx::new(&seed, &mut g.world.cache, cx + n % 3 - 1, cy + n / 3 - 1);
        town::list_props(&ctx, cx + n % 3 - 1, cy + n / 3 - 1, &mut list);
        for p in list.iter() {
            let (dx, dy) = (x - p.x, y - p.y);
            let (u, v) = (dx * p.ux + dy * p.uy, dy * p.ux - dx * p.uy);
            if u.abs() < p.len * 0.5 + 160.0 && v.abs() < p.wid * 0.5 + 160.0 {
                println!("kind {} tint {} at {:.2} {:.2} along {:.4} {:.4}, {:.2} by {:.2}; the place lies {:.2} along and {:.2} across", p.kind, p.tint, p.x, p.y, p.ux, p.uy, p.len, p.wid, u, v);
            }
        }
    }
}

// What stops people and cars at the port, the ferry's landings, the fishermen's place, and in towns and farms about the middle, a line each.
fn solids() {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true);
    g.world.set_rich(!std::env::args().any(|a| a == "plain"));
    let mut spots: Vec<(i32, i32)> = vec![(0, -37), (1, -34), (43, -37), (-1, -34), (5, -36)];
    if let Some(n) = g.world.cache.laid(&g.world.seed) {
        for kind in [PORT, FERRY, worldgen::places::FERRY_ISLE, FISHERS] {
            if let Some(q) = n.places.quay(kind) {
                for (a, o) in [(0.0, 0.0), (0.0, -1500.0), (0.0, 1500.0), (1500.0, 0.0), (1500.0, 1500.0)] {
                    let (x, y) = q.at.at(a, o);
                    spots.push(((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32));
                }
            }
        }
    }
    let mut list: Vec<String> = Vec::new();
    let (mut tris, mut chunks) = (0, 0);
    let most: usize = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(spots.len());
    for (cx, cy) in spots.into_iter().take(most) {
        g.world.stream(cx, cy, 1, 0);
        for k in 0..9 {
            if let Some(i) = g.world.get(cx + k % 3 - 1, cy + k / 3 - 1) {
                tris += g.world.slots[i].tris as usize;
                chunks += 1;
                for o in g.world.slots[i].obs.iter() {
                    list.push(format!("kind {} at {:.3} {:.3} along {:.4} {:.4} half {:.3} {:.3} from {:.3} to {:.3} over {} prop {}", o.kind, o.x, o.y, o.ux, o.uy, o.hu, o.hv, o.z0, o.top, o.rooftop, o.prop));
                }
            }
        }
    }
    list.sort();
    list.dedup();
    eprintln!("{} triangles in {} chunks", tris, chunks);
    for q in list.iter() {
        println!("{}", q);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 3 && args[1] == "near" {
        near(args[2].parse().unwrap_or(0.0), args[3].parse().unwrap_or(0.0));
        return;
    }
    if args.len() > 1 && args[1] == "solids" {
        solids();
        return;
    }
    if args.len() > 1 && args[1] == "where" {
        places();
        return;
    }
    let mut pal = Pal::new();
    pal.dress(true);
    let mut book = Book { all: Vec::new() };
    furniture(&mut book, &pal);
    litter(&mut book, &pal);
    towns(&mut book, &pal);
    small(&mut book, &pal);
    for (n, name) in parks::SAMPLES.iter().enumerate() {
        let mut b = Batch::new();
        if let Some(bed) = parks::sample(&mut b, &pal, n) {
            grown(&mut b, &pal, &bed);
        }
        book.add("Squares and playgrounds", &format!("park {}", name), name, "Town squares and playgrounds", &b);
    }
    plants(&mut book, &pal);
    pieces(&mut book);
    things(&mut book);
    if args.len() < 3 || args[1] != "export" {
        for s in book.all.iter() {
            println!("{:5} {:24} {}", s.tris.len(), s.group, s.id);
        }
        println!("{} props", book.all.len());
        return;
    }
    let mut bin: Vec<u8> = Vec::new();
    let mut text = String::from("[\n");
    for (n, s) in book.all.iter().enumerate() {
        let (mut lo, mut hi) = ([1.0e9f32; 3], [-1.0e9f32; 3]);
        for t in s.tris.iter() {
            for v in t.0.iter() {
                for (k, x) in [v.x, v.y, v.z].iter().enumerate() {
                    lo[k] = lo[k].min(*x);
                    hi[k] = hi[k].max(*x);
                }
            }
        }
        // about the middle of its foot
        let mid = [(lo[0] + hi[0]) * 0.5, lo[1], (lo[2] + hi[2]) * 0.5];
        let far = (0..3).map(|k| (hi[k] - mid[k]).max(mid[k] - lo[k])).fold(0.01f32, f32::max);
        let unit = far / 32000.0;
        let from = bin.len();
        for t in s.tris.iter() {
            for v in t.0.iter() {
                for (k, x) in [v.x, v.y, v.z].iter().enumerate() {
                    bin.extend_from_slice(&(((x - mid[k]) / unit).round() as i16).to_le_bytes());
                }
            }
            bin.extend_from_slice(&[t.1.r, t.1.g, t.1.b, t.2]);
        }
        // (3 cm a game unit, a hundred of them in one of the renderer's)
        let cm = |k: usize| ((hi[k] - lo[k]) * 300.0).round();
        text.push_str(&format!(
            "{{\"id\":\"{}\",\"group\":\"{}\",\"name\":\"{}\",\"place\":\"{}\",\"tris\":{},\"cm\":[{},{},{}],\"scale\":{},\"from\":{}}}{}\n",
            s.id, s.group, s.name, s.place, s.tris.len(), cm(0), cm(2), cm(1), unit * 100.0, from, if n + 1 < book.all.len() { "," } else { "" }
        ));
    }
    text.push_str("]\n");
    std::fs::write(format!("{}.json", args[2]), text).expect("the list");
    std::fs::write(format!("{}.bin", args[2]), &bin).expect("the triangles");
    println!("{} props, {} triangles", book.all.len(), bin.len() / 22);
}
