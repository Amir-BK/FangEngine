//! What a thing is to an inventory: how large, how many in a stack, where it is worn or carried, and what room it has inside. The ids are those of
//! survival's item.rs. An id that is not here is one cell large and does not stack.

// Made from world/gamerules/src/things.rt by tools/strip.sh: change that file, not this one.

/// The places on the body. The room inside the garment in place p is place p + INSIDE.
pub const HANDS: u8 = 0;
pub const HEAD: u8 = 1;
pub const TOP: u8 = 2;
pub const VEST: u8 = 3;
pub const LEGS: u8 = 4;
pub const BACK: u8 = 5;
pub const SHOULDER: u8 = 6;
/// A blade, a bat.
pub const SIDE: u8 = 7;
/// A second long gun: what goes on the shoulder goes here too.
pub const SECOND: u8 = 8;
/// A sidearm.
pub const HOLSTER: u8 = 9;
pub const PLACES: u8 = 10;
pub const INSIDE: u8 = 16;

/// Its cells, wide and high.
pub fn size(item: u8) -> (u8, u8) {
    match item {
        0 | 1 | 3 | 7 => (2, 2),       // cans, chips, peanut butter
        2 | 4 | 5 | 8 | 53 | 79 | 85 => (1, 2),  // bars, crackers, a soda, a fire bottle, a long magazine, a pipe bomb
        9 | 10 => (2, 3),              // cereal, an MRE
        11 | 80 => (1, 3),             // a water bottle, full or empty
        13 => (3, 3),                  // a medkit
        14 | 56 | 57 | 65 | 67 => (1, 5),  // the bat, nail bat, wooden spear, machete, crowbar
        66 | 68 => (2, 6),             // fire axe, sledgehammer
        15 => (1, 2),                  // a knife
        16 => (2, 4),                  // a hatchet
        17 | 62 => (3, 2),             // the pistol, the revolver
        63 => (4, 2),                  // the sawn-off shotgun
        18 | 30 | 60 | 61 => (7, 2),   // shotgun, Winchester, AK, service rifle
        64 => (6, 3),                  // the crossbow
        19 | 29 => (8, 2),             // hunting rifle, Garand
        28 => (9, 2),                  // the Mosin
        52 => (5, 3),                  // the submachine gun
        23 => (1, 4),                  // wood
        26 | 27 | 81 | 82 | 83 => (2, 2),  // scrap, dirty clothes, a canteen however full
        31 | 34 | 86 | 93 => (2, 2),        // bread, jam, a charge, pelt
        32 | 58 | 59 | 91 | 92 => (2, 1),   // cheese, jam bread, cheese bread, raw/cooked meat
        73 | 74 | 76 | 78 => (2, 1),   // suppressors, a scope, a bipod
        41 | 87 => (4, 4),             // the packs (and a gas bottle)
        42 => (5, 5),
        43 | 44 => (6, 6),
        45 | 88 => (2, 2),             // hats, a helmet
        46 => (2, 1),
        47 => (3, 2),
        48 => (4, 3),                  // jacket, hoodie, vest
        49 | 50 => (3, 3),
        51 => (3, 3),                  // cargo pants
        54 => (2, 2),                  // T-shirt
        55 => (3, 2),                  // jeans
        _ => (1, 1),
    }
}

/// The most in one stack.
pub fn stack(item: u8) -> u16 {
    match item {
        12 => 4,       // bandages
        20 => 60,      // rounds
        21 | 71 => 24,
        69 | 70 => 40,
        22 => 20,
        24 => 50,      // nails
        23 => 5,       // wood
        25 | 26 | 27 => 10,
        35 | 36 | 72 => 6,  // berries, mushrooms, bolts
        37 | 38 | 39 | 40 | 91 | 92 | 93 => 4,
        _ => 1,
    }
}

/// Where on the body it belongs; HANDS: nowhere else.
pub fn slot(item: u8) -> u8 {
    match item {
        45 | 46 | 47 | 88 | 89 | 90 => HEAD,
        48 | 49 | 54 => TOP,
        50 => VEST,
        51 | 55 => LEGS,
        41 | 42 | 43 | 44 => BACK,
        18 | 19 | 28 | 29 | 30 | 52 | 60 | 61 | 64 => SHOULDER,
        14 | 16 | 56 | 57 | 65 | 66 | 67 | 68 => SIDE,
        17 | 62 | 63 => HOLSTER,
        _ => HANDS,
    }
}

/// The place whose things a place on the body takes: its own, but the second long gun's takes the shoulder's.
pub fn kind(place: u8) -> u8 {
    if place == SECOND { SHOULDER } else { place }
}

/// The room inside it, in cells wide and high; (0, 0): none.
pub fn grid(item: u8) -> (u8, u8) {
    match item {
        48 => (6, 4),
        49 => (4, 3),
        50 => (5, 3),
        51 => (6, 3),
        55 => (5, 2),
        41 => (6, 5),
        42 => (6, 7),
        43 => (7, 8),
        44 => (7, 9),
        _ => (0, 0),
    }
}
