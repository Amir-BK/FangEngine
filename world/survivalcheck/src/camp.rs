// What is crafted to stand in the world (survival::camp, worldlib's survive_camp.rs): what each thing bears and gives back; where it is
// put; the crate, its window, and that nothing put in it is lost, however it ends; the barrel, that fills in the rain and not in snow or
// under a roof; what is solid, for the player and for zombies, who break it down; B, which takes a thing apart; that whatever is pressed
// nothing is lost or made; and all of it kept in the text of a base and from one life to the next.

use fang::batch::Batch;
use fang::host::{KEY_1, KEY_2, KEY_B, KEY_E, KEY_UP, KEY_RESTART};
use survival::bag::Stack;
use survival::camp;
use survival::craft::{self, Output, PROP_BARREL, PROP_CAMPFIRE, PROP_CRATE, PROP_SPIKES, PROP_WORKBENCH, PROP_WORK_LIGHT};
use survival::foe;
use survival::item::{self, ItemId};
use survival::mode::HARDCORE;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::weapon;
use worldgen::weather;
use worldlib::game::Game;
use worldlib::people;
use worldlib::skies::Skies;
use worldlib::survive::{Action, EventKind};
use worldlib::survive_craft::CraftProp;

use crate::fortify::openings;
use crate::harness::{frame, input, seen, survival, survival_mut, Check};

const USED: [ItemId; 7] = [item::WOOD, item::NAILS, item::CLOTH, item::TAPE, item::SCRAP, item::BATTERIES, item::TWINE];

fn start() -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = HARDCORE;
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    calm(&mut g, 0, 60);
    let s = survival_mut(&mut g);
    s.bag.clear();
    s.loot.ground.clear();
    s.bag.add(item::HIKING_PACK, 1);
    g
}

fn calm(g: &mut Game, keys: u64, frames: u32) {
    for _n in 0..frames {
        let s = survival_mut(g);
        s.needs = Needs::new();
        s.foes.list.clear();
        frame(g, &input(keys, 0));
    }
}

fn press(g: &mut Game, key: u64) {
    calm(g, key, 1);
    calm(g, 0, 2);
}

fn give(g: &mut Game, id: ItemId, n: u16) -> bool {
    survival_mut(g).bag.add(id, n) == n
}

// The first thing of a kind that stands.
fn prop(g: &Game, kind: u8) -> Option<CraftProp> {
    survival(g).craft.props.iter().find(|p| p.kind == kind).copied()
}

fn cargo(g: &Game) -> usize {
    survival(g).camp.stores.iter().map(|s| s.g.cargo.len()).sum()
}

fn water(g: &Game) -> f64 {
    survival(g).camp.stores.iter().map(|s| s.water).sum()
}

// A thing as if it had been built, so far ahead of the player.
fn set(g: &mut Game, kind: u8, ahead: f64) -> u32 {
    let yaw = g.ch.yaw;
    let (x, y) = (g.ch.x - (fang::math::sin(yaw) as f64) * ahead, g.ch.y - (fang::math::cos(yaw) as f64) * ahead);
    let z = g.world.stand(x, y, g.ch.z);
    let id = survival_mut(g).craft.put_prop(CraftProp { id: 0, kind: kind, x: x, y: y, z: z, yaw: yaw, age: 0.0, hp: camp::bears(kind), on: false });
    calm(g, 0, 2);
    id
}

// So many of a thing there are: in the bag, on the ground, in crates, brought to blueprints, and in what stands.
fn count(g: &Game, id: ItemId) -> u32 {
    let s = survival(g);
    let mut n = s.bag.count(id);
    for t in s.loot.ground.iter() {
        n += if t.stack.item == id { t.stack.count as u32 } else { 0 };
        n += t.cargo.iter().filter(|e| e.item == id).map(|e| e.count as u32).sum::<u32>();
    }
    for t in s.camp.stores.iter() {
        n += t.g.cargo.iter().filter(|e| e.item == id).map(|e| e.count as u32).sum::<u32>();
    }
    for b in s.craft.blueprints.iter() {
        let r = craft::def(b.recipe);
        for k in 0..r.part_count {
            n += if r.parts[k].item == id { b.filled[k] as u32 } else { 0 };
        }
    }
    for p in s.craft.props.iter() {
        if let Some(r) = camp::recipe_of(p.kind) {
            let r = craft::def(r);
            for k in 0..r.part_count {
                n += if r.parts[k].item == id { r.parts[k].count as u32 } else { 0 };
            }
        }
    }
    n
}

fn counts(g: &Game) -> Vec<u32> {
    USED.iter().map(|id| count(g, *id)).collect()
}

