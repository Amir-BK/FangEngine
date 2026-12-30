// craft - the pure rules of diegetic world-blueprint crafting (C1): recipes, surface tiers (Ground, Table, Workbench),
// part positions on a blueprint, and item-conserving feed helpers. No world, no drawing, no clock.
// World-side placement, surface snapping, loose-item feeding, assembly ticks and prop simulation live in worldlib's survive_craft.rs.

use crate::item::{self, ItemId};

pub const SURFACE_GROUND: u8 = 0;
pub const SURFACE_TABLE: u8 = 1;
pub const SURFACE_BENCH: u8 = 2;

pub const PROP_CAMPFIRE: u8 = 0;
pub const PROP_WORK_LIGHT: u8 = 1;
pub const PROP_SPIKES: u8 = 2;
pub const PROP_WORKBENCH: u8 = 3;
pub const PROP_BARREL: u8 = 4;
pub const PROP_CRATE: u8 = 5;
pub const PROP_SNARE: u8 = 6;
pub const PROPS: u8 = 7;

pub const MAX_PARTS: usize = 3;
pub const COUNT: usize = 18;
const MUFFLER: usize = 12; // the recipe that makes a part for a gun

pub const REACH: f64 = 120.0;          // game units from player to work a blueprint or prop
pub const LOOSE_PULL: f64 = 85.0;      // radius around a blueprint from which loose world items can be fed directly
// On the whole island, whoever's life it was made in: every one of them is looked at in every step, and drawn. (Boards, bars and blocks are not counted.)
pub const MAX_BLUEPRINTS: usize = 24;
pub const PLANS_FULL: &str = "24 plans: finish one first";
pub const MAX_PROPS: usize = 96;
pub const PROPS_FULL: &str = "96 stand: take one down";
pub const CAMPFIRE_SECONDS: f64 = 300.0;
pub const LIGHT_SECONDS: f64 = 600.0;
pub const SPIKE_HP: f64 = 12.0;
pub const SPIKE_DPS: f64 = 0.7;
pub const SPIKE_SLOW: f64 = 0.55;
pub const NOISE_TICK: f64 = 0.55;      // seconds between assembly sound pulses

#[derive(Clone, Copy, PartialEq)]
pub enum Output {
    Item(ItemId, u16),
    Prop(u8),
}

#[derive(Clone, Copy)]
pub struct Part {
    pub item: ItemId,
    pub count: u16,
    pub off: [f64; 3], // local blueprint offset (right, forward, up) in game units
    pub yaw: f32,
}

#[derive(Clone, Copy)]
pub struct Recipe {
    pub id: u8,
    pub key: &'static str,
    pub name: &'static str,
    pub surface: u8,
    pub out: Output,
    pub parts: [Part; MAX_PARTS],
    pub part_count: usize,
    pub seconds: f64,
    pub noise: f64,
    pub outdoor_only: bool,
}

pub fn surface_ok(have: u8, need: u8) -> bool {
    have >= need
}

pub fn surface_name(s: u8) -> &'static str {
    match s {
        SURFACE_TABLE => "Table",
        SURFACE_BENCH => "Bench",
        _ => "Ground",
    }
}

pub fn prop_name(kind: u8) -> &'static str {
    match kind {
        PROP_CAMPFIRE => "Campfire",
        PROP_WORK_LIGHT => "Scrap work light",
        PROP_SPIKES => "Spike barricade",
        PROP_WORKBENCH => "Field workbench",
        PROP_BARREL => "Rain barrel",
        PROP_CRATE => "Storage crate",
        PROP_SNARE => "Rabbit snare",
        _ => "Prop",
    }
}

fn empty_part() -> Part {
    Part { item: item::WOOD, count: 0, off: [0.0, 0.0, 0.0], yaw: 0.0 }
}

fn part(item_id: ItemId, count: u16, x: f64, y: f64, z: f64, yaw: f32) -> Part {
    Part { item: item_id, count: count, off: [x, y, z], yaw: yaw }
}

