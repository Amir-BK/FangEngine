// `survivalcheck clothes`: how often each garment is found, and how many houses a player searches until the first of each sort.
// Not a check: it passes nothing and fails nothing. The houses are those of the census (loot.rs), rolled with several games' seeds;
// the rooms of the places are rolled over a fixed list of furniture, so that a place need not be walked to.

use survival::item::{self, ItemId, Kind};
use survival::loot::{self, Rolled};
use worldlib::housewalk::PlanSlot;
use worldlib::survive_loot::{house_seed, roll_for, things_in};

use crate::harness::{frame, input, new_game};
use crate::loot::town_houses;

const HOUSES: usize = 300;
const GAMES: u32 = 12;
const STARTS: usize = 10; // walks start at so many houses of each game
const ROOMS: u32 = 4000; // rolls of a place's room

pub const GARMENTS: [ItemId; 14] = [item::TEE, item::JEANS, item::CARGO_PANTS, item::HOODIE, item::JACKET, item::VEST, item::CAP, item::BEANIE, item::BOONIE, item::DAYPACK, item::FIELD_PACK, item::HIKING_PACK, item::TACTICAL_PACK, item::DIRTY_CLOTHES];

// The sorts a walk waits for, in the order of the climb. A T-shirt, jeans and hats add no room to what one starts with.
pub const SORTS: [(&str, &[ItemId]); 6] = [
    ("any more room", &[item::CARGO_PANTS, item::HOODIE, item::JACKET, item::VEST, item::DAYPACK, item::FIELD_PACK, item::HIKING_PACK, item::TACTICAL_PACK]),
    ("top with pockets", &[item::HOODIE, item::JACKET]),
    ("cargo pants", &[item::CARGO_PANTS]),
    ("pack", &[item::DAYPACK, item::FIELD_PACK, item::HIKING_PACK, item::TACTICAL_PACK]),
    ("vest", &[item::VEST]),
    ("large pack", &[item::HIKING_PACK, item::TACTICAL_PACK]),
];

const HOME_ROOMS: [&str; 5] = ["hall", "living room", "kitchen", "bedroom", "bathroom"];

fn place_name(kind: u8) -> &'static str {
    match kind {
        11 => "police station",
        12 => "school",
        13 => "fire station",
        14 => "power plant",
        15 => "nuclear plant",
        16 => "lab",
        17 => "prison",
        18 => "army base",
        19 => "watch tower",
        21 => "control tower",
        22 => "hangar",
        27 => "gatehouse",
        28 => "site store",
        30 => "shop floor",
        31 => "diner",
        32 => "station kiosk",
        34 => "barn",
        35 => "ski lodge hall",
        40 => "shop storeroom",
        41 => "shop office",
        42 => "diner kitchen",
        43 => "lavatory",
        44 => "station backroom",
        46 => "ski room",
        61 => "warehouse",
        62 => "fish hall",
        80 => "transmitter apparatus",
        81 => "transmitter generator",
        82 => "transmitter operator",
        83 => "transmitter store",
        66 => "ferry waiting room",
        85 => "harbour office lobby",
        86 => "harbour files",
        87 => "harbour chart room",
        88 => "harbour radio room",
        89 => "cold room",
        90 => "lighthouse store",
        91 => "lighthouse watchroom",
        92 => "lighthouse spares",
        93 => "lighthouse lantern",
        95 => "ship's hold",
        96 => "ship's cabin",
        97 => "wheelhouse",
        100 => "net shed",
        101 => "net shed bench",
        102 => "smokehouse",
        105 => "ferry ticket office",
        106 => "ferry kiosk store",
        107 => "ferry lavatory",
        _ => "",
    }
}

fn per_hundred(found: &[u32; item::COUNT], rooms: u32) -> String {
    let mut out = String::new();
    for id in GARMENTS.iter() {
        let n = found[*id as usize];
        if n > 0 {
            out.push_str(&format!(" {} {:.1},", item::def(*id).name, 100.0 * (n as f64) / (rooms.max(1) as f64)));
        }
    }
    out
}