fn rules(c: &mut Check) {
    let mut good = true;
    for kind in 0..craft::PROPS {
        let r = match camp::recipe_of(kind) {
            Some(r) => craft::def(r),
            None => {
                good = false;
                continue;
            }
        };
        let all = camp::gives(kind, camp::bears(kind), 0.0);
        let same = (0..r.part_count).all(|k| all[k] == (r.parts[k].item, r.parts[k].count));
        good = good && r.out == Output::Prop(kind) && craft::prop_name(kind) == r.name && camp::bears(kind) > 0.0;
        good = good && (same || kind == PROP_CAMPFIRE);
        // broken or burnt it gives less, and nothing it was not made of but scrap of the same
        let worn = camp::gives(kind, camp::bears(kind) * 0.4, 1.0e6);
        for w in worn.iter() {
            let had = (0..r.part_count).filter(|k| r.parts[*k].item == w.0).map(|k| r.parts[k].count).sum::<u16>();
            if w.1 > had {
                println!("      kind {} gives {} of {}, made of {}", kind, w.1, item::def(w.0).name, had);
                good = false;
            }
        }
    }
    c.line(good, "each thing has its recipe, gives back all it cost while it is whole, and no more than that when it is not");
    let old: Vec<&str> = (0..13).map(|i| craft::def(i).key).collect();
    c.line(old[12] == "muffler" && craft::find("rain_barrel") == Some(13) && craft::find("storage_crate") == Some(14), "the recipes that were there keep their numbers, which are in kept bases");
    let full = camp::rained(0.0, 1.0, 1.0e6);
    let one = camp::rained(0.0, 1.0, camp::FILL_SECONDS);
    c.line(full == camp::BARREL_HOLDS && (one - 1.0).abs() < 1.0e-9 && camp::rained(3.0, 0.0, 100.0) == 3.0, &format!("a barrel holds {} drinks, and full rain brings one in {} s", full, camp::FILL_SECONDS));
}

// Each of them made with the keys.
fn making(c: &mut Check) {
    let mut out = String::new();
    let mut good = 0;
    for kind in 0..craft::PROPS {
        let mut g = start();
        let mut had = true;
        for id in USED {
            had = give(&mut g, id, if id == item::BATTERIES { 1 } else { 8 }) && had;
        }
        // (a lamp is made at a table)
        if kind == PROP_WORK_LIGHT {
            set(&mut g, PROP_WORKBENCH, 60.0);
        }
        let bench = survival(&g).craft.props.len();
        let before = counts(&g);
        let id = camp::recipe_of(kind).unwrap_or(0);
        survival_mut(&mut g).act(Action::CraftPlace(id));
        calm(&mut g, 0, 2);
        let planned = had && survival(&g).craft.blueprints.len() == 1 && counts(&g) == before && survival(&g).bag.count(item::WOOD) == 8;
        for _n in 0..4 {
            press(&mut g, KEY_E);
        }
        let mut heard = 0;
        for _n in 0..900 {
            calm(&mut g, KEY_E, 1);
            heard += seen(&g, EventKind::CraftTick);
            if prop(&g, kind).is_some() {
                break;
            }
        }
        calm(&mut g, 0, 2);
        let made = prop(&g, kind).is_some() && survival(&g).craft.blueprints.is_empty() && counts(&g) == before;
        // B held takes it apart again
        let mut down = 0;
        for _n in 0..150 {
            calm(&mut g, KEY_B, 1);
            down += seen(&g, EventKind::CraftRefund);
        }
        calm(&mut g, 0, 2);
        let after = counts(&g);
        let back = down == 1 && survival(&g).craft.props.len() == bench && if kind == PROP_CAMPFIRE { after[0] == before[0] - 1 } else { after == before && survival(&g).bag.count(item::WOOD) == 8 };
        if planned && made && heard > 1 && back {
            good += 1;
        } else {
            out.push_str(&format!(" {}: planned {} made {} heard {} back {}", craft::prop_name(kind), planned, made, heard, back));
        }
    }
    if out.len() > 0 {
        println!("     {}", out);
    }
    c.line(good == craft::PROPS as i32, "each is planned for nothing, made with E held, and taken down with B held for what it cost");
}

fn placing(c: &mut Check) {
    let mut g = start();
    set(&mut g, PROP_WORKBENCH, 60.0);
    let id = camp::recipe_of(PROP_CRATE).unwrap_or(0);
    let r = g.survival.as_mut().unwrap().craft_place(&g.world, id);
    let n = survival(&g).craft.blueprints.len();
    c.line(r.is_err() && n == 0, "a crate is not put on the workbench that is in its place");
    // turned about there is room, on the ground
    let mut g = start();
    let yaw = g.ch.yaw;
    set(&mut g, PROP_WORKBENCH, 60.0);
    g.ch.place(g.ch.x, g.ch.y, yaw + 3.1);
    g.boom = worldlib::character::Boom::new(yaw + 3.1);
    calm(&mut g, 0, 6);
    let r = g.survival.as_mut().unwrap().craft_place(&g.world, id);
    let b = survival(&g).craft.blueprints.first().copied();
    c.line(r.is_ok() && b.map_or(false, |b| (b.z - g.world.stand(b.x, b.y, g.ch.z)).abs() < 1.0), "with the bench behind one it goes on the ground");
    c.line(b.map_or(false, |b| (b.yaw - survival(&g).gaze).abs() < 0.01), "and it is turned as the player looks, not as the bench is");
    // full
    let mut g = start();
    for k in 0..(craft::MAX_PROPS + 5) {
        let (x, y) = (g.ch.x + 4000.0 + (k as f64) * 60.0, g.ch.y);
        survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: PROP_CRATE, x: x, y: y, z: 0.0, yaw: 0.0, age: 0.0, hp: 5.0, on: false });
    }
    let r = g.survival.as_mut().unwrap().craft_place(&g.world, id);
    c.line(survival(&g).craft.props.len() == craft::MAX_PROPS && r.is_err(), "where too much stands no more is planned, and nothing that stands goes for it");
    // under a roof
    let mut g = start();
    let (mut barrels, mut crates, mut spots) = (0, 0, 0);
    for p in openings(&g, false, 12) {
        // with one's back to the window
        let yaw = p.inside.2 + 3.1416;
        g.ch.place(p.inside.0, p.inside.1, yaw);
        g.ch.z = p.z;
        g.boom = worldlib::character::Boom::new(yaw);
        calm(&mut g, 0, 6);
        if !g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) {
            continue;
        }
        spots += 1;
        for (kind, n) in [(PROP_BARREL, &mut barrels), (PROP_CRATE, &mut crates)] {
            let id = camp::recipe_of(kind).unwrap_or(0);
            let r = g.survival.as_mut().unwrap().craft_place(&g.world, id);
            *n += r.is_ok() as i32;
            survival_mut(&mut g).craft.blueprints.clear();
        }
    }
    println!("      in houses, {} places: {} crates and {} barrels", spots, crates, barrels);
    c.line(spots > 0 && crates > 0 && barrels == 0, "a crate may stand in a house, a barrel may not");
}