fn make2(id: u8, key: &'static str, name: &'static str, surface: u8, out: Output, a: Part, b: Part, seconds: f64, noise: f64, outdoor_only: bool) -> Recipe {
    Recipe { id: id, key: key, name: name, surface: surface, out: out, parts: [a, b, empty_part()], part_count: 2, seconds: seconds, noise: noise, outdoor_only: outdoor_only }
}

fn make1(id: u8, key: &'static str, name: &'static str, surface: u8, out: Output, a: Part, seconds: f64, noise: f64, outdoor_only: bool) -> Recipe {
    Recipe { id: id, key: key, name: name, surface: surface, out: out, parts: [a, empty_part(), empty_part()], part_count: 1, seconds: seconds, noise: noise, outdoor_only: outdoor_only }
}

fn make3(id: u8, key: &'static str, name: &'static str, surface: u8, out: Output, a: Part, b: Part, c: Part, seconds: f64, noise: f64, outdoor_only: bool) -> Recipe {
    Recipe { id: id, key: key, name: name, surface: surface, out: out, parts: [a, b, c], part_count: 3, seconds: seconds, noise: noise, outdoor_only: outdoor_only }
}

// The pipe bomb's, which only some modes have (Mode::pipe_bombs): it is not among the COUNT of non-pipe recipes.
pub const PIPE: u8 = 15;
pub const ALL: usize = 19; // with it and recipes 16..19

// count, nth and is_there in a mode with pipe bombs or without.
pub fn count_with(arms: bool, pipes: bool) -> usize {
    count(arms) + if pipes { 1 } else { 0 }
}

pub fn nth_with(i: usize, arms: bool, pipes: bool) -> u8 {
    if pipes && i == count(arms) { PIPE } else { nth(i, arms) }
}

pub fn is_there_with(id: u8, arms: bool, pipes: bool) -> bool {
    if id == PIPE { pipes } else { is_there(id, arms) }
}

// How many of them there are: one makes a part for a gun, so without guns that take parts (Survival::arms) it is not among them.
pub fn count(arms: bool) -> usize {
    if arms { COUNT } else { COUNT - 1 }
}

// Recipe `i` of those there are then. (A recipe keeps its number, which is in kept bases.)
pub fn nth(i: usize, arms: bool) -> u8 {
    let mut id = if !arms && i >= MUFFLER { i + 1 } else { i };
    if id >= PIPE as usize {
        id += 1;
    }
    id as u8
}

pub fn is_there(id: u8, arms: bool) -> bool {
    (id as usize) < ALL && id != PIPE && (arms || id as usize != MUFFLER)
}

