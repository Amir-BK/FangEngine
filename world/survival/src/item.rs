// item - every thing that can lie in the bag: its id, name and what using it does. Ported from ZombieGame's
// public/foods.js and survival.js ITEM_TYPES (the first playable's part of them). Owner: the needs-and-bag slice.
// The ids are a contract between the slices (loot tables, weapons, the bag, the console's `give`): add new ones at the end.

use crate::weapon;
use gamerules_rs::things;

pub type ItemId = u8;

// food, in the order of foods.js (its rows without a weight are not here)
pub const BEANS: ItemId = 0;
pub const SOUP: ItemId = 1;
pub const RATION_BAR: ItemId = 2;
pub const CHIPS: ItemId = 3;
pub const CHOCOLATE: ItemId = 4;
pub const CRACKERS: ItemId = 5;
pub const APPLE: ItemId = 6;
pub const PEANUT_BUTTER: ItemId = 7;
pub const SODA: ItemId = 8;
pub const CEREAL: ItemId = 9;
pub const MRE: ItemId = 10;
// drink and healing
pub const WATER: ItemId = 11;
pub const BANDAGE: ItemId = 12;
pub const MEDKIT: ItemId = 13;
// weapons and their ammunition
pub const BAT: ItemId = 14;
pub const KNIFE: ItemId = 15;
pub const HATCHET: ItemId = 16;
pub const PISTOL: ItemId = 17;
pub const SHOTGUN: ItemId = 18;
pub const RIFLE: ItemId = 19;
pub const AMMO_9: ItemId = 20;
pub const SHELLS: ItemId = 21;
pub const AMMO_308: ItemId = 22;
// materials (no use yet)
pub const WOOD: ItemId = 23;
pub const NAILS: ItemId = 24;
pub const CLOTH: ItemId = 25;
pub const SCRAP: ItemId = 26;
pub const DIRTY_CLOTHES: ItemId = 27;
pub const MOSIN: ItemId = 28;
pub const GARAND: ItemId = 29;
pub const WINCHESTER: ItemId = 30;
pub const BREAD: ItemId = 31;
pub const CHEESE: ItemId = 32;
pub const PEAR: ItemId = 33;
pub const JAM: ItemId = 34;
pub const BERRIES: ItemId = 35;
pub const MUSHROOMS: ItemId = 36;
pub const TWINE: ItemId = 37;
pub const TAPE: ItemId = 38;
pub const BATTERIES: ItemId = 39;
pub const SOAP: ItemId = 40;
// wearable backpacks, hats and clothing
pub const DAYPACK: ItemId = 41;
pub const FIELD_PACK: ItemId = 42;
pub const HIKING_PACK: ItemId = 43;
pub const TACTICAL_PACK: ItemId = 44;
pub const CAP: ItemId = 45;
pub const BEANIE: ItemId = 46;
pub const BOONIE: ItemId = 47;
pub const JACKET: ItemId = 48;
pub const HOODIE: ItemId = 49;
pub const VEST: ItemId = 50;
pub const CARGO_PANTS: ItemId = 51;
pub const SMG: ItemId = 52;
pub const FIRE_BOTTLE: ItemId = 53; // worldlib survive_fire.rs
pub const TEE: ItemId = 54;
pub const JEANS: ItemId = 55;
pub const NAIL_BAT: ItemId = 56; // crafted: survival::craft
pub const SPEAR: ItemId = 57;
pub const JAM_BREAD: ItemId = 58;
pub const CHEESE_BREAD: ItemId = 59;
pub const AK: ItemId = 60; // the ids from here to 79: docs/design/arms.md
pub const CARBINE: ItemId = 61;
pub const REVOLVER: ItemId = 62;
pub const SAWN_OFF: ItemId = 63;
pub const CROSSBOW: ItemId = 64;
pub const MACHETE: ItemId = 65;
pub const FIRE_AXE: ItemId = 66;
pub const CROWBAR: ItemId = 67;
pub const SLEDGE: ItemId = 68;
pub const AMMO_762: ItemId = 69;
pub const AMMO_556: ItemId = 70;
pub const AMMO_44: ItemId = 71;
pub const BOLTS: ItemId = 72;
pub const SUPPRESSOR: ItemId = 73; // what is fitted to a gun
pub const MUFFLER: ItemId = 74;
pub const RED_DOT: ItemId = 75;
pub const SCOPE: ItemId = 76;
pub const FOREGRIP: ItemId = 77;
pub const BIPOD: ItemId = 78;
pub const BIG_MAGAZINE: ItemId = 79;
// what water is carried in, when it is not a full bottle (WATER)
pub const EMPTY_BOTTLE: ItemId = 80;
pub const CANTEEN: ItemId = 81; // two drinks,
pub const HALF_CANTEEN: ItemId = 82; // one,
pub const EMPTY_CANTEEN: ItemId = 83; // none
pub const GRENADE: ItemId = 84; // the ids from here to 87 go up: survival::blast
pub const PIPE_BOMB: ItemId = 85;
pub const CHARGE: ItemId = 86;
pub const GAS_BOTTLE: ItemId = 87;
// worn on the head, as the dead have them (worldlib's planar.rs, GEAR)
pub const HELMET: ItemId = 88;
pub const BANDANA: ItemId = 89;
pub const SUNGLASSES: ItemId = 90;
pub const RAW_MEAT: ItemId = 91;
pub const COOKED_MEAT: ItemId = 92;
pub const PELT: ItemId = 93;
pub const COUNT: usize = 94;