// Before every ladder there is about the start, from a few steps off.
fn ladders(c: &mut Check) {
    let mut g = start();
    let (mut before, mut refused, mut beside) = (0, 0, 0);
    let mut holds = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            for n in 0..h.ladders.len() {
                holds.push(h.hold(n));
            }
        }
    }
    for hold in holds.iter() {
        // (54 units out, so that the nearest of the places tried is at the ladder's foot)
        let (x, y) = hold.at(0.0, 50.0);
        let yaw = fang::math::atan2(-(hold.x - x) as f32, -(hold.y - y) as f32);
        g.ch.place(x, y, yaw);
        g.ch.z = g.world.stand(x, y, hold.foot);
        g.boom = worldlib::character::Boom::new(yaw);
        calm(&mut g, 0, 6);
        let id = camp::recipe_of(PROP_CRATE).unwrap_or(0);
        let r = g.survival.as_mut().unwrap().craft_place(&g.world, id);
        before += 1;
        refused += r.is_err() as i32;
        for b in survival(&g).craft.blueprints.iter() {
            beside += ((b.x - hold.x).abs() + (b.y - hold.y).abs() > 25.0) as i32;
        }
        survival_mut(&mut g).craft.blueprints.clear();
    }
    println!("      before {} ladders: {} times refused, {} times put somewhere else", before, refused, beside);
    c.line(refused + beside == before, "nothing is put at the foot of a ladder");
}

// An open crate and a full pack on the ground beside it.
fn beside(c: &mut Check) {
    let mut g = start();
    give(&mut g, item::NAILS, 30);
    let _ = set(&mut g, PROP_CRATE, 60.0);
    let (x, y, z) = (survival(&g).player.x, survival(&g).player.y, survival(&g).player.z);
    let mut cargo_of: Vec<survival::bag::Entry> = Vec::new();
    let mut e = survival::bag::loose(item::BEANS, 2);
    e.place = survival::bag::INSIDE;
    cargo_of.push(e);
    let _ = survival_mut(&mut g).loot.lay(x, y, z, survival::bag::Stack { item: camp::CRATE_AS, count: 1 }, cargo_of);
    let before = counts(&g);
    // (looked at from above, a pack goes before the crate: so it is opened by the crate's own hand)
    let p = prop(&g, PROP_CRATE).unwrap();
    survival_mut(&mut g).camp_use(p);
    calm(&mut g, 0, 2);
    let both = survival(&g).crate_open().is_some() && survival(&g).lying(1).map_or(false, |t| t.cargo.len() == 1);
    let named = survival(&g).window_view(people::Outfit::default()).shown.iter().filter(|o| o.title.is_some()).count();
    let cell = |k: u8, x: u8| survival::bag::Cell { place: survival::bag::LYING + k, x: x, y: 0 };
    survival_mut(&mut g).act(Action::Move { from: cell(1, 0), to: cell(0, 0), turned: false, count: 2 });
    calm(&mut g, 0, 2);
    let moved = cargo(&g) == 1 && counts(&g) == before;
    c.line(both && named == 1 && moved, "a pack beside an open crate is shown with it, and things go from the pack into the crate");
}

