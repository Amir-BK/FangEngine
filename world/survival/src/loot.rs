// loot - what is found where: the containers of a house by room and kind, and what a dead zombie carries. Ported from ZombieGame's
// public/loot-table.js (the residential zone, its room rows and the zombie rows), loot-rules.js rollZone, sim/bodies.js
// rollBodyContents, the loot lists of furniture-types.js and the numbers of sim/search.js; where the things of a room end up is
// written fresh. The same seed gives the same content. tools/golden/survival-loot.mjs compares the tables and rolls with the
// JavaScript. Owner: the loot slice.
//
// The tables keep the original's names, also of things that have no item here (pots, seeds, bags, clothing, the AK): a roll that
// lands on one gives nothing, so that every other chance stays the original's.

use fang::rng::Rng;

use crate::bag::Stack;
use crate::foe;
use crate::item;
use crate::weapon;

pub const SEARCH_SECONDS: f64 = 2.5;
pub const BODY_SECONDS: f64 = 1.5;
pub const REACH: f64 = 50.0; // to a cupboard or a thing on the ground
pub const BODY_REACH: f64 = 70.0;
pub const GROUND_REACH: f64 = 72.0; // ours: a thing lying about need not be stood upon
pub const CRATE_REACH: f64 = 75.0;
pub const CRATE_SECONDS: f64 = 2.5;
pub const NOISE_RADIUS: f64 = 220.0; // of rummaging, once a second of a search
pub const SNEAK_TIME: f64 = 2.0; // a search while sneaking takes this much longer
pub const SNEAK_NOISE: f64 = 0.5; // and is heard this much less far
pub const MOVE_TOLERANCE: f64 = 3.0; // further than this from where it began ends a search

// Ours, not the original's: of the things rolled for a room with containers, one in six lies on the floor (the original puts them
// all into containers), and a bedroom may hold a pistol (in the original the player always has one, so its tables have none).
pub const FLOOR_SHARE: f64 = 1.0 / 6.0;
pub const PISTOL_PERCENT: f64 = 8.0;
pub const NOWHERE: usize = usize::MAX; // Rolled::at of a thing that lies on the floor

// The pieces of furniture that hold things, by worldgen::furnish's numbering of kinds.
pub const NIGHTSTAND: u8 = 1;
pub const WARDROBE: u8 = 3;
pub const DRESSER: u8 = 4;
pub const DESK: u8 = 5;
pub const BOOKSHELF: u8 = 7;
pub const TV: u8 = 11; // the original's TV stand
pub const TABLE: u8 = 13;
pub const COUNTER: u8 = 14;
pub const FRIDGE: u8 = 16;
pub const SINK: u8 = 17; // the original's sink unit, as is the basin
pub const BATH: u8 = 18;
pub const TOILET: u8 = 19;
pub const BASIN: u8 = 20;
pub const SHOE_CABINET: u8 = 25; // no loot list in the original: it gets what nothing else in the room lists

// The rooms, by worldgen::houseplan's numbering.
const HALL: u8 = 0;
const LIVING: u8 = 1;
const KITCHEN: u8 = 2;
const BEDROOM: u8 = 3;
const BATHROOM: u8 = 4;

// The indoors.residential zone: one roll per room.
pub const ZONE_MIN: i32 = 0;
pub const ZONE_MAX: i32 = 1;
pub const ZONE_DISTRIBUTION: [(&str, f64); 6] = [("food", 35.0), ("water", 35.0), ("ammo9", 20.0), ("shells", 10.0), ("ammo308", 3.0), ("bandage", 8.0)];
pub const ZONE_COLLECTION: [(&str, f64); 6] = [("shotgun", 3.0), ("medkit", 2.0), ("bat", 9.0), ("ammo9", 14.0), ("shells", 4.0), ("rifle", 1.5)];

// What a room's row adds to the zone's count.
pub fn room_count(room: u8) -> i32 {
    if room == HALL {
        -1
    } else if room == KITCHEN {
        2
    } else {
        0
    }
}

