// The needs-and-bag slice's checks, and the golden printer that tools/golden/survival-needs.mjs compares with the original
// (`survivalcheck golden-needs`: main prints only the "G" lines and the rest of the checks do not run). The printer and the script
// draw the same random numbers (xorshift32, see Rng) and run the same sequences of steps, bag operations and eating.

use fang::host::{KEY_1, KEY_2, KEY_F, KEY_THRUST, KEY_UP};
use fang::math::Vec3;
use survival::bag::{Bag, HOTBAR, POCKETS};
use survival::item::{self, ItemId, Kind};
use survival::needs::{self, Consumed, End, Exertion, Needs, SWING_COST};

use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, report, survival, survival_mut, Check};

// In the An-2, 1000 m up at 19:00 of the first day, as hungry and thirsty as a life begun at 08:00 is by then.
fn evening_flight(c: &mut Check) -> Game {
    let mut g = new_game();
    let there = g.select_aircraft(false);
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_F, 0));
    c.line(there && g.aboard(), "aboard the An-2 in survival");
    let s = survival_mut(&mut g);
    s.clock.set("19:00");
    s.bag.clear();
    s.needs.water = needs::MAX - 825.0 / needs::WATER_SECONDS;
    s.needs.food = needs::MAX - 825.0 / needs::FOOD_SECONDS;
    g
}

// So many seconds in the air (the plane is held up there), or until death. Answers the seconds flown and the bites.
fn fly(g: &mut Game, seconds: usize) -> (f64, u32) {
    let mut bites = 0;
    for n in 0..seconds * 60 {
        if let Some(f) = g.flight.as_mut() {
            f.plane.pos.y = 1000.0;
            f.plane.vel = Vec3::new(0.0, 0.0, -50.0);
            f.plane.omega = Vec3::ZERO;
            f.plane.set_attitude(0.0, 0.0, 0.0);
        }
        frame(g, &input(0, 0));
        let s = survival(g);
        for i in 0..s.events.len() {
            let e = s.events[i];
            if e.kind == EventKind::Hurt && (e.x != s.player.x || e.y != s.player.y) {
                bites += 1;
            }
        }
        if s.dead {
            return ((n as f64) / 60.0, bites);
        }
    }
    (seconds as f64, bites)
}

// Flying into the first night: thirst is said and can be quenched on board, and if it kills, it is named.
fn aboard(c: &mut Check) {
    let mut g = evening_flight(c);
    c.line(survival(&g).objective() == "Find something to drink", "thirst goes before the coming night");
    let (t, bites) = fly(&mut g, 150);
    let s = survival(&g);
    println!("      {:.0} s, {}, {}", t, s.clock.label(), s.objective());
    c.line(s.dead && s.needs.end == End::Thirst && bites == 0 && t > 100.0 && t < 115.0, "nothing drunk by nightfall: dead of thirst in the air, not bitten");

    let mut g = evening_flight(c);
    survival_mut(&mut g).command("give", "water 1");
    survival_mut(&mut g).command("give", "bat");
    let held = survival(&g).hand;
    c.line(survival(&g).key_of(Kind::Drink) == Some(1) && survival(&g).key_of(Kind::Food).is_none(), "the key for a drink is known");
    c.line(survival(&g).objective() == "Thirsty: drink something", "thirsty, with water");
    frame(&mut g, &input(KEY_1, 0));
    let drunk = survival(&g).needs.water;
    c.line(drunk > 20.0 && survival(&g).bag.count(item::WATER) == 0, "key 1 drinks aboard");
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_2, 0));
    c.line(survival(&g).hand == held && g.aboard(), "a bat's key takes nothing in hand aboard");
    let (_t, bites) = fly(&mut g, 150);
    let s = survival(&g);
    c.line(!s.dead && s.needs.health >= needs::MAX && bites == 0 && s.clock.is_night(), "and the flight goes on into the night unhurt");
    report(&g);
}