fn crates(c: &mut Check) {
    let mut g = start();
    give(&mut g, item::NAILS, 30);
    give(&mut g, item::BEANS, 2);
    let id = set(&mut g, PROP_CRATE, 60.0);
    let words = survival(&g).use_prompt().unwrap_or_default();
    press(&mut g, KEY_E);
    let open = survival(&g).bag_open && survival(&g).crate_open().is_some();
    let view = survival(&g).window_view(people::Outfit::default()).shown.first().map_or(false, |o| o.title == Some("Storage crate"));
    c.line(id != 0 && words == "Open the crate (empty)" && open && view, "E opens the crate, and its window has its name");
    // everything into it
    let before = counts(&g);
    for what in [item::NAILS, item::BEANS, item::BEANS] {
        let from = survival(&g).bag.find(what);
        let store = survival(&g).lying(0).map(|g| g.cargo.len() as u8).unwrap_or(0);
        if let Some(from) = from {
            let n = survival(&g).thing_in(from).map_or(0, |e| e.count);
            let to = survival::bag::Cell { place: survival::bag::LYING, x: store * 2, y: 0 };
            survival_mut(&mut g).act(Action::Move { from: from, to: to, turned: false, count: n });
            calm(&mut g, 0, 1);
        }
    }
    let inside = cargo(&g);
    c.line(inside == 3 && counts(&g) == before && survival(&g).bag.count(item::NAILS) == 0, &format!("what is moved into it is in it, and not in the bag ({} things)", inside));
    survival_mut(&mut g).bag_open = false;
    calm(&mut g, 0, 2);
    let words = survival(&g).use_prompt().unwrap_or_default();
    let offered = survival(&g).camp_prompt().is_some();
    // it is not taken down with things in it
    calm(&mut g, KEY_B, 150);
    calm(&mut g, 0, 2);
    c.line(words == "Open the crate (3 inside)" && !offered && prop(&g, PROP_CRATE).is_some() && cargo(&g) == 3, "B is not offered, and does not take it down, while something is in it");
    // open, and walked away from
    press(&mut g, KEY_E);
    let open = survival(&g).crate_open().is_some();
    let (x, y, yaw) = (g.ch.x, g.ch.y, g.ch.yaw);
    g.ch.place(x + 400.0, y, yaw);
    calm(&mut g, 0, 3);
    let shut = survival(&g).crate_open().is_none() && survival(&g).loot.shown[0] == 0 && !survival(&g).bag_open;
    g.ch.place(x, y, yaw);
    calm(&mut g, 0, 3);
    c.line(open && shut && cargo(&g) == 3, "it closes when one walks away, with what is in it");
    // kept
    let text = g.kept();
    let mut h = start();
    let took = h.take_kept(&text);
    calm(&mut h, 0, 3);
    c.line(took == 1 && cargo(&h) == 3 && h.kept() == text && text.contains("in 30 0 0 0 Nails"), "a new game takes the crate from the text of the base, with what is in it, and keeps the same");
    survival_mut(&mut h).dead = true;
    calm(&mut h, KEY_RESTART, 1);
    calm(&mut h, 0, 100);
    c.line(!survival(&h).dead && prop(&h, PROP_CRATE).is_some() && cargo(&h) == 3 && h.kept() == text, "and so does the next life");
    let mut n = text.replace("in 30 0 0 0 Nails", "in 30 0 0 0 Nails\nin 30 0 0 0 Nails\nin 1 9 9 0 Beans\nin 1 0 0 0 Nothing\nwater 5");
    n.push_str("water 4\nprop 5 1 1 1 0 0 99 0\nin 1 0 0 0 Nails\nprop 4 1 1 1 0 0 8 0\nin 1 0 0 0 Nails\nwater nan\nwater 99\n");
    let mut h = start();
    let took = h.take_kept(&n);
    calm(&mut h, 0, 3);
    println!("      {} taken, {} things in crates, {} drinks", took, cargo(&h), water(&h));
    c.line(took == 2 && cargo(&h) == 3 && water(&h) == camp::BARREL_HOLDS, "what does not fit in it, or is no such thing, is passed over");
    // a pack that lies beside it is shown too, and things go from the one into the other
    beside(c);
    // all of it out again with E
    press(&mut g, KEY_E);
    press(&mut g, KEY_E);
    c.line(cargo(&g) == 0 && counts(&g) == before && survival(&g).bag.count(item::NAILS) == 30, "E in its window takes all of it");
    press(&mut g, KEY_E);
    c.line(!survival(&g).ui_open(), "and then shuts it, and the bag with it");
    calm(&mut g, KEY_B, 150);
    calm(&mut g, 0, 2);
    c.line(prop(&g, PROP_CRATE).is_none() && survival(&g).camp.stores.is_empty() && counts(&g) == before, "and empty it is taken down");
}