// The crafting recipes. Ground recipes work anywhere flat; Table recipes work on house tables/counters/desks (or benches);
// Bench recipes require a barn/hangar workbench or a player-built Field workbench.
pub fn def(id: u8) -> Recipe {
    match id {
        0 => make2(
            0, "field_bandage", "Field bandage", SURFACE_GROUND,
            Output::Item(item::BANDAGE, 1),
            part(item::CLOTH, 1, -8.0, 0.0, 0.0, 0.2),
            part(item::TAPE, 1, 8.0, 0.0, 0.0, -0.3),
            0.9, 180.0, false,
        ),
        1 => make1(
            1, "cordage", "Field cordage", SURFACE_GROUND,
            Output::Item(item::TWINE, 2),
            part(item::CLOTH, 2, 0.0, 0.0, 0.0, 0.0),
            1.1, 140.0, false,
        ),
        2 => make2(
            2, "jam_bread", "Jam bread", SURFACE_GROUND,
            Output::Item(item::JAM_BREAD, 1),
            part(item::BREAD, 1, -8.0, 0.0, 0.0, 0.0),
            part(item::JAM, 1, 8.0, 0.0, 0.0, 0.0),
            0.8, 100.0, false,
        ),
        3 => make2(
            3, "cheese_bread", "Cheese bread", SURFACE_GROUND,
            Output::Item(item::CHEESE_BREAD, 1),
            part(item::BREAD, 1, -8.0, 0.0, 0.0, 0.0),
            part(item::CHEESE, 1, 8.0, 0.0, 0.0, 0.2),
            0.8, 100.0, false,
        ),
        4 => make3(
            4, "nail_bat", "Nail bat", SURFACE_GROUND,
            Output::Item(item::NAIL_BAT, 1),
            part(item::BAT, 1, 0.0, -4.0, 0.0, 0.0),
            part(item::NAILS, 5, 14.0, 8.0, 0.0, 0.5),
            part(item::TAPE, 1, -12.0, 7.0, 0.0, -0.3),
            2.0, 420.0, false,
        ),
        5 => make3(
            5, "spear", "Wooden spear", SURFACE_GROUND,
            Output::Item(item::SPEAR, 1),
            part(item::WOOD, 1, 0.0, -4.0, 0.0, 0.0),
            part(item::SCRAP, 1, 15.0, 4.0, 0.0, 0.4),
            part(item::TWINE, 1, -10.0, 6.0, 0.0, -0.2),
            2.2, 320.0, false,
        ),
        6 => make2(
            6, "campfire", "Campfire", SURFACE_GROUND,
            Output::Prop(PROP_CAMPFIRE),
            part(item::WOOD, 3, -6.0, 0.0, 0.0, 0.2),
            part(item::CLOTH, 1, 8.0, 2.0, 0.0, -0.3),
            2.4, 300.0, true,
        ),
        7 => make3(
            7, "spikes", "Spike barricade", SURFACE_GROUND,
            Output::Prop(PROP_SPIKES),
            part(item::WOOD, 3, -12.0, 0.0, 0.0, 0.0),
            part(item::NAILS, 6, 12.0, 6.0, 0.0, 0.4),
            part(item::TWINE, 1, 0.0, -10.0, 0.0, 0.0),
            3.0, 460.0, true,
        ),
        8 => make3(
            8, "workbench", "Field workbench", SURFACE_GROUND,
            Output::Prop(PROP_WORKBENCH),
            part(item::WOOD, 4, -14.0, 0.0, 0.0, 0.0),
            part(item::NAILS, 6, 0.0, 10.0, 0.0, 0.3),
            part(item::SCRAP, 2, 14.0, 0.0, 0.0, -0.2),
            3.2, 480.0, false,
        ),
        9 => make3(
            9, "clean_bandage", "Clean bandages", SURFACE_TABLE,
            Output::Item(item::BANDAGE, 2),
            part(item::DIRTY_CLOTHES, 1, -10.0, 0.0, 0.0, 0.1),
            part(item::SOAP, 1, 0.0, 8.0, 0.0, 0.0),
            part(item::WATER, 1, 10.0, 0.0, 0.0, 0.0),
            1.8, 200.0, false,
        ),
        10 => make3(
            10, "work_light", "Scrap work light", SURFACE_TABLE,
            Output::Prop(PROP_WORK_LIGHT),
            part(item::SCRAP, 2, -10.0, 0.0, 0.0, 0.1),
            part(item::BATTERIES, 1, 10.0, 4.0, 0.0, -0.2),
            part(item::TAPE, 1, 0.0, -8.0, 0.0, 0.0),
            2.4, 280.0, false,
        ),
        11 => make3(
            11, "scrap_hatchet", "Scrap hatchet", SURFACE_BENCH,
            Output::Item(item::HATCHET, 1),
            part(item::WOOD, 1, -10.0, -2.0, 0.0, 0.0),
            part(item::SCRAP, 2, 10.0, 2.0, 0.0, 0.4),
            part(item::TWINE, 1, 0.0, 8.0, 0.0, -0.2),
            2.8, 440.0, false,
        ),
        13 => make3(
            13, "rain_barrel", "Rain barrel", SURFACE_GROUND,
            Output::Prop(PROP_BARREL),
            part(item::WOOD, 3, -12.0, 0.0, 0.0, 0.1),
            part(item::CLOTH, 2, 12.0, 4.0, 0.0, 0.3),
            part(item::TAPE, 1, 4.0, -10.0, 0.0, -0.2),
            2.8, 170.0, true,
        ),
        14 => make2(
            14, "storage_crate", "Storage crate", SURFACE_GROUND,
            Output::Prop(PROP_CRATE),
            part(item::WOOD, 3, -8.0, 0.0, 0.0, 0.0),
            part(item::NAILS, 6, 12.0, 4.0, 0.0, 0.4),
            3.0, 210.0, false,
        ),
        15 => make3(
            15, "pipe_bomb", "Pipe bomb", SURFACE_TABLE,
            Output::Item(item::PIPE_BOMB, 1),
            part(item::SCRAP, 2, -10.0, 0.0, 0.0, 0.3),
            part(item::TAPE, 1, 0.0, 9.0, 0.0, -0.2),
            part(item::SHELLS, 4, 11.0, -2.0, 0.0, 0.2),
            6.0, 380.0, false,
        ),
        16 => make2(
            16, "snare", "Rabbit snare", SURFACE_GROUND,
            Output::Prop(PROP_SNARE),
            part(item::WOOD, 1, -7.0, 0.0, 0.0, 0.1),
            part(item::TWINE, 1, 7.0, 0.0, 0.0, -0.2),
            1.6, 160.0, true,
        ),
        17 => make3(
            17, "pelt_jacket", "Fur-lined jacket", SURFACE_TABLE,
            Output::Item(item::JACKET, 1),
            part(item::PELT, 2, -10.0, 0.0, 0.0, 0.1),
            part(item::CLOTH, 2, 10.0, 0.0, 0.0, -0.1),
            part(item::TWINE, 1, 0.0, 9.0, 0.0, 0.2),
            3.0, 200.0, false,
        ),
        18 => make3(
            18, "pelt_pack", "Pelt pack", SURFACE_BENCH,
            Output::Item(item::FIELD_PACK, 1),
            part(item::PELT, 3, -10.0, 0.0, 0.0, 0.0),
            part(item::TWINE, 2, 10.0, 4.0, 0.0, 0.3),
            part(item::WOOD, 1, 0.0, -9.0, 0.0, -0.2),
            3.4, 240.0, false,
        ),
        _ => make2(
            12, "muffler", "Scrap suppressor", SURFACE_BENCH,
            Output::Item(item::MUFFLER, 1),
            part(item::SCRAP, 2, -8.0, 0.0, 0.0, 0.3),
            part(item::TAPE, 1, 8.0, 0.0, 0.0, -0.2),
            2.6, 380.0, false,
        ),
    }
}