// What is left in the hand when one of these is drunk or used up; None: nothing.
pub fn leaves(id: ItemId) -> Option<ItemId> {
    match id {
        WATER => Some(EMPTY_BOTTLE),
        CANTEEN => Some(HALF_CANTEEN),
        HALF_CANTEEN => Some(EMPTY_CANTEEN),
        _ => None,
    }
}

// What it is with one drink more in it; None: it takes none.
pub fn filled(id: ItemId) -> Option<ItemId> {
    match id {
        EMPTY_BOTTLE => Some(WATER),
        EMPTY_CANTEEN => Some(HALF_CANTEEN),
        HALF_CANTEEN => Some(CANTEEN),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Food,
    Drink,
    Heal,
    Weapon,
    Ammo,
    Material,
    Gear,
    Part, // fitted to a gun
}

#[derive(Clone, Copy)]
pub struct ItemDef {
    pub name: &'static str, // as shown, and as the console's `give` takes it (in any case, spaces as underscores)
    pub kind: Kind,
    pub stack: u16,         // the most in one stack (gamerules_rs::things::stack)
    pub pickup: u16,        // how many one piece of loot is (15 rounds, one can)
    pub food: f64,          // added to food and water (may be negative: chips are dry)
    pub water: f64,
    pub heal: f64,          // health given back
    pub stops_bleeding: bool,
    pub weapon: u8,         // weapon::* for a weapon; weapon::FISTS for everything else
}

fn row(name: &'static str, kind: Kind, pickup: u16, food: f64, water: f64, heal: f64, stops_bleeding: bool, weapon: u8) -> ItemDef {
    ItemDef { name: name, kind: kind, stack: 1, pickup: pickup, food: food, water: water, heal: heal, stops_bleeding: stops_bleeding, weapon: weapon }
}

// What an item is. `id` is one of the constants above (anything else: dirty clothes).
pub fn def(id: ItemId) -> ItemDef {
    let mut d = table(id);
    d.stack = things::stack(if (id as usize) < COUNT { id } else { DIRTY_CLOTHES });
    d
}

fn table(id: ItemId) -> ItemDef {
    match id {
        BEANS => row("Canned beans", Kind::Food, 1, 35.0, 0.0, 0.0, false, weapon::FISTS),
        SOUP => row("Canned soup", Kind::Food, 1, 25.0, 10.0, 0.0, false, weapon::FISTS),
        RATION_BAR => row("Ration bar", Kind::Food, 1, 30.0, -3.0, 0.0, false, weapon::FISTS),
        CHIPS => row("Chips", Kind::Food, 1, 15.0, -8.0, 0.0, false, weapon::FISTS),
        CHOCOLATE => row("Chocolate bar", Kind::Food, 1, 18.0, -3.0, 0.0, false, weapon::FISTS),
        CRACKERS => row("Crackers", Kind::Food, 1, 15.0, -6.0, 0.0, false, weapon::FISTS),
        APPLE => row("Apple", Kind::Food, 1, 10.0, 8.0, 0.0, false, weapon::FISTS),
        PEANUT_BUTTER => row("Peanut butter", Kind::Food, 1, 30.0, -8.0, 0.0, false, weapon::FISTS),
        SODA => row("Soda can", Kind::Food, 1, 3.0, 25.0, 0.0, false, weapon::FISTS),
        CEREAL => row("Cereal box", Kind::Food, 1, 22.0, -5.0, 0.0, false, weapon::FISTS),
        MRE => row("MRE", Kind::Food, 1, 60.0, -5.0, 0.0, false, weapon::FISTS),
        WATER => row("Water bottle", Kind::Drink, 1, 0.0, 40.0, 0.0, false, weapon::FISTS),
        BANDAGE => row("Bandage", Kind::Heal, 3, 0.0, 0.0, 15.0, true, weapon::FISTS),
        MEDKIT => row("Medkit", Kind::Heal, 1, 0.0, 0.0, 60.0, true, weapon::FISTS),
        BAT => row("Baseball bat", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::BAT),
        KNIFE => row("Knife", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::KNIFE),
        HATCHET => row("Hatchet", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::HATCHET),
        NAIL_BAT => row("Nail bat", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::NAIL_BAT),
        SPEAR => row("Wooden spear", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::SPEAR),
        PISTOL => row("Pistol", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::PISTOL),
        SHOTGUN => row("Shotgun", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::SHOTGUN),
        RIFLE => row("Hunting rifle", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::RIFLE),
        MOSIN => row("Mosin-Nagant", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::MOSIN),
        GARAND => row("M1 Garand", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::GARAND),
        WINCHESTER => row("Winchester", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::WINCHESTER),
        SMG => row("Submachine gun", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::SMG),
        FIRE_BOTTLE => row("Fire bottle", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        AMMO_9 => row("9mm rounds", Kind::Ammo, 15, 0.0, 0.0, 0.0, false, weapon::FISTS),
        SHELLS => row("Shotgun shells", Kind::Ammo, 8, 0.0, 0.0, 0.0, false, weapon::FISTS),
        AMMO_308 => row(".308 rounds", Kind::Ammo, 5, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BREAD => row("Bread loaf", Kind::Food, 1, 24.0, -4.0, 0.0, false, weapon::FISTS),
        CHEESE => row("Cheese wedge", Kind::Food, 1, 26.0, -3.0, 0.0, false, weapon::FISTS),
        PEAR => row("Pear", Kind::Food, 1, 12.0, 9.0, 0.0, false, weapon::FISTS),
        JAM => row("Strawberry jam", Kind::Food, 1, 22.0, 3.0, 0.0, false, weapon::FISTS),
        BERRIES => row("Wild berries", Kind::Food, 1, 9.0, 6.0, 0.0, false, weapon::FISTS),
        MUSHROOMS => row("Field mushrooms", Kind::Food, 1, 12.0, 2.0, 0.0, false, weapon::FISTS),
        JAM_BREAD => row("Jam bread", Kind::Food, 1, 48.0, 2.0, 0.0, false, weapon::FISTS),
        CHEESE_BREAD => row("Cheese bread", Kind::Food, 1, 52.0, -2.0, 0.0, false, weapon::FISTS),
        TWINE => row("Twine", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        TAPE => row("Duct tape", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BATTERIES => row("Batteries", Kind::Material, 2, 0.0, 0.0, 0.0, false, weapon::FISTS),
        SOAP => row("Soap", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        WOOD => row("Wood", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        NAILS => row("Nails", Kind::Material, 10, 0.0, 0.0, 0.0, false, weapon::FISTS),
        CLOTH => row("Cloth", Kind::Material, 2, 0.0, 0.0, 0.0, false, weapon::FISTS),
        SCRAP => row("Scrap metal", Kind::Material, 2, 0.0, 0.0, 0.0, false, weapon::FISTS),
        DAYPACK => row("Daypack", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        FIELD_PACK => row("Field pack", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        HIKING_PACK => row("Hiking pack", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        TACTICAL_PACK => row("Tactical pack", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        CAP => row("Cap", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BEANIE => row("Beanie", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BOONIE => row("Boonie hat", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        JACKET => row("Jacket", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        HOODIE => row("Hoodie", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        VEST => row("Vest", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        CARGO_PANTS => row("Cargo pants", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        TEE => row("T-shirt", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        JEANS => row("Jeans", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        AK => row("AK-47", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::AK),
        CARBINE => row("Service rifle", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::CARBINE),
        REVOLVER => row("Revolver", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::REVOLVER),
        SAWN_OFF => row("Sawn-off shotgun", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::SAWN_OFF),
        CROSSBOW => row("Crossbow", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::CROSSBOW),
        MACHETE => row("Machete", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::MACHETE),
        FIRE_AXE => row("Fire axe", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::FIRE_AXE),
        CROWBAR => row("Crowbar", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::CROWBAR),
        SLEDGE => row("Sledgehammer", Kind::Weapon, 1, 0.0, 0.0, 0.0, false, weapon::SLEDGE),
        AMMO_762 => row("7.62mm rounds", Kind::Ammo, 15, 0.0, 0.0, 0.0, false, weapon::FISTS),
        AMMO_556 => row("5.56mm rounds", Kind::Ammo, 15, 0.0, 0.0, 0.0, false, weapon::FISTS),
        AMMO_44 => row(".44 rounds", Kind::Ammo, 6, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BOLTS => row("Crossbow bolts", Kind::Ammo, 3, 0.0, 0.0, 0.0, false, weapon::FISTS),
        SUPPRESSOR => row("Suppressor", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        MUFFLER => row("Scrap suppressor", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        RED_DOT => row("Red dot sight", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        SCOPE => row("Rifle scope", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        FOREGRIP => row("Foregrip", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BIPOD => row("Bipod", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BIG_MAGAZINE => row("Extended magazine", Kind::Part, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        EMPTY_BOTTLE => row("Empty bottle", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        CANTEEN => row("Canteen", Kind::Drink, 1, 0.0, 40.0, 0.0, false, weapon::FISTS),
        HALF_CANTEEN => row("Half canteen", Kind::Drink, 1, 0.0, 40.0, 0.0, false, weapon::FISTS),
        EMPTY_CANTEEN => row("Empty canteen", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        GRENADE => row("Grenade", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        PIPE_BOMB => row("Pipe bomb", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        CHARGE => row("Demolition charge", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        GAS_BOTTLE => row("Gas bottle", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        HELMET => row("Helmet", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        BANDANA => row("Bandana", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        SUNGLASSES => row("Sunglasses", Kind::Gear, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        RAW_MEAT => row("Raw meat", Kind::Food, 1, 10.0, -5.0, 0.0, false, weapon::FISTS),
        COOKED_MEAT => row("Cooked meat", Kind::Food, 1, 48.0, -2.0, 10.0, false, weapon::FISTS),
        PELT => row("Animal pelt", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
        _ => row("Dirty clothes", Kind::Material, 1, 0.0, 0.0, 0.0, false, weapon::FISTS),
    }
}

fn lower(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = if c >= 'A' && c <= 'Z' { ((c as u8) + 32) as char } else { c };
        out.push(if c == '_' { ' ' } else { c });
    }
    out
}

// The short word for each item, in the order of the ids.
pub const WORDS: [&str; COUNT] = ["beans", "soup", "ration_bar", "chips", "chocolate", "crackers", "apple", "peanut_butter", "soda", "cereal", "mre", "water", "bandage", "medkit", "bat", "knife", "hatchet", "pistol", "shotgun", "rifle", "ammo9", "shells", "ammo308", "wood", "nails", "cloth", "scrap", "dirty_clothes", "mosin", "garand", "winchester", "bread", "cheese", "pear", "jam", "berries", "mushrooms", "twine", "tape", "batteries", "soap", "daypack", "field_pack", "hiking_pack", "tactical_pack", "cap", "beanie", "boonie", "jacket", "hoodie", "vest", "cargo_pants", "smg", "fire_bottle", "tee", "jeans", "nail_bat", "spear", "jam_bread", "cheese_bread", "ak", "carbine", "revolver", "sawn_off", "crossbow", "machete", "fire_axe", "crowbar", "sledgehammer", "ammo762", "ammo556", "ammo44", "bolts", "suppressor", "muffler", "red_dot", "scope", "foregrip", "bipod", "big_magazine", "empty_bottle", "canteen", "half_canteen", "empty_canteen", "grenade", "pipe_bomb", "charge", "gas_bottle", "helmet", "bandana", "sunglasses", "raw_meat", "cooked_meat", "pelt"];

// The item of a short word, of a name or of a number: case does not matter and `_` stands for a space ("water", "canned_beans",
// "9mm_rounds", "17").
pub fn find(word: &str) -> Option<ItemId> {
    let want = lower(word);
    for i in 0..COUNT {
        if lower(WORDS[i]) == want || lower(def(i as ItemId).name) == want {
            return Some(i as ItemId);
        }
    }
    match word.parse::<usize>() {
        Ok(n) => {
            if n < COUNT {
                Some(n as ItemId)
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

// The contexts of foods.js `where`: general (kitchens, houses, anywhere), shop (packaged food) and zombie (what a body carries).
pub const CTX_GENERAL: u8 = 0;
pub const CTX_SHOP: u8 = 1;
pub const CTX_ZOMBIE: u8 = 2;

// The foods of the first playable, in the order of foods.js (a food with weight 0 in every context is left out: raw meat, cooked
// dishes, vegetables, MRE). The weights are foods.js `where` for each context.
const FOOD_ORDER: [ItemId; 10] = [BEANS, SOUP, RATION_BAR, CHIPS, CHOCOLATE, CRACKERS, APPLE, PEANUT_BUTTER, SODA, CEREAL];
const GENERAL_WEIGHTS: [u32; 10] = [5, 4, 3, 4, 3, 3, 3, 3, 3, 3];
const SHOP_WEIGHTS: [u32; 10] = [5, 4, 3, 5, 4, 3, 0, 3, 4, 3];
const ZOMBIE_WEIGHTS: [u32; 10] = [0, 0, 5, 0, 4, 0, 0, 0, 0, 0];

// Which food a piece of food loot is for `context` (CTX_*), by the weights of foods.js resolveFood: `roll` in [0, 1) picks a row
// by its share of the total weight (the rows in order; a roll past them all gives the last row).
pub fn food_in(context: u8, roll: f64) -> ItemId {
    let w = if context == CTX_SHOP {
        SHOP_WEIGHTS
    } else if context == CTX_ZOMBIE {
        ZOMBIE_WEIGHTS
    } else {
        GENERAL_WEIGHTS
    };
    let mut total = 0u32;
    for i in 0..10 {
        total += w[i];
    }
    let mut left = roll * (total as f64);
    let mut last = BEANS;
    for i in 0..10 {
        if w[i] == 0 {
            continue;
        }
        left -= w[i] as f64;
        last = FOOD_ORDER[i];
        if left < 0.0 {
            return FOOD_ORDER[i];
        }
    }
    last
}

// Which food a piece of "food" loot is (foods.js resolveFood; `shop`: its shop weights, else the general ones). `roll` in [0, 1).
pub fn random_food(shop: bool, roll: f64) -> ItemId {
    food_in(if shop { CTX_SHOP } else { CTX_GENERAL }, roll)
}