// What it multiplies the zone's weights by (a thing the zone lacks starts at 1).
pub fn room_weights(room: u8, out: &mut Vec<(&'static str, f64)>) {
    out.clear();
    if room == KITCHEN {
        out.push(("food", 7.0));
        out.push(("water", 4.0));
        out.push(("knife", 3.0));
        out.push(("pot", 1.0));
        out.push(("potatoSeed", 0.5));
        out.push(("carrotSeed", 0.5));
        out.push(("tomatoSeed", 0.5));
    } else if room == BATHROOM {
        out.push(("water", 2.0));
        out.push(("bandage", 4.0));
    } else if room == BEDROOM {
        out.push(("ammo9", 2.0));
        out.push(("shells", 2.0));
        out.push(("ammo308", 2.0));
        out.push(("ammo762", 1.0));
        out.push(("cloth", 2.0));
    }
}

// Its own chances in percent, after the zone's.
pub fn room_collection(room: u8, out: &mut Vec<(&'static str, f64)>) {
    out.clear();
    if room == BEDROOM {
        out.push(("ak", 0.3));
        out.push(("schoolBag", 6.0));
        out.push(("cap", 4.0));
        out.push(("beanie", 4.0));
        out.push(("jacket", 3.0));
        out.push(("workGloves", 1.0));
        out.push(("workTrousers", 2.0));
        out.push(("workBoots", 2.0));
    } else if room == LIVING {
        out.push(("schoolBag", 2.0));
    }
}

// What a piece lists as its own in the original ("" fills the rest): a thing rolled for the room goes into a piece that lists
// it, if there is one.
pub fn loot_list(piece: u8) -> [&'static str; 3] {
    match piece {
        NIGHTSTAND => ["bandage", "ammo9", ""],
        WARDROBE => ["ammo9", "shells", "cloth"],
        DRESSER => ["cloth", "bandage", ""],
        DESK => ["ammo9", "", ""],
        BOOKSHELF => ["cloth", "", ""],
        TV => ["scrapMetal", "nails", ""],
        TABLE | COUNTER | FRIDGE => ["food", "water", ""],
        SINK | BASIN => ["bandage", "water", ""],
        BATH | TOILET => ["bandage", "medkit", ""],
        _ => ["", "", ""],
    }
}

pub fn searchable(piece: u8) -> bool {
    piece == SHOE_CABINET || !loot_list(piece)[0].is_empty()
}

pub fn container_name(piece: u8) -> &'static str {
    match piece {
        NIGHTSTAND => "nightstand",
        WARDROBE => "wardrobe",
        DRESSER => "dresser",
        DESK => "desk",
        BOOKSHELF => "bookshelf",
        TV => "TV stand",
        TABLE => "table",
        COUNTER => "cupboard",
        FRIDGE => "fridge",
        SINK => "sink",
        BASIN => "cabinet",
        BATH => "bathtub",
        TOILET => "toilet",
        SHOE_CABINET => "shoe cabinet",
        _ => "cupboard",
    }
}

// ---- clothes and packs (ours; docs/design/inventory.md, "As built: loot")
// Everybody starts with no room but the jeans', so what gives room has to be found: on top of the original's rows, a room has at
// most one garment more, by its own draw, which moves nothing else. An entry is (item, chance in a thousand rooms of the kind).

pub type Chances = &'static [(item::ItemId, u32)];

// What a room of a home may hold: wardrobes and drawers in the bedroom, the coats and packs by the front door, the washing.
pub fn home_clothes(room: u8) -> Chances {
    match room {
        BEDROOM => &[(item::TEE, 22), (item::JEANS, 14), (item::CARGO_PANTS, 40), (item::HOODIE, 30), (item::JACKET, 20), (item::VEST, 8), (item::DAYPACK, 40), (item::HIKING_PACK, 16)],
        HALL => &[(item::JACKET, 32), (item::HOODIE, 18), (item::VEST, 22), (item::CAP, 8), (item::BEANIE, 8), (item::DAYPACK, 70), (item::HIKING_PACK, 16)],
        BATHROOM => &[(item::TEE, 18), (item::JEANS, 12), (item::HOODIE, 8)],
        LIVING => &[(item::HOODIE, 15), (item::JACKET, 10), (item::VEST, 7), (item::DAYPACK, 25)],
        _ => &[],
    }
}

// The garment of one room, if it has one: `seed` is the room's.
pub fn garment(seed: u32, list: Chances) -> Option<item::ItemId> {
    let mut rng = Rng::new(seed ^ 0xC107_4E55);
    let pick = (roll(&mut rng) * 1000.0) as u32;
    let mut sum = 0;
    for i in 0..list.len() {
        sum += list[i].1;
        if pick < sum {
            return Some(list[i].0);
        }
    }
    None
}

fn roll(rng: &mut Rng) -> f64 {
    rng.next_f32() as f64
}

// loot-rules.js rollZone for a room of a home: the original's names of what the room holds, draw for draw.
pub fn roll_room(rng: &mut Rng, room: u8, out: &mut Vec<&'static str>) {
    out.clear();
    let min = (ZONE_MIN + room_count(room)).max(0);
    let max = (ZONE_MAX + room_count(room)).max(min);
    let n = min + (roll(rng) * ((max - min + 1) as f64)).floor() as i32;
    let mut weights: Vec<(&'static str, f64)> = Vec::new();
    for i in 0..ZONE_DISTRIBUTION.len() {
        weights.push(ZONE_DISTRIBUTION[i]);
    }
    let mut own: Vec<(&'static str, f64)> = Vec::new();
    room_weights(room, &mut own);
    for i in 0..own.len() {
        let mut found = false;
        for k in 0..weights.len() {
            if weights[k].0 == own[i].0 {
                weights[k].1 *= own[i].1;
                found = true;
            }
        }
        if !found {
            weights.push(own[i]);
        }
    }
    let mut total = 0.0;
    for k in 0..weights.len() {
        total += weights[k].1;
    }
    for _i in 0..n {
        let t = roll(rng) * total;
        let mut sum = 0.0;
        for k in 0..weights.len() {
            sum += weights[k].1;
            if t < sum {
                out.push(weights[k].0);
                break;
            }
        }
    }
    for i in 0..ZONE_COLLECTION.len() {
        if roll(rng) * 100.0 < ZONE_COLLECTION[i].1 {
            out.push(ZONE_COLLECTION[i].0);
        }
    }
    let mut more: Vec<(&'static str, f64)> = Vec::new();
    room_collection(room, &mut more);
    for i in 0..more.len() {
        if roll(rng) * 100.0 < more[i].1 {
            out.push(more[i].0);
        }
    }
}

// The item of one of the original's names, if there is one. "food" draws which food it is.
fn item_of(name: &str, rng: &mut Rng) -> Option<item::ItemId> {
    match name {
        "food" => Some(item::random_food(false, roll(rng))),
        "water" => Some(item::WATER),
        "bandage" => Some(item::BANDAGE),
        "medkit" => Some(item::MEDKIT),
        "bat" => Some(item::BAT),
        "knife" => Some(item::KNIFE),
        "pistol" => Some(item::PISTOL),
        "shotgun" => Some(item::SHOTGUN),
        "rifle" => Some(item::RIFLE),
        "ammo9" => Some(item::AMMO_9),
        "shells" => Some(item::SHELLS),
        "ammo308" => Some(item::AMMO_308),
        "cloth" => Some(item::CLOTH),
        "mre" => Some(item::MRE),
        "rationBar" => Some(item::RATION_BAR),
        "chocolate" => Some(item::CHOCOLATE),
        "dirtyClothes" => Some(item::DIRTY_CLOTHES),
        "schoolBag" => Some(item::DAYPACK),
        "hikingPack" => Some(item::HIKING_PACK),
        "cap" => Some(item::CAP),
        "beanie" => Some(item::BEANIE),
        "jacket" => Some(item::JACKET),
        "workTrousers" => Some(item::CARGO_PANTS),
        _ => None,
    }
}

// One thing a room holds: what, and in which of the room's pieces (an index into the list given), or NOWHERE: on the floor.
#[derive(Clone, Copy)]
pub struct Rolled {
    pub stack: Stack,
    pub at: usize,
}

// What a whole room holds: `seed` is the room's own, `room` worldgen's houseplan room kind, `pieces` the kinds of all of the
// room's furniture. A pure function of the three, so the order in which its pieces are searched changes nothing.
pub fn room_loot(seed: u32, room: u8, pieces: &[u8], out: &mut Vec<Rolled>) {
    out.clear();
    let mut rng = Rng::new(seed);
    let mut names: Vec<&'static str> = Vec::new();
    roll_room(&mut rng, room, &mut names);
    if room == BEDROOM && roll(&mut rng) * 100.0 < PISTOL_PERCENT {
        names.push("pistol");
    }
    for i in 0..names.len() {
        let what = match item_of(names[i], &mut rng) {
            Some(w) => w,
            None => continue,
        };
        let mut into: Vec<usize> = Vec::new();
        for p in 0..pieces.len() {
            let list = loot_list(pieces[p]);
            for k in 0..list.len() {
                if list[k] == names[i] {
                    into.push(p);
                }
            }
        }
        if into.is_empty() {
            for p in 0..pieces.len() {
                if searchable(pieces[p]) {
                    into.push(p);
                }
            }
        }
        let floor = roll(&mut rng) < FLOOR_SHARE;
        let pick = roll(&mut rng);
        let at = if into.is_empty() || floor { NOWHERE } else { into[((pick * (into.len() as f64)) as usize).min(into.len() - 1)] };
        out.push(Rolled { stack: Stack { item: what, count: item::def(what).pickup }, at: at });
    }
}

// ---- a round's rooms (battle royale; docs/design/modes.md). Ours. Nobody eats or builds in a round, so none of the above: guns, each with its own
// rounds, and what helps in a fight.

// Which gun, by weight. The strong ones are the rare ones.
pub const ROUND_GUNS: Chances = &[(item::PISTOL, 20), (item::REVOLVER, 9), (item::SHOTGUN, 14), (item::SAWN_OFF, 7), (item::SMG, 16), (item::CARBINE, 8), (item::AK, 8), (item::WINCHESTER, 6), (item::MOSIN, 5), (item::GARAND, 4), (item::RIFLE, 4), (item::CROSSBOW, 3)];
// And what else.
pub const ROUND_THINGS: Chances = &[(item::BANDAGE, 26), (item::MEDKIT, 9), (item::AMMO_9, 12), (item::SHELLS, 8), (item::AMMO_762, 6), (item::AMMO_556, 6), (item::AMMO_308, 6), (item::FIRE_BOTTLE, 5), (item::BAT, 3), (item::HATCHET, 3), (item::MACHETE, 3), (item::RED_DOT, 4), (item::SCOPE, 3), (item::BIG_MAGAZINE, 3), (item::FOREGRIP, 2), (item::SUPPRESSOR, 2), (item::HIKING_PACK, 3)];

// And behind the fronts of the cupboards, wardrobes and drawers, each of which has its own draw: small things mostly, rounds first.
pub const ROUND_SHUT: Chances = &[(item::AMMO_9, 22), (item::SHELLS, 12), (item::AMMO_762, 9), (item::AMMO_556, 9), (item::AMMO_308, 8), (item::AMMO_44, 5), (item::BOLTS, 2), (item::BANDAGE, 17), (item::MEDKIT, 3), (item::FIRE_BOTTLE, 4), (item::SUPPRESSOR, 2), (item::RED_DOT, 2), (item::SCOPE, 2), (item::BIG_MAGAZINE, 2), (item::VEST, 2), (item::TACTICAL_PACK, 1), (item::PISTOL, 2), (item::REVOLVER, 1)];
// Of 100 of them, those that have something: it is inside in six of ten, else on top (worldlib's spots.rs). (The owner opened many and found all of
// them empty: 5 of 100 were not, when only the room's few things lay in them.)
pub const ROUND_SHUT_PERCENT: f64 = 60.0;

// A piece with fronts that open (worldlib's furniture::opens).
pub fn has_fronts(piece: u8) -> bool {
    piece == WARDROBE || piece == FRIDGE || piece == COUNTER || piece == SINK || piece == SHOE_CABINET || piece == DRESSER || piece == NIGHTSTAND || piece == TV
}

// One of a list by weight.
fn drawn(rng: &mut Rng, list: Chances) -> item::ItemId {
    let all: u32 = list.iter().map(|e| e.1).sum();
    let mut left = (roll(rng) * all as f64) as u32;
    for e in list.iter() {
        if left < e.1 {
            return e.0;
        }
        left -= e.1;
    }
    list[0].0
}

// In how many of 100 rooms of a kind there is a gun (any other kind: a room of a public building).
pub fn round_gun_percent(room: u8) -> f64 {
    match room {
        BEDROOM => 35.0,
        LIVING => 30.0,
        KITCHEN | HALL => 15.0,
        BATHROOM => 5.0,
        _ => 40.0,
    }
}

// What a room holds in a round, as room_loot. `sure`: it has a gun, and that lies open on the floor.
pub fn round_room(seed: u32, sure: bool, room: u8, pieces: &[u8], out: &mut Vec<Rolled>) {
    out.clear();
    let mut rng = Rng::new(seed ^ 0x0B47_71E5);
    let mut into: Vec<usize> = Vec::new();
    for p in 0..pieces.len() {
        if searchable(pieces[p]) {
            into.push(p);
        }
    }
    let has = roll(&mut rng) * 100.0 < round_gun_percent(room);
    let gun = drawn(&mut rng, ROUND_GUNS);
    let (open, pick) = (roll(&mut rng) < 0.5, roll(&mut rng));
    let place = |open: bool, pick: f64| if open || into.is_empty() { NOWHERE } else { into[((pick * (into.len() as f64)) as usize).min(into.len() - 1)] };
    if sure || has {
        let d = weapon::def(item::def(gun).weapon);
        let at = place(sure || open, pick);
        out.push(Rolled { stack: Stack { item: gun, count: 1 }, at: at });
        out.push(Rolled { stack: Stack { item: d.ammo, count: (d.magazine * 3).max(9) }, at: at });
    }
    for chance in [0.65, 0.3] {
        let (is, what) = (roll(&mut rng) < chance, drawn(&mut rng, ROUND_THINGS));
        let (open, pick) = (roll(&mut rng) < 0.4, roll(&mut rng));
        if is {
            let d = item::def(what);
            out.push(Rolled { stack: Stack { item: what, count: if d.kind == item::Kind::Ammo { d.pickup * 2 } else { d.pickup } }, at: place(open, pick) });
        }
    }
    // (after all the others, by dice of their own)
    let mut rng = Rng::new(seed ^ 0x51D3_0A2F);
    for p in 0..pieces.len() {
        let (is, what) = (roll(&mut rng) * 100.0 < ROUND_SHUT_PERCENT, drawn(&mut rng, ROUND_SHUT));
        if is && has_fronts(pieces[p]) && !out.iter().any(|o| o.at == p) {
            out.push(Rolled { stack: Stack { item: what, count: item::def(what).pickup }, at: p });
        }
    }
}

// How much of an item lies together in one pile of what a body or a container gives. (Not the stacks of an inventory, gamerules_rs::things:
// what is taken up is divided by those.)
fn pile(what: item::ItemId) -> u16 {
    let kind = item::def(what).kind;
    if kind == item::Kind::Weapon || kind == item::Kind::Part {
        return 1;
    }
    match what {
        item::MRE => 5,
        item::BANDAGE => 30,
        item::MEDKIT => 2,
        item::DAYPACK | item::FIELD_PACK | item::HIKING_PACK | item::TACTICAL_PACK | item::CAP | item::BEANIE | item::BOONIE | item::HELMET | item::BANDANA | item::SUNGLASSES => 1,
        item::JACKET | item::HOODIE | item::VEST | item::CARGO_PANTS | item::TEE | item::JEANS => 1,
        item::FIRE_BOTTLE => 6,
        item::AMMO_9 => 60,
        item::AMMO_762 | item::AMMO_556 => 40,
        item::SHELLS | item::AMMO_44 => 24,
        item::BOLTS => 6,
        item::AMMO_308 => 20,
        item::BREAD | item::CHEESE | item::PEAR | item::JAM | item::BERRIES | item::MUSHROOMS => 6,
        item::NAILS => 50,
        _ => 10,
    }
}

fn push(out: &mut Vec<Stack>, what: item::ItemId, count: u16) {
    for i in 0..out.len() {
        if out[i].item == what && out[i].count + count <= pile(what) {
            out[i].count += count;
            return;
        }
    }
    out.push(Stack { item: what, count: count });
}

// What a body has beside its rags, by a roll of 0 to 99: four in ten have one of these on them.
pub fn in_pocket(roll: u32) -> Option<item::ItemId> {
    if roll < 18 {
        Some(item::AMMO_9)
    } else if roll < 30 {
        Some(item::BANDAGE)
    } else if roll < 40 {
        Some(item::CHOCOLATE)
    } else {
        None
    }
}

// Adds a thing to what a container holds, onto a stack of the same if there is one.
pub fn put_in(out: &mut Vec<Stack>, thing: Stack) {
    push(out, thing.item, thing.count);
}

// What one container holds if it is the only piece of its room: `seed` is the room's, `room` worldgen's houseplan room kind.
pub fn contents(seed: u32, piece: u8, room: u8, out: &mut Vec<Stack>) {
    out.clear();
    let pieces = [piece];
    let mut all: Vec<Rolled> = Vec::new();
    room_loot(seed, room, &pieces, &mut all);
    for i in 0..all.len() {
        if all[i].at == 0 {
            put_in(out, all[i].stack);
        }
    }
}

// The zombie rows: what a killed one carries, each an independent chance in percent.
pub fn body_row(kind: u8, out: &mut Vec<(&'static str, f64)>) {
    out.clear();
    if kind == foe::FERAL {
        out.push(("dirtyClothes", 35.0));
        out.push(("ammo9", 10.0));
        out.push(("schoolBag", 1.0));
    } else if kind == foe::POLICE {
        out.push(("dirtyClothes", 40.0));
        out.push(("ammo9", 45.0));
        out.push(("shells", 20.0));
        out.push(("ammo762", 10.0));
        out.push(("riotVisor", 5.0));
        out.push(("riotGloves", 6.0));
        out.push(("riotLegGuards", 5.0));
    } else if kind == foe::SOLDIER {
        out.push(("dirtyClothes", 35.0));
        out.push(("ammo556", 40.0));
        out.push(("mre", 15.0));
        out.push(("bandage", 20.0));
    } else if kind == foe::BRUTE {
        out.push(("dirtyClothes", 80.0));
        out.push(("ammo9", 25.0));
        out.push(("shells", 15.0));
        out.push(("hikingPack", 1.0));
    } else {
        out.push(("dirtyClothes", 50.0));
        out.push(("food", 5.0));
        out.push(("ammo9", 15.0));
        out.push(("schoolBag", 2.0));
        out.push(("hikingPack", 0.3));
    }
}

// sim/bodies.js rollBodyContents: the original's names of what a body of a kind holds, draw for draw. A zombie's food is a ration
// bar or chocolate (foods.js, the zombie weights 5 and 4).
pub fn roll_body(rng: &mut Rng, kind: u8, out: &mut Vec<&'static str>) {
    out.clear();
    let mut row: Vec<(&'static str, f64)> = Vec::new();
    body_row(kind, &mut row);
    for i in 0..row.len() {
        if roll(rng) * 100.0 < row[i].1 {
            let mut name = row[i].0;
            if name == "food" {
                name = if roll(rng) * 9.0 < 5.0 { "rationBar" } else { "chocolate" };
            }
            out.push(name);
        }
    }
}

// How many of a thing a body gives at once.
pub fn body_amount(kind: u8, what: item::ItemId) -> u16 {
    if what == item::DIRTY_CLOTHES {
        return if kind == foe::BRUTE { 2 } else { 1 };
    }
    item::def(what).pickup
}

// What a dead zombie of a kind carries. `arms`: the rounds of the newer guns too (docs/design/arms.md). Each row is drawn by itself and a round is no
// draw, so everything else it carries is as without them.
pub fn body_contents(seed: u32, kind: u8, arms: bool, out: &mut Vec<Stack>) {
    out.clear();
    let mut rng = Rng::new(seed);
    let mut names: Vec<&'static str> = Vec::new();
    roll_body(&mut rng, kind, &mut names);
    for i in 0..names.len() {
        let newer = if !arms { None } else if names[i] == "ammo556" { Some(item::AMMO_556) } else if names[i] == "ammo762" { Some(item::AMMO_762) } else { None };
        if let Some(what) = newer {
            push(out, what, body_amount(kind, what));
        } else if let Some(what) = item_of(names[i], &mut rng) {
            push(out, what, body_amount(kind, what));
        }
    }
}

// What supply crate `n` of a life holds (0 is the first): a gun, its rounds, and something for the body. Ours.
pub fn crate_contents(n: u32, out: &mut Vec<Stack>) {
    // the crate that answers the radio tower holds what three do
    let (first, many) = if n >= BIG_CRATE { (n - BIG_CRATE, 3) } else { (n, 1) };
    for k in 0..many {
        one_crate(first + k, out);
    }
}

pub const BIG_CRATE: u32 = 1 << 16; // numbers from here on are big ones

fn one_crate(n: u32, out: &mut Vec<Stack>) {
    let (gun, ammo, count) = match n % 3 {
        0 => (item::SMG, item::AMMO_9, 45),
        1 => (item::SHOTGUN, item::SHELLS, 14),
        _ => (item::RIFLE, item::AMMO_308, 20),
    };
    put_in(out, Stack { item: gun, count: 1 });
    put_in(out, Stack { item: ammo, count: count });
    put_in(out, Stack { item: if n % 2 == 0 { item::BANDAGE } else { item::MEDKIT }, count: if n % 2 == 0 { 2 } else { 1 } });
    put_in(out, Stack { item: item::MRE, count: 1 });
    put_in(out, Stack { item: item::FIRE_BOTTLE, count: 2 });
}