// A crate that is struck, by the player and by a walker behind it.
fn breaking(c: &mut Check) {
    let mut g = start();
    let bench = set(&mut g, PROP_WORKBENCH, 60.0);
    let r = g.survival.as_mut().unwrap().craft_place(&g.world, camp::recipe_of(PROP_WORK_LIGHT).unwrap_or(0));
    let (up, floor) = (survival(&g).craft.blueprints.first().map_or(0.0, |b| b.z), prop(&g, PROP_WORKBENCH).map_or(0.0, |p| p.z));
    for _n in 0..60 {
        g.survival.as_mut().unwrap().camp_hack(&mut g.world, bench, weapon::HATCHET, [0.0; 3], (0.0, 1.0));
    }
    let z = survival(&g).craft.blueprints.first().map_or(-1.0, |b| b.z);
    c.line(r.is_ok() && up > floor + 20.0 && z == floor && survival(&g).craft.props.is_empty(), "what is on a bench that breaks is on the ground");
    let mut g = start();
    give(&mut g, item::HATCHET, 1);
    let id = set(&mut g, PROP_CRATE, 46.0);
    if let Some(k) = survival(&g).camp.store_of(id) {
        survival_mut(&mut g).camp.stores[k].g.cargo.push(survival::bag::Entry { item: item::NAILS, count: 25, place: survival::bag::INSIDE, x: 0, y: 0, turned: false });
        survival_mut(&mut g).camp.stores[k].g.cargo.push(survival::bag::Entry { item: item::BEANS, count: 1, place: survival::bag::INSIDE, x: 1, y: 0, turned: false });
    }
    let blow = survival::breaking::blow(weapon::HATCHET, camp::stuff(PROP_CRATE).0, 1.0);
    let at = prop(&g, PROP_CRATE).map(|p| [p.x, p.y, p.z + 14.0]).unwrap_or([0.0; 3]);
    let mut n = 0;
    while prop(&g, PROP_CRATE).is_some() && n < 100 {
        g.survival.as_mut().unwrap().camp_hack(&mut g.world, id, weapon::HATCHET, at, (0.0, 1.0));
        n += 1;
    }
    let lies = |g: &Game, id: ItemId| survival(g).loot.ground.iter().filter(|t| t.stack.item == id).map(|t| t.stack.count).sum::<u16>();
    c.line(blow > 0.0 && n < 100 && lies(&g, item::NAILS) >= 25 && lies(&g, item::BEANS) == 1 && lies(&g, item::WOOD) <= 3 && survival(&g).camp.stores.is_empty(), &format!("{} blows of a hatchet break it, and what was in it lies there", n));
    calm(&mut g, 0, 2);
    c.line(g.world.blocks.camp.is_empty(), "then nothing is in the way");
    // swung at with the button, too
    let mut g = start();
    give(&mut g, item::HATCHET, 1);
    let _ = set(&mut g, PROP_CRATE, 46.0);
    let full = camp::bears(PROP_CRATE);
    for n in 0..240 {
        survival_mut(&mut g).needs = Needs::new();
        let mut i = input(0, 0);
        i.buttons = if n % 60 < 4 { fang::host::BUTTON_LEFT } else { 0 };
        frame(&mut g, &i);
    }
    let left = prop(&g, PROP_CRATE).map_or(0.0, |p| p.hp);
    c.line(left < full, &format!("a swing at it wears it ({:.1} of {} left)", left, full));

    // a walker the crate keeps from the player, in a gap that it fills: a wall of them
    let mut g = start();
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    for k in 0..8 {
        let a = (k as f64) * std::f64::consts::PI / 4.0;
        let r = 46.0;
        survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: PROP_CRATE, x: x + a.cos() * r, y: y + a.sin() * r, z: z, yaw: (-a + std::f64::consts::FRAC_PI_2) as f32, age: 0.0, hp: full, on: false });
    }
    calm(&mut g, 0, 2);
    survival_mut(&mut g).foes.spawn(foe::WALKER, x + 150.0, y, z, 0.0, Mind::Hunt, false);
    let (mut t, mut near) = (0.0, 1.0e9f64);
    while survival(&g).craft.props.len() == 8 && t < 200.0 {
        survival_mut(&mut g).needs = Needs::new();
        frame(&mut g, &input(0, 0));
        t += 1.0 / 60.0;
        for w in survival(&g).foes.list.iter() {
            near = near.min(((w.x - x) * (w.x - x) + (w.y - y) * (w.y - y)).sqrt());
        }
    }
    println!("      a walker breaks a crate down in {:.1} s, no nearer than {:.0} until then", t, near);
    c.line(t > 8.0 && t < 120.0 && near > 50.0, "a ring of crates keeps a walker out until it has broken one down");
}

fn solid(c: &mut Check) {
    for (kind, stops) in [(PROP_CRATE, true), (PROP_BARREL, true), (PROP_WORKBENCH, true), (PROP_CAMPFIRE, false), (PROP_WORK_LIGHT, false), (PROP_SPIKES, false)] {
        let mut g = start();
        let _ = set(&mut g, kind, 60.0);
        let (x, y, yaw) = (g.ch.x, g.ch.y, g.ch.yaw);
        calm(&mut g, KEY_UP, 90);
        let went = -(g.ch.x - x) * (fang::math::sin(yaw) as f64) - (g.ch.y - y) * (fang::math::cos(yaw) as f64);
        c.line((went < 60.0) == stops, &format!("{}: {} ({:.0} units on)", craft::prop_name(kind), if stops { "nobody walks through it" } else { "one walks over it" }, went));
    }
}

// One who has been in a shared world from its start, with a clock that runs a little fast, and one who comes in later have the same weather.
fn everybodys_weather(c: &mut Check) {
    let g = start();
    let seed = g.world.seed;
    let mut old = Skies::new(&seed);
    let (mut wettest, mut apart, mut behind, mut late) = (0.0f64, 0.0f64, 0.0f64, None);
    let mut t = 0.0;
    while t < 7200.0 {
        t += 0.05;
        old.keep_to(t);
        old.step(0.0505, 0.0, 0.0);
        behind = behind.max((old.time - t).abs());
        if t > 1000.0 {
            let new = late.get_or_insert_with(|| Skies::at(&seed, 0.0));
            new.keep_to(t);
            new.step(0.05, 0.0, 0.0);
            wettest = wettest.max(old.wet);
            apart = apart.max((new.rain - old.rain).abs()).max((new.wet - old.wet).abs()).max((new.cover - old.cover).abs());
        }
    }
    println!("      two hours: the ground gets {:.2} wet, the two are {:.3} apart at most, the clock {:.2} s off", wettest, apart, behind);
    c.line(wettest > 0.9 && apart < 0.05 && behind < 0.5, "everybody in a shared world has the same weather, whenever they came");
}