pub fn run(c: &mut Check) {
    aboard(c);
    let mut g = new_game();
    // nobody to disturb the meal
    survival_mut(&mut g).foes.list.clear();
    for _f in 0..600 {
        frame(&mut g, &input(0, 0));
    }
    let s = survival(&g);
    c.line(s.needs.food < 100.0 && s.needs.water < s.needs.food, "food and water run down, water faster");
    if let Some(s) = g.survival.as_mut() {
        s.command("give", "canned_beans 2");
        s.needs.food = 40.0;
    }
    frame(&mut g, &input(KEY_1, 0));
    let s = survival(&g);
    c.line(s.needs.food > 70.0 && s.bag.count(item::BEANS) == 1, "key 1 eats from the first pocket");
    report(&g);
    for _f in 0..90 {
        frame(&mut g, &input(KEY_UP | KEY_THRUST, 0));
    }
    let tired = survival(&g).needs.stamina;
    c.line(tired < 80.0 && g.ch.speed > 200.0, "Shift sprints and uses stamina");
    for _f in 0..300 {
        frame(&mut g, &input(0, 0));
    }
    c.line(survival(&g).needs.stamina > tired, "stamina comes back");
    report(&g);

    // starving: no food, four seconds, about three points a second, and no healing
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).needs.food = 0.0;
    for _f in 0..240 {
        frame(&mut g, &input(0, 0));
    }
    let h = survival(&g).needs.health;
    c.line(h < 95.0 && h > 80.0, "no food costs health, about 3 a second");
    report(&g);

    // bleeding: one stack, 1 point each 2 s, clots after 40 s; no healing while it runs
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).needs.bleed();
    for _f in 0..2700 {
        frame(&mut g, &input(0, 0));
    }
    let n = survival(&g).needs;
    c.line(n.bleeding == 0 && n.health > 75.0 && n.health < 85.0, "a bleed stops after 40 s and costs about 20 health");

    // bandage: refused at full health and not bleeding (kept), used once there is something to mend
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    if let Some(s) = g.survival.as_mut() {
        s.command("give", "bandage 2");
    }
    frame(&mut g, &input(KEY_1, 0));
    c.line(survival(&g).bag.count(item::BANDAGE) == 2, "a bandage is refused at full health and kept");
    frame(&mut g, &input(0, 0));
    survival_mut(&mut g).needs.bleed();
    frame(&mut g, &input(KEY_1, 0));
    let s = survival(&g);
    c.line(s.bag.count(item::BANDAGE) == 1 && s.needs.bleeding == 0, "a bandage stops the bleeding and is used up");

    // clothes do for a bandage, only while there is a wound, and mend nothing
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).bag.add(item::DIRTY_CLOTHES, 2);
    frame(&mut g, &input(KEY_1, 0));
    let kept = survival(&g).bag.count(item::DIRTY_CLOTHES) == 2;
    frame(&mut g, &input(0, 0));
    survival_mut(&mut g).needs.health = 50.0;
    survival_mut(&mut g).needs.bleed();
    let told = survival(&g).objective();
    frame(&mut g, &input(KEY_1, 0));
    let s = survival(&g);
    println!("      {}, health {:.1}", told, s.needs.health);
    c.line(kept && told.starts_with("Bleeding") && s.bag.count(item::DIRTY_CLOTHES) == 1 && s.needs.bleeding == 0 && s.needs.health < 51.0, "clothes stop the bleeding for want of a bandage");
    report(&g);

    // the rules on their own
    let mut b = Bag::new();
    c.line(b.add(item::AMMO_9, 40) == 40 && b.add(item::AMMO_9, 30) == 30, "9mm rounds stack to 60, then take a new pocket");
    c.line(b.slot(0).map(|s| s.count) == Some(60) && b.slot(1).map(|s| s.count) == Some(10), "the first pocket is full, the second holds the rest");
    c.line(b.move_slot(1, 0) && b.slot(0).map(|s| s.count) == Some(10) && b.slot(1).map(|s| s.count) == Some(60), "a full pocket swaps with the one moved from");
    c.line(b.spend(item::AMMO_9, 15) == 15 && b.count(item::AMMO_9) == 55, "ammunition is spent from the later pockets");
    c.line(b.hotbar(8) == Some(8) && b.hotbar(9).is_none() && POCKETS == 10 && HOTBAR == 9, "the hotbar is keys 1 to 9, the pockets ten");
    let mut hand = 5usize;
    let mut full = Needs::new();
    c.line(b.press(0, &mut hand, &mut full) == Consumed::Nothing && hand == 0 && b.count(item::AMMO_9) == 55, "pressing a magazine takes it in hand");
    let mut bag2 = Bag::new();
    bag2.add(item::BEANS, 1);
    c.line(bag2.press(0, &mut hand, &mut full) == Consumed::Nothing && bag2.count(item::BEANS) == 1, "a full player is refused food and keeps it");
    c.line(item::food_in(item::CTX_ZOMBIE, 0.0) == item::RATION_BAR && item::food_in(item::CTX_ZOMBIE, 0.99) == item::CHOCOLATE, "a zombie's food is a ration bar or chocolate");
    c.line(item::food_in(item::CTX_GENERAL, 0.0) == item::BEANS && item::food_in(item::CTX_GENERAL, 0.999) == item::CEREAL, "general food runs from beans to cereal");

    // Wearable backpacks and clothing equip onto ch.outfit, resize bag, and drop overflow on downgrade.
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).loot.ground.clear();
    if let Some(s) = g.survival.as_mut() {
        s.bag.clear();
        s.command("give", "daypack 1");
        s.command("give", "hiking_pack 1");
        s.command("give", "beanie 1");
        s.command("give", "hoodie 1");
        s.command("give", "cargo_pants 1");
        s.act(worldlib::survive::Action::Use(0)); // daypack -> 15
        s.act(worldlib::survive::Action::Use(2)); // beanie
        s.act(worldlib::survive::Action::Use(3)); // hoodie
        s.act(worldlib::survive::Action::Use(4)); // cargo pants
    }
    frame(&mut g, &input(0, 0));
    let equipped_ok = survival(&g).bag.slots.len() == 15
        && g.ch.outfit.pack == worldlib::people::PACK_DAYPACK
        && g.ch.outfit.hat == worldlib::people::HAT_BEANIE
        && g.ch.outfit.top == worldlib::people::TOP_HOODIE
        && g.ch.outfit.pants == worldlib::people::PANTS_CARGO;
    c.line(equipped_ok, "wearable gear equips onto outfit and daypack gives 15 pockets");
    if let Some(s) = g.survival.as_mut() {
        s.act(worldlib::survive::Action::Use(1)); // hiking pack -> 20
    }
    frame(&mut g, &input(0, 0));
    let upgraded = survival(&g).bag.slots.len() == 20 && g.ch.outfit.pack == worldlib::people::PACK_HIKING;
    if let Some(s) = g.survival.as_mut() {
        s.bag.slots[18] = Some(survival::bag::Stack { item: item::WATER, count: 2 });
        s.command("give", "daypack 1");
        s.act(worldlib::survive::Action::Use(0)); // downgrade 20 -> 15 drops slot 18
    }
    frame(&mut g, &input(0, 0));
    let dropped_overflow = survival(&g).bag.slots.len() == 15
        && survival(&g).loot.ground.iter().any(|it| it.stack.item == item::WATER && it.stack.count == 2);
    c.line(upgraded && dropped_overflow, "hiking pack gives 20 pockets and downgrading drops overflow");
}

