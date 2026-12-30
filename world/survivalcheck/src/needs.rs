// The needs-and-bag slice's checks, and the golden printer that tools/golden/survival-needs.mjs compares with the original
// (`survivalcheck golden-needs`: main prints only the "G" lines and the rest of the checks do not run). The printer and the script
// draw the same random numbers (xorshift32, see Rng) and run the same sequences of steps and eating. (What is carried is not compared:
// single player's inventory is our own, inventory.rs.)

use fang::host::{KEY_1, KEY_2, KEY_F, KEY_THRUST, KEY_UP};
use fang::math::Vec3;
use survival::bag::{Bag, Cell, HANDS, INSIDE, KEYS, LEGS};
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
    // (the first weapon is taken in hand at once: put away again)
    let mut home = None;
    let put_away = survival_mut(&mut g).bag.put_away(&mut home);
    c.line(survival(&g).key_of(Kind::Drink) == Some(1) && survival(&g).key_of(Kind::Food).is_none(), "the key for a drink is known");
    c.line(survival(&g).objective() == "Thirsty: drink something", "thirsty, with water");
    frame(&mut g, &input(KEY_1, 0));
    let drunk = survival(&g).needs.water;
    c.line(drunk > 20.0 && survival(&g).bag.count(item::WATER) == 0, "key 1 drinks aboard");
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_2, 0));
    c.line(put_away && survival(&g).bag.hand().is_none() && survival(&g).key_of(Kind::Weapon) == Some(2) && g.aboard(), "a bat's key takes nothing in hand aboard");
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
    c.line(s.needs.food > 70.0 && s.bag.count(item::BEANS) == 1, "key 1 eats one of what it names");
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
    survival_mut(&mut g).bag.bind(0, item::DIRTY_CLOTHES);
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
    c.line(b.add(item::AMMO_9, 40) == 40 && b.add(item::AMMO_9, 30) == 30 && b.count(item::AMMO_9) == 70, "9mm rounds stack to 60, then take a new cell");
    let (first, second) = (Cell::new(INSIDE + LEGS, 0, 0), Cell::new(INSIDE + LEGS, 1, 0));
    c.line(b.get(first).map(|e| e.count) == Some(60) && b.get(second).map(|e| e.count) == Some(10), "the first stack is full, the second holds the rest");
    let mut home = None;
    c.line(b.drag(second, first, false, 10, &mut home).is_none() && b.get(second).map(|e| e.count) == Some(10), "nothing goes onto a full stack, and nothing is lost");
    let merged = b.drag(first, second, false, 60, &mut home).is_some();
    c.line(merged && b.get(second).map(|e| e.count) == Some(60) && b.get(first).map(|e| e.count) == Some(10), "onto a stack of the same goes as much as fits");
    c.line(b.spend(item::AMMO_9, 15) == 15 && b.count(item::AMMO_9) == 55, "ammunition is spent from the later stacks");
    b.add(item::PISTOL, 1);
    c.line(b.hot[0] == Some(item::PISTOL) && KEYS == 9 && b.hot.len() == KEYS, "the keys are 1 to 9, the first weapon takes the first free one");
    keys_of_weapons(c);
    let mut full = Needs::new();
    let at = b.find(item::AMMO_9).unwrap_or(Cell::on(HANDS));
    let _ = b.lift(Cell::on(HANDS));
    c.line(b.hold(at, &mut home) && b.hand().map(|e| e.item) == Some(item::AMMO_9) && b.count(item::AMMO_9) == 55, "a magazine can be taken in hand");
    let mut other = Bag::new();
    other.add(item::BEANS, 1);
    let at = other.find(item::BEANS).unwrap_or(Cell::on(HANDS));
    c.line(other.use_at(at, &mut full) == Consumed::Nothing && other.count(item::BEANS) == 1, "a full player is refused food and keeps it");
    c.line(item::food_in(item::CTX_ZOMBIE, 0.0) == item::RATION_BAR && item::food_in(item::CTX_ZOMBIE, 0.99) == item::CHOCOLATE, "a zombie's food is a ration bar or chocolate");
    c.line(item::food_in(item::CTX_GENERAL, 0.0) == item::BEANS && item::food_in(item::CTX_GENERAL, 0.999) == item::CEREAL, "general food runs from beans to cereal");
}

// Every weapon has a key of its own, and those are never all of them.
fn keys_of_weapons(c: &mut Check) {
    let mut b = Bag::new();
    let _ = (b.add(item::HATCHET, 1), b.add(item::PISTOL, 1));
    c.line(b.hot[0] == Some(item::HATCHET) && b.hot[1] == Some(item::PISTOL), "the second weapon has a key too");
    b.add(item::PISTOL, 1);
    c.line(b.hot[2].is_none(), "another of the same has the same key");
    let mut had = 2;
    for what in [item::KNIFE, item::REVOLVER, item::CROWBAR, item::MACHETE, item::BAT, item::SMG, item::SAWN_OFF, item::FIRE_AXE] {
        // (more than one can carry: the bag's room is not what is looked at)
        if b.add(what, 1) == 1 {
            had += 1;
        } else {
            let _ = b.lift(b.find(item::PISTOL).unwrap_or(Cell::on(HANDS)));
            had += b.add(what, 1) as usize;
        }
    }
    let armed = b.hot.iter().flatten().filter(|w| item::def(**w).kind == Kind::Weapon).count();
    println!("      {} weapons were there, {} of {} keys are weapons'", had, armed, KEYS);
    c.line(armed >= 4 && armed <= KEYS - 3, "many weapons leave three keys for food, drink and bandages");
    let mut b = Bag::new();
    let _ = (b.add(item::HATCHET, 1), b.add(item::KNIFE, 1), b.add(item::BEANS, 1), b.add(item::BANDAGE, 1));
    c.line(b.hot[2] == Some(item::BEANS) && b.hot[3] == Some(item::BANDAGE), "food and bandages have theirs after the weapons");
    let _ = b.lift(b.find(item::KNIFE).unwrap_or(Cell::on(HANDS)));
    b.add(item::CROWBAR, 1);
    c.line(b.hot[0] == Some(item::HATCHET) && b.hot[1] == Some(item::CROWBAR), "the key of a weapon that is gone goes to the next one");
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
            Kind::Part => 7,
        };
        println!("G i {} {} {} {} {} {} {} {}", id, d.name.replace(' ', "_"), d.pickup, d.food, d.water, d.heal, stops, kind);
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
        for i in 0..OPS {
            let pick = r.below(100);
            let op: u32 = if pick < 45 {
                0
            } else if pick < 52 {
                1
            } else if pick < 57 {
                2
            } else if pick < 87 {
                3
            } else {
                4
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
                    let id = ITEMS[r.below(27) as usize];
                    code(needs.consume(item::def(id)))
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
            println!("G q {} {} {} {} {} {} {} {} {} {}", seq, i, op, res, needs.food, needs.water, needs.health, needs.stamina, winded, needs.bleeding);
        }
    }
}

const SEQS: u32 = 2000;
const OPS: usize = 100;
const DT_MS: [f64; 6] = [16.0, 17.0, 250.0, 1000.0, 4000.0, 15000.0];
const AMOUNTS: [f64; 8] = [1.0, 2.0, 3.0, 5.0, 8.0, 13.0, 21.0, 40.0];
const SWING: [f64; 4] = [0.5, 0.8, 1.0, 1.3];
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