fn barrel(c: &mut Check) {
    let mut g = start();
    let _ = set(&mut g, PROP_BARREL, 60.0);
    let sky = |g: &mut Game, held: u8| {
        let mut k = Skies::new(&g.world.seed);
        k.held = Some(held);
        g.skies = Some(k);
    };
    sky(&mut g, weather::SNOW);
    calm(&mut g, 0, 1800);
    let snow = water(&g);
    sky(&mut g, weather::RAIN);
    calm(&mut g, 0, 60 * 120);
    let rain = water(&g);
    g.skies = None;
    calm(&mut g, 0, 60);
    let after = water(&g);
    println!("      after half a minute of snow {:.2}, after two minutes of rain {:.2}", snow, rain);
    c.line(snow == 0.0 && rain >= 1.0 && after == rain, "a barrel fills in the rain, not in snow, and keeps what is in it");
    let words = survival(&g).use_prompt().unwrap_or_default();
    survival_mut(&mut g).needs.water = 30.0;
    frame(&mut g, &input(KEY_E, 0));
    frame(&mut g, &input(0, 0));
    let drank = survival(&g).needs.water;
    c.line(words.starts_with("Drink rain water") && drank > 30.0 + camp::DRINK - 1.0 && (water(&g) - (rain - 1.0)).abs() < 1.0e-9, &format!("E drinks one of it ({:.0} water from 30)", drank));
    // not when there is none, nor without thirst
    let mut n = water(&g);
    survival_mut(&mut g).needs.water = survival::needs::MAX;
    survival_mut(&mut g).needs.food = survival::needs::MAX;
    frame(&mut g, &input(KEY_E, 0));
    frame(&mut g, &input(0, 0));
    c.line(water(&g) == n, "one who is not thirsty leaves it");
    if let Some(s) = survival_mut(&mut g).camp.stores.first_mut() {
        s.water = 0.6;
    }
    n = 0.6;
    survival_mut(&mut g).needs.water = 30.0;
    frame(&mut g, &input(KEY_E, 0));
    c.line(water(&g) == n && survival(&g).needs.water <= 30.0, "less than a drink is not drunk");
    if let Some(s) = survival_mut(&mut g).camp.stores.first_mut() {
        s.water = 4.3;
    }
    let text = g.kept();
    let mut h = start();
    h.take_kept(&text);
    calm(&mut h, 0, 2);
    c.line(water(&h) == 4.25 && h.kept() == text, "its water is kept");
}

fn lights(c: &mut Check) {
    let mut g = start();
    let id = set(&mut g, PROP_WORK_LIGHT, 50.0);
    for p in survival_mut(&mut g).craft.props.iter_mut() {
        p.age = craft::LIGHT_SECONDS;
    }
    calm(&mut g, 0, 2);
    press(&mut g, KEY_E);
    let dark = prop(&g, PROP_WORK_LIGHT).map_or(false, |p| !p.on);
    give(&mut g, item::BATTERIES, 1);
    press(&mut g, KEY_E);
    c.line(id != 0 && dark && prop(&g, PROP_WORK_LIGHT).map_or(false, |p| p.on && p.age < 1.0) && survival(&g).bag.count(item::BATTERIES) == 0, "a lamp that is flat takes new batteries");
    // a fire by night
    let mut called = [0, 0];
    for night in 0..2 {
        let mut g = start();
        let _ = set(&mut g, PROP_CAMPFIRE, 50.0);
        // (far from the player, who would be seen)
        for p in survival_mut(&mut g).craft.props.iter_mut() {
            p.on = true;
            p.x += 900.0;
        }
        let at = survival(&g).craft.props[0];
        survival_mut(&mut g).clock.hour = if night == 1 { 23.0 } else { 12.0 };
        let id = survival_mut(&mut g).foes.spawn(foe::WALKER, at.x + 700.0, at.y, at.z, -1.5708, Mind::Idle, false);
        for _n in 0..(60 * 22) {
            survival_mut(&mut g).needs = Needs::new();
            frame(&mut g, &input(0, 0));
            called[night] += survival(&g).foes.list.iter().any(|w| w.id == id && w.mind == Mind::Investigate) as i32;
        }
    }
    println!("      a walker 700 units from a fire comes to look in {} steps of 1320 by day, {} by night", called[0], called[1]);
    c.line(called[0] == 0 && called[1] > 60, "a fire draws a walker by night, and by day it does not");
}