// The golden printer. Every number is printed as Rust's shortest decimal, which reads back to the same f64.
pub fn golden() {
    println!("G c MAX {}", needs::MAX);
    println!("G c FOOD_SECONDS {}", needs::FOOD_SECONDS);
    println!("G c WATER_SECONDS {}", needs::WATER_SECONDS);
    println!("G c STARVE_DAMAGE {}", needs::STARVE_DAMAGE);
    println!("G c SPRINT_DRAIN {}", needs::SPRINT_DRAIN);
    println!("G c STAMINA_REGEN {}", needs::STAMINA_REGEN);
    println!("G c REGEN_DELAY {}", needs::REGEN_DELAY);
    println!("G c WINDED_UNTIL {}", needs::WINDED_UNTIL);
    println!("G c SWING_COST {}", needs::SWING_COST);
    println!("G c THIRST_BELOW {}", needs::THIRST_BELOW);
    println!("G c THIRST_MULT {}", needs::THIRST_MULT);
    println!("G c HEAL_EVERY {}", needs::HEAL_EVERY);
    println!("G c HEAL_QUIET {}", needs::HEAL_QUIET);
    println!("G c REGEN_MIN {}", needs::REGEN_MIN);
    println!("G c BLEED_INTERVAL {}", needs::BLEED_INTERVAL);
    println!("G c BLEED_CLOT {}", needs::BLEED_CLOT);
    println!("G c BLEED_STACKS {}", needs::BLEED_STACKS);
    println!("G c POCKETS {}", POCKETS);
    println!("G c HOTBAR {}", HOTBAR);
    for id in 0..item::MOSIN as usize { // only the original items have JavaScript counterparts
        if id == item::PISTOL as usize {
            continue; // the original has no pistol item (it is always owned): no row to compare
        }
        let d = item::def(id as ItemId);
        let stops = if d.stops_bleeding { 1 } else { 0 };
        let kind = match d.kind {
            Kind::Food => 0,
            Kind::Drink => 1,
            Kind::Heal => 2,
            Kind::Weapon => 3,
            Kind::Ammo => 4,
            Kind::Material => 5,
            Kind::Gear => 6,
        };
        println!("G i {} {} {} {} {} {} {} {} {}", id, d.name.replace(' ', "_"), d.stack, d.pickup, d.food, d.water, d.heal, stops, kind);
    }
    for ctx in 0..3u8 {
        let mut r = Rng::new(90000 + ctx as u32);
        for _k in 0..1000 {
            let u = r.unit();
            println!("G f {} {} {}", ctx, u, item::food_in(ctx, u));
        }
    }
    for seq in 0..SEQS {
        let mut r = Rng::new(seq);
        let mut needs = Needs::new();
        needs.food = r.unit() * 100.0;
        needs.water = r.unit() * 100.0;
        needs.stamina = r.unit() * 100.0;
        needs.health = (1 + r.below(100)) as f64;
        let mut bag = Bag::new();
        let mut hand: usize = 0;
        for i in 0..OPS {
            let pick = r.below(100);
            let op: u32 = if pick < 45 {
                0
            } else if pick < 52 {
                1
            } else if pick < 57 {
                2
            } else if pick < 67 {
                3
            } else if pick < 75 {
                4
            } else if pick < 81 {
                5
            } else if pick < 85 {
                6
            } else if pick < 89 {
                7
            } else if pick < 95 {
                8
            } else {
                9
            };
            let res: f64 = match op {
                0 => {
                    let dt = DT_MS[r.below(6) as usize] / 1000.0;
                    let sprint = r.unit() < 0.5;
                    let moving = r.unit() < 0.7;
                    needs.tick(dt, Exertion { sprinting: sprint, moving: moving })
                }
                1 => {
                    let a = AMOUNTS[r.below(8) as usize];
                    if needs.dead() {
                        0.0
                    } else {
                        needs.hurt(a);
                        1.0
                    }
                }
                2 => {
                    if needs.dead() {
                        0.0
                    } else {
                        needs.bleed();
                        1.0
                    }
                }
                3 => {
                    let p = r.below(10) as usize;
                    code(bag.use_slot(p, &mut needs))
                }
                4 => {
                    let id = ITEMS[r.below(27) as usize];
                    let n = (1 + r.below(30)) as u16;
                    bag.add(id, n) as f64
                }
                5 => {
                    let from = r.below(10) as usize;
                    let to = r.below(10) as usize;
                    if needs.dead() {
                        0.0
                    } else {
                        move_code(&mut bag, from, to)
                    }
                }
                6 => {
                    let p = r.below(10) as usize;
                    if needs.dead() {
                        0.0
                    } else {
                        match bag.take(p) {
                            Some(s) => s.count as f64,
                            None => 0.0,
                        }
                    }
                }
                7 => {
                    let id = AMMO[r.below(3) as usize];
                    let n = 1 + r.below(20);
                    bag.spend(id, n) as f64
                }
                8 => {
                    let n = r.below(10) as usize;
                    if needs.dead() {
                        0.0
                    } else {
                        code(bag.press(n, &mut hand, &mut needs))
                    }
                }
                _ => {
                    let f = SWING[r.below(4) as usize];
                    if needs.dead() {
                        0.0
                    } else if needs.can_swing(f) {
                        needs.spend(SWING_COST * f);
                        1.0
                    } else {
                        0.0
                    }
                }
            };
            let winded = if needs.winded { 1 } else { 0 };
            let mut line = format!("G q {} {} {} {} {} {} {} {} {} {} {}", seq, i, op, res, needs.food, needs.water, needs.health, needs.stamina, winded, needs.bleeding, hand);
            for k in 0..POCKETS {
                match bag.slot(k) {
                    Some(s) => line.push_str(&format!(" {} {}", s.item, s.count)),
                    None => line.push_str(" -1 0"),
                }
            }
            println!("{}", line);
        }
    }
}