pub fn find(word: &str) -> Option<u8> {
    let mut want = String::new();
    for c in word.trim().chars() {
        let c = if c >= 'A' && c <= 'Z' { ((c as u8) + 32) as char } else { c };
        want.push(if c == ' ' { '_' } else { c });
    }
    for i in 0..ALL {
        let r = def(i as u8);
        let mut rname = String::new();
        for c in r.name.chars() {
            let c = if c >= 'A' && c <= 'Z' { ((c as u8) + 32) as char } else { c };
            rname.push(if c == ' ' { '_' } else { c });
        }
        if r.key == want || rname == want {
            return Some(r.id);
        }
    }
    match want.parse::<usize>() {
        Ok(n) if n < ALL => Some(n as u8),
        _ => None,
    }
}

pub fn part_need(filled: &[u16; MAX_PARTS], r: &Recipe, idx: usize) -> u16 {
    if idx >= r.part_count {
        return 0;
    }
    let need = r.parts[idx].count;
    if filled[idx] >= need { 0 } else { need - filled[idx] }
}

pub fn all_filled(filled: &[u16; MAX_PARTS], r: &Recipe) -> bool {
    for i in 0..r.part_count {
        if filled[i] < r.parts[i].count {
            return false;
        }
    }
    true
}

// Returns the first unfilled part index that accepts `item_id`.
pub fn can_feed_item(filled: &[u16; MAX_PARTS], r: &Recipe, item_id: ItemId) -> Option<usize> {
    for i in 0..r.part_count {
        if r.parts[i].item == item_id && filled[i] < r.parts[i].count {
            return Some(i);
        }
    }
    None
}