// Anything done in any order.
fn muddle(c: &mut Check) {
    let mut g = start();
    for (id, n) in [(item::WOOD, 12), (item::NAILS, 24), (item::CLOTH, 4), (item::TAPE, 3), (item::SCRAP, 3)] {
        give(&mut g, id, n);
    }
    set(&mut g, PROP_CRATE, 60.0);
    let before = counts(&g);
    let mut seed = 5u32;
    let mut next = |n: u32| -> u32 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 12) % n
    };
    let (first, mut back) = (g.ch.yaw, false);
    let (mut wrong, mut stood, mut held, mut moved) = (0, 0, 0, 0);
    for _round in 0..900 {
        match next(9) {
            8 if next(3) == 0 => {
                if let Some(b) = survival(&g).craft.blueprints.first().map(|b| b.id) {
                    survival_mut(&mut g).craft_refund(b);
                }
            }
            0 => {
                let kind = [PROP_CRATE, PROP_BARREL, PROP_CRATE, PROP_WORKBENCH, PROP_SPIKES][next(5) as usize];
                survival_mut(&mut g).act(Action::CraftPlace(camp::recipe_of(kind).unwrap_or(0)));
                calm(&mut g, 0, 1);
            }
            1 | 2 | 3 => {
                let n = [2, 20, 220][next(3) as usize];
                calm(&mut g, KEY_E, n);
            }
            4 if next(3) == 0 => {
                survival_mut(&mut g).bag_open = false;
                calm(&mut g, KEY_B, 120);
            }
            5 => {
                back = !back;
                let yaw = first + if back { 1.6 } else { 0.0 };
                let (x, y) = (g.ch.x, g.ch.y);
                g.ch.place(x, y, yaw);
                g.boom = worldlib::character::Boom::new(yaw);
                calm(&mut g, 0, 3);
            }
            _ => {
                // a thing from the bag into the crate, if one is open
                if survival(&g).crate_open().is_none() {
                    press(&mut g, KEY_E);
                }
                let what = USED[next(5) as usize];
                let from = survival(&g).bag.find(what);
                if let (Some(from), Some(_)) = (from, survival(&g).crate_open()) {
                    let to = survival::bag::Cell { place: survival::bag::LYING, x: next(6) as u8, y: next(8) as u8 };
                    let n = 1 + next(4) as u16;
                    moved += 1;
                    survival_mut(&mut g).act(Action::Move { from: from, to: to, turned: false, count: n });
                }
                calm(&mut g, 0, 1);
            }
        }
        calm(&mut g, 0, 2);
        stood = stood.max(survival(&g).craft.props.len());
        held = held.max(cargo(&g));
        if counts(&g) != before {
            if wrong == 0 {
                println!("      {:?} from {:?}", counts(&g), before);
            }
            wrong += 1;
        }
    }
    println!("      900 things done: up to {} things stood, {} in crates, {} times one was put there", stood, held, moved);
    c.line(wrong == 0 && stood >= 2 && held >= 2, "whatever is pressed, nothing is lost and nothing comes from nowhere");
}

// A key pressed and let go, by one who may be thirsty.
fn tap(g: &mut Game, key: u64) {
    frame(g, &input(key, 0));
    frame(g, &input(0, 0));
}