const SEQS: u32 = 2000;
const OPS: usize = 100;
const DT_MS: [f64; 6] = [16.0, 17.0, 250.0, 1000.0, 4000.0, 15000.0];
const AMOUNTS: [f64; 8] = [1.0, 2.0, 3.0, 5.0, 8.0, 13.0, 21.0, 40.0];
const SWING: [f64; 4] = [0.5, 0.8, 1.0, 1.3];
const AMMO: [ItemId; 3] = [item::AMMO_9, item::SHELLS, item::AMMO_308];
// every item but the pistol (the original has no pistol item: it is always owned)
const ITEMS: [ItemId; 27] = [
    item::BEANS,
    item::SOUP,
    item::RATION_BAR,
    item::CHIPS,
    item::CHOCOLATE,
    item::CRACKERS,
    item::APPLE,
    item::PEANUT_BUTTER,
    item::SODA,
    item::CEREAL,
    item::MRE,
    item::WATER,
    item::BANDAGE,
    item::MEDKIT,
    item::BAT,
    item::KNIFE,
    item::HATCHET,
    item::SHOTGUN,
    item::RIFLE,
    item::AMMO_9,
    item::SHELLS,
    item::AMMO_308,
    item::WOOD,
    item::NAILS,
    item::CLOTH,
    item::SCRAP,
    item::DIRTY_CLOTHES,
];