pub fn asked() -> bool {
    if !std::env::args().any(|a| a == "clothes") {
        return false;
    }
    let mut g = new_game();
    for _i in 0..5 {
        frame(&mut g, &input(0, 0));
    }
    let specs = town_houses(&mut g, HOUSES);
    let mut slots: Vec<PlanSlot> = Vec::new();
    for s in specs.iter() {
        let mut slot = PlanSlot::new(&g.world.seed, s, 0, 0);
        while !slot.ready() {
            slot.furnish_next(&g.world.seed, s);
        }
        slots.push(slot);
    }
    let mut rooms = [0u32; 5];
    let mut in_rooms = [[0u32; item::COUNT]; 5];
    let mut all = [0u64; item::COUNT];
    let mut houses = 0u32;
    let mut until: Vec<Vec<usize>> = (0..SORTS.len()).map(|_| Vec::new()).collect();
    let mut rolled: Vec<Rolled> = Vec::new();
    let homes: Vec<usize> = (0..specs.len()).filter(|i| specs[*i].civic == 0).collect();
    println!("{} houses that may be walked into, {} of them homes; {} games", specs.len(), homes.len(), GAMES);
    for game in 0..GAMES {
        let mut has: Vec<[bool; 6]> = Vec::new();
        for h in homes.iter() {
            let s = specs[*h];
            let house = house_seed(game.wrapping_mul(0x9E3779B1) ^ 0x9a3e, &g.world, &s);
            let mut mine = [false; 6];
            houses += 1;
            for floor in 0..(s.storeys as usize) {
                for room in 0..slots[*h].plan.floors[floor].rooms.len() {
                    let kind = slots[*h].plan.floors[floor].rooms[room].kind;
                    things_in(s.civic, house, &slots[*h].pieces, floor, room, kind, &mut rolled);
                    if (kind as usize) < 5 {
                        rooms[kind as usize] += 1;
                    }
                    for r in rolled.iter() {
                        let id = r.stack.item;
                        all[id as usize] += 1;
                        if (kind as usize) < 5 {
                            in_rooms[kind as usize][id as usize] += 1;
                        }
                        for k in 0..SORTS.len() {
                            mine[k] = mine[k] || SORTS[k].1.contains(&id);
                        }
                    }
                }
            }
            has.push(mine);
        }
        let n = has.len();
        for start in 0..STARTS {
            let first = start * n / STARTS;
            for k in 0..SORTS.len() {
                let mut walked = 1;
                while walked < n && !has[(first + walked - 1) % n][k] {
                    walked += 1;
                }
                until[k].push(walked);
            }
        }
    }
    println!("rooms of homes, of 100 rooms so many hold:");
    for k in 0..5 {
        println!("  {:<12}{}", HOME_ROOMS[k], per_hundred(&in_rooms[k], rooms[k]));
    }
    println!("rooms of places, of 100 rooms so many hold:");
    let kinds: Vec<u8> = vec![loot::WARDROBE, loot::DRESSER, loot::DESK, loot::TABLE, loot::COUNTER, loot::NIGHTSTAND];
    for kind in 10..128u8 {
        let mut found = [0u32; item::COUNT];
        for n in 0..ROOMS {
            roll_for(n.wrapping_mul(0x9E3779B1) ^ 0x41ace, kind, &kinds, &mut rolled);
            for r in rolled.iter() {
                found[r.stack.item as usize] += 1;
            }
        }
        let said = per_hundred(&found, ROOMS);
        if !said.is_empty() {
            println!("  {:<22}{} (kind {})", place_name(kind), said, kind);
        }
    }
    println!("homes searched until the first (median, mean, 9 in 10):");
    for k in 0..SORTS.len() {
        let list = &mut until[k];
        list.sort();
        let mean = list.iter().sum::<usize>() as f64 / list.len().max(1) as f64;
        println!("  {:<18} {:>4} {:>7.1} {:>4}", SORTS[k].0, list[list.len() / 2], mean, list[list.len() * 9 / 10]);
    }
    let per = |n: u64| n as f64 / houses.max(1) as f64;
    let (mut food, mut weapons, mut rounds, mut clothes, mut total) = (0, 0, 0, 0, 0);
    for id in 0..item::COUNT {
        let i = id as ItemId;
        let k = item::def(i).kind;
        total += all[id];
        if k == Kind::Food || k == Kind::Drink {
            food += all[id];
        } else if k == Kind::Weapon {
            weapons += all[id];
        } else if i == item::AMMO_9 || i == item::SHELLS || i == item::AMMO_308 {
            rounds += all[id];
        } else if GARMENTS.contains(&i) && i != item::DIRTY_CLOTHES {
            clothes += all[id];
        }
    }
    let share = |n: u64| 100.0 * n as f64 / total.max(1) as f64;
    println!("things in a home: {:.3}", per(total));
    println!("  food and drink {:.3} ({:.1}%), weapons {:.3} ({:.1}%), rounds {:.3} ({:.1}%), garments {:.3} ({:.1}%)", per(food), share(food), per(weapons), share(weapons), per(rounds), share(rounds), per(clothes), share(clothes));
    true
}