// Bottles and canteens: drunk empty, filled at a barrel, and given back by a recipe that needs water.
fn vessels(c: &mut Check) {
    let mut g = start();
    let _ = set(&mut g, PROP_BARREL, 60.0);
    survival_mut(&mut g).bag.add(item::WATER, 1);
    survival_mut(&mut g).bag.add(item::CANTEEN, 1);
    survival_mut(&mut g).bag.bind(0, item::CANTEEN);
    survival_mut(&mut g).bag.bind(1, item::WATER);
    let has = |g: &Game, id: ItemId| survival(g).bag.count(id);
    let drink = |g: &mut Game, key: u64| {
        survival_mut(g).needs.water = 20.0;
        tap(g, key);
        survival(g).needs.water > 55.0
    };
    let one = drink(&mut g, KEY_1) && has(&g, item::HALF_CANTEEN) == 1 && has(&g, item::CANTEEN) == 0;
    let two = drink(&mut g, KEY_1) && has(&g, item::EMPTY_CANTEEN) == 1 && has(&g, item::HALF_CANTEEN) == 0;
    c.line(one && two && survival(&g).bag.hot[0] == Some(item::EMPTY_CANTEEN), "a canteen gives two drinks, stays, and keeps its key");
    let bottle = drink(&mut g, KEY_2) && has(&g, item::WATER) == 0 && has(&g, item::EMPTY_BOTTLE) == 1;
    c.line(bottle && survival(&g).bag.hot[1] == Some(item::WATER), "a bottle is empty when it is drunk, and its key waits for the next");
    // seven drinks: three of two go into what there is, and the one left over is drunk
    if let Some(s) = survival_mut(&mut g).camp.stores.first_mut() {
        s.water = 7.0;
    }
    survival_mut(&mut g).needs.water = 30.0;
    tap(&mut g, 0);
    let words = survival(&g).use_prompt().unwrap_or_default();
    tap(&mut g, KEY_E);
    tap(&mut g, KEY_E);
    let full = has(&g, item::CANTEEN) == 1 && has(&g, item::EMPTY_BOTTLE) == 1 && water(&g) == 3.0;
    let then = survival(&g).use_prompt().unwrap_or_default();
    tap(&mut g, KEY_E);
    let all = has(&g, item::WATER) == 1 && has(&g, item::EMPTY_BOTTLE) == 0 && water(&g) == 1.0;
    let last = survival(&g).use_prompt().unwrap_or_default();
    let dry = survival(&g).needs.water < 31.0;
    tap(&mut g, KEY_E);
    c.line(words == "Fill the canteen (7 of 10)" && then == "Fill the bottle (3 of 10)" && last == "Drink rain water (1 of 10)", "E says what it will fill, or that one drinks");
    c.line(full && all && dry && water(&g) == 0.0 && survival(&g).needs.water > 45.0 && survival(&g).bag.hot[0] == Some(item::CANTEEN), "the canteen is filled first, then the bottle, and what is left is drunk");
    // one who has found nothing but empties
    let mut g = start();
    let _ = set(&mut g, PROP_BARREL, 60.0);
    survival_mut(&mut g).bag.add(item::EMPTY_BOTTLE, 1);
    if let Some(s) = survival_mut(&mut g).camp.stores.first_mut() {
        s.water = 2.0;
    }
    let before = survival(&g).key_of(item::Kind::Drink);
    calm(&mut g, 0, 2);
    tap(&mut g, KEY_E);
    c.line(before.is_none() && survival(&g).key_of(item::Kind::Drink).is_some(), "a bottle that is filled gets a key, as one that is found");
    // out of a pack that lies there
    let mut g = start();
    let (x, y, z) = (survival(&g).player.x, survival(&g).player.y, survival(&g).player.z);
    let mut e = survival::bag::loose(item::WATER, 1);
    e.place = survival::bag::INSIDE;
    let mut cargo: Vec<survival::bag::Entry> = Vec::new();
    cargo.push(e);
    let _ = survival_mut(&mut g).loot.lay(x, y, z, Stack { item: item::DAYPACK, count: 1 }, cargo);
    survival_mut(&mut g).bag_open = true;
    calm(&mut g, 0, 2);
    survival_mut(&mut g).needs.water = 20.0;
    survival_mut(&mut g).act(Action::Use(survival::bag::Cell { place: survival::bag::LYING, x: 0, y: 0 }));
    tap(&mut g, 0);
    let left = survival(&g).lying(0).map_or(false, |t| t.cargo.len() == 1 && t.cargo[0].item == item::EMPTY_BOTTLE);
    c.line(left && survival(&g).needs.water > 55.0, "one that is drunk out of a pack on the ground stays in it, empty");
    // every state of one is as large as every other, so that it always fits where it is
    let same = (0..item::COUNT as u8).all(|id| {
        let like = |b: Option<ItemId>| b.map_or(true, |b| survival::bag::shape(id, false) == survival::bag::shape(b, false) && survival::bag::slot(id) == survival::bag::slot(b) && item::def(b).stack == 1 && item::def(id).stack == 1);
        like(item::leaves(id)) && like(item::filled(id))
    });
    c.line(same, "full and empty ones are of one size and do not stack");
    let told = |words: &str, most: usize| words.starts_with(&format!("{} ", most));
    c.line(told(craft::PROPS_FULL, craft::MAX_PROPS) && told(craft::PLANS_FULL, craft::MAX_BLUEPRINTS), "what is said of the most that may stand names the right numbers");
}

// The recipe that needs a bottle of water gives the bottle back.
fn given_back(c: &mut Check) {
    let mut g = start();
    let _ = set(&mut g, PROP_WORKBENCH, 50.0);
    for id in [item::DIRTY_CLOTHES, item::SOAP, item::WATER] {
        survival_mut(&mut g).bag.add(id, 1);
    }
    let _ = survival_mut(&mut g).command("craft", "clean_bandage");
    calm(&mut g, 0, 2);
    let _ = survival_mut(&mut g).command("craft", "feed");
    let said = survival_mut(&mut g).command("craft", "finish");
    let s = survival(&g);
    let bottles = s.bag.count(item::EMPTY_BOTTLE) + s.loot.ground.iter().filter(|t| t.stack.item == item::EMPTY_BOTTLE).count() as u32;
    println!("      {:?}", said);
    c.line(s.bag.count(item::BANDAGE) == 2 && s.bag.count(item::WATER) == 0 && bottles == 1, "clean bandages use up the water and give the bottle back");
}

fn drawn(c: &mut Check) {
    let mut g = start();
    let _ = set(&mut g, PROP_BARREL, 50.0);
    let mut a = Batch::new();
    survival(&g).camp_props(g.ox, g.oy, &mut a);
    if let Some(s) = survival_mut(&mut g).camp.stores.first_mut() {
        s.water = 5.0;
    }
    let mut b = Batch::new();
    survival(&g).camp_props(g.ox, g.oy, &mut b);
    let mut d = Batch::new();
    survival(&g).craft_solid_props(g.ox, g.oy, &mut d);
    c.line(a.triangle_count() == 0 && b.triangle_count() > 8 && d.triangle_count() > 60, "the barrel is drawn, and the water in it when there is some");
}

pub fn run(c: &mut Check) {
    println!("camp:");
    rules(c);
    making(c);
    placing(c);
    ladders(c);
    crates(c);
    breaking(c);
    solid(c);
    everybodys_weather(c);
    barrel(c);
    vessels(c);
    given_back(c);
    lights(c);
    muddle(c);
    drawn(c);
}