// xorshift32, the same in the script (tools/golden/survival-needs.mjs): seeded from the number, eight steps to warm up.
struct Rng {
    x: u32,
}

impl Rng {
    fn new(seed: u32) -> Rng {
        let mut x = 0x9E37_79B9u32.wrapping_mul(seed.wrapping_add(1));
        if x == 0 {
            x = 1;
        }
        let mut r = Rng { x: x };
        for _k in 0..8 {
            r.next();
        }
        r
    }

    fn next(&mut self) -> u32 {
        self.x ^= self.x << 13;
        self.x ^= self.x >> 17;
        self.x ^= self.x << 5;
        self.x
    }

    // in [0, 1)
    fn unit(&mut self) -> f64 {
        self.next() as f64 / 4294967296.0
    }

    // an integer in [0, n)
    fn below(&mut self, n: u32) -> u32 {
        (self.unit() * (n as f64)) as u32
    }
}

fn code(c: Consumed) -> f64 {
    match c {
        Consumed::Nothing => 0.0,
        Consumed::Ate => 1.0,
        Consumed::Drank => 2.0,
        Consumed::Healed => 3.0,
    }
}

// 0 refused, 1 moved or swapped, 2 merged (the same item, and the target grew)
fn move_code(bag: &mut Bag, from: usize, to: usize) -> f64 {
    let before_from = bag.slot(from);
    let before_to = bag.slot(to);
    if !bag.move_slot(from, to) {
        return 0.0;
    }
    if let (Some(a), Some(b)) = (before_from, before_to) {
        if let Some(after) = bag.slot(to) {
            if a.item == b.item && after.count > b.count {
                return 2.0;
            }
        }
    }
    1.0
}
