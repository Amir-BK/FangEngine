// peek - what a round of Battle Royale has for the hands (Bag::round, worldlib's peek.rs and survive_peek.rs): one backpack at a time, and a bigger
// one takes over what is in it; each kind of weapon and what heals gets a key that is free; Q and E lean out, past a corner that stops the shot of
// one who stands upright, no farther than a wall lets one, and Q tapped is the torch and E what is offered. In survival none of it.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_D, KEY_E, KEY_FIRE, KEY_Q, KEY_THRUST, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use survival::bag::{self, Bag, Cell, Entry, Stack, BACK, HANDS, INSIDE};
use survival::item::{self, ItemId};
use survival::npc::{Level, Nature, Role};
use survival::npcio::Controls;
use survival::mode::{Mode, ARCADE, ROYALE};
use survival::weapon;
use worldlib::character::Boom;
use worldlib::game::Game;
use worldlib::obstacle::Obstacle;
use worldlib::peek::OUT;
use worldlib::survive::{Action, EventKind, CHEST};
use worldlib::survive_loot::Container;
use worldlib::survive_npcs::{Driver, Newcomer};

use crate::harness::{frame, input, seen, survival, survival_mut, Check};
use crate::sights::arm;

fn game(round: bool) -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = if round { ROYALE } else { ARCADE };
    g.sights_on = true;
    g.npcs_on = true;
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    survival_mut(&mut g).npcs.comes.on = false;
    hold(&mut g, 3, 0, 0);
    survival_mut(&mut g).loot.ground.clear(); // (what one starts with near)
    g
}

fn hold(g: &mut Game, frames: u32, keys: u64, buttons: u8) {
    for _ in 0..frames {
        survival_mut(g).foes.list.clear();
        frame(g, &input(keys, buttons));
    }
}

fn act(g: &mut Game, a: Action) {
    survival_mut(g).act(a);
    hold(g, 1, 0, 0);
}

fn packs(b: &Bag) -> usize {
    b.list.iter().filter(|e| bag::slot(e.item) == BACK).count()
}

fn worn(b: &Bag) -> Option<ItemId> {
    b.get(Cell::on(BACK)).map(|e| e.item)
}

// A garment with things in it, as one that lay there comes in.
fn full(what: ItemId, inside: &[(ItemId, u16, u8, u8)]) -> Vec<Entry> {
    let mut v = vec![bag::loose(what, 1)];
    for (id, n, x, y) in inside {
        let mut e = bag::loose(*id, *n);
        e.place = INSIDE;
        e.x = *x;
        e.y = *y;
        v.push(e);
    }
    v
}

// Lays it at the player's feet, and says its number.
fn lay(g: &mut Game, parted: &[Entry]) -> u32 {
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(g).drop_parted(parted, x, y, z);
    survival(g).loot.ground.last().map_or(0, |t| t.id)
}

fn one_pack(c: &mut Check) {
    let mut g = game(true);
    let small = lay(&mut g, &full(item::DAYPACK, &[(item::MEDKIT, 1, 0, 0), (item::AMMO_9, 40, 5, 4)]));
    act(&mut g, Action::PickUp(small));
    c.line(worn(&survival(&g).bag) == Some(item::DAYPACK), "round: the first backpack goes onto the back");
    // a bigger one with things of its own, one of them where the medkit was
    let big = lay(&mut g, &full(item::HIKING_PACK, &[(item::BANDAGE, 2, 0, 0)]));
    act(&mut g, Action::PickUp(big));
    let b = &survival(&g).bag;
    let all = b.count(item::MEDKIT) == 1 && b.count(item::AMMO_9) == 40 && b.count(item::BANDAGE) == 2;
    let left = &survival(&g).loot.ground;
    c.line(worn(b) == Some(item::HIKING_PACK) && packs(b) == 1 && all && b.hot[..2] == [Some(item::MEDKIT), Some(item::BANDAGE)] && b.hand().is_none(), "a bigger one takes its place, what was in the old one is in it, and the bandages that came in it have a key");
    c.line(left.len() == 1 && left[0].stack.item == item::DAYPACK && left[0].cargo.is_empty(), "the old one lies on the ground, empty");
    let old = left[0].id;
    act(&mut g, Action::PickUp(old));
    let told = seen(&g, EventKind::NoRoom) == 1;
    act(&mut g, Action::TakeGround { id: old, to: Cell::on(HANDS), turned: false, count: 1 });
    let hands = survival(&g).bag.hand().is_none();
    act(&mut g, Action::TakeGround { id: old, to: Cell::new(INSIDE + BACK, 3, 3), turned: false, count: 1 });
    c.line(told && hands && packs(&survival(&g).bag) == 1 && survival(&g).loot.ground.len() == 1, "a smaller one stays there: not by E, nor into the hands, nor into the other");
    // dragged onto the back it is what the player wants
    act(&mut g, Action::TakeGround { id: old, to: Cell::on(BACK), turned: false, count: 1 });
    let b = &survival(&g).bag;
    let ground = &survival(&g).loot.ground;
    let sum = |id: ItemId| b.count(id) + ground.iter().flat_map(|t| t.cargo.iter()).filter(|e| e.item == id).map(|e| e.count as u32).sum::<u32>();
    c.line(worn(b) == Some(item::DAYPACK) && packs(b) == 1 && ground.len() == 1 && sum(item::MEDKIT) == 1 && sum(item::AMMO_9) == 40 && sum(item::BANDAGE) == 2, "dragged onto the back a smaller one changes with it, and nothing is lost");
    // taken off into the hands there is still but one
    act(&mut g, Action::Hold(Cell::on(BACK)));
    let held = survival(&g).bag.hand().map(|e| e.item) == Some(item::DAYPACK);
    let hiking = survival(&g).loot.ground[0].id;
    act(&mut g, Action::PickUp(hiking));
    let b = &survival(&g).bag;
    c.line(held && worn(b) == Some(item::HIKING_PACK) && packs(b) == 1 && b.hand().is_none(), "with the old one in the hands too");
    // out of a cupboard, a box or a body: all of it, one of it, and dragged
    let mut g = game(true);
    let small = lay(&mut g, &full(item::DAYPACK, &[(item::AMMO_9, 40, 5, 4)]));
    act(&mut g, Action::PickUp(small));
    let box_of = |g: &mut Game, items: &[(ItemId, u16)]| survival_mut(g).loot.container = Some(Container { title: "a box", items: items.iter().map(|i| Stack { item: i.0, count: i.1 }).collect() });
    let left_in = |g: &Game| survival(g).loot.container.as_ref().map_or(0, |b| b.items.iter().filter(|i| i.count > 0).count());
    box_of(&mut g, &[(item::DAYPACK, 1), (item::DAYPACK, 1)]);
    act(&mut g, Action::Take(0));
    act(&mut g, Action::TakeFound { index: 0, to: Cell::on(HANDS), turned: false, count: 1 });
    act(&mut g, Action::TakeFound { index: 0, to: Cell::new(INSIDE + BACK, 0, 0), turned: false, count: 1 });
    act(&mut g, Action::TakeAll);
    let same = packs(&survival(&g).bag) == 1 && left_in(&g) == 2;
    box_of(&mut g, &[(item::HIKING_PACK, 1), (item::SHOTGUN, 1), (item::MEDKIT, 1)]);
    act(&mut g, Action::TakeAll);
    let b = &survival(&g).bag;
    let all = worn(b) == Some(item::HIKING_PACK) && packs(b) == 1 && b.count(item::AMMO_9) == 40 && survival(&g).loot.ground.len() == 1;
    c.line(same && all, "out of a box too: one as large stays in it however it is taken, a larger one changes with the old");
    c.line(b.hot[..3] == [Some(item::SHOTGUN), Some(item::MEDKIT), None] || b.hot[..3] == [Some(item::MEDKIT), Some(item::SHOTGUN), None], "and a gun and a medkit out of it have their keys");
    // as full as they get: what has no room stays in the old one
    let mut b = Bag::new();
    b.round = true;
    let _ = b.receive(&full(item::DAYPACK, &[(item::MEDKIT, 1, 0, 0), (item::MEDKIT, 1, 3, 0)]));
    let stuffed: Vec<(ItemId, u16, u8, u8)> = (0..4).map(|k| (item::MEDKIT, 1, (k % 2) * 3, (k / 2) * 3)).collect();
    let left = b.change(&full(item::FIELD_PACK, &stuffed)).unwrap_or(Vec::new());
    c.line(b.count(item::MEDKIT) == 4 && left.len() == 3 && left[1].item == item::MEDKIT && left[2].item == item::MEDKIT, "and into a full one nothing goes over: it stays in the old one");
    // in survival one can carry a second in the hands (docs/design/inventory.md)
    let mut g = game(false);
    for what in [item::DAYPACK, item::HIKING_PACK] {
        let id = lay(&mut g, &full(what, &[(item::BANDAGE, 1, 0, 0)]));
        act(&mut g, Action::PickUp(id));
    }
    c.line(packs(&survival(&g).bag) == 2, "in survival a second one is still carried in the hands");
}

fn keys(c: &mut Check) {
    let mut g = game(true);
    let pack = lay(&mut g, &full(item::HIKING_PACK, &[]));
    act(&mut g, Action::PickUp(pack));
    for (what, n) in [(item::PISTOL, 1), (item::BANDAGE, 2), (item::AK, 1), (item::MEDKIT, 1), (item::AMMO_9, 30), (item::BAT, 1)] {
        let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
        survival_mut(&mut g).drop_stack(Stack { item: what, count: n }, x, y, z);
        let id = survival(&g).loot.ground.last().map_or(0, |t| t.id);
        act(&mut g, Action::PickUp(id));
    }
    let hot = survival(&g).bag.hot;
    c.line(hot[..6] == [Some(item::PISTOL), Some(item::BANDAGE), Some(item::AK), Some(item::MEDKIT), Some(item::BAT), None], "round: each weapon, bandages and a medkit get the next free key, rounds none");
    // a key that is taken stays
    let mut b = Bag::new();
    b.round = true;
    b.bind(0, item::AMMO_9);
    b.add(item::AMMO_9, 5);
    b.add(item::AK, 1);
    b.add(item::AK, 1);
    c.line(b.hot[..3] == [Some(item::AMMO_9), Some(item::AK), None], "a key that names something is left alone, and a second of a kind takes none");
    // the gun that is left behind gives its key to the next
    if let Some(cell) = b.find(item::AK) { b.lift(cell); }
    if let Some(cell) = b.find(item::AK) { b.lift(cell); }
    b.add(item::SHOTGUN, 1);
    c.line(b.hot[..3] == [Some(item::AMMO_9), Some(item::SHOTGUN), None], "the key of a gun that one has no more goes to the next");
    // dragged into the hands it gets one too
    let mut g = game(true);
    let id = lay(&mut g, &[bag::loose(item::SHOTGUN, 1)]);
    act(&mut g, Action::TakeGround { id: id, to: Cell::on(HANDS), turned: false, count: 1 });
    c.line(survival(&g).bag.hot[0] == Some(item::SHOTGUN), "so does one that is dragged into the hands");
    let mut b = Bag::new();
    for what in [item::PISTOL, item::AK, item::MEDKIT] {
        b.add(what, 1);
    }
    c.line(b.hot[..3] == [Some(item::PISTOL), Some(item::AK), None], "in survival each weapon does too, a medkit not");
}

fn out(g: &Game) -> f64 {
    let a = survival(g).player.aside;
    let yaw = g.boom.yaw;
    a[0] * cos(yaw) as f64 - a[1] * sin(yaw) as f64
}

// How far off the last shot ended.
fn shoots(g: &mut Game, keys: u64, buttons: u8) -> f64 {
    survival_mut(g).fight.tracers.clear();
    hold(g, 1, keys, buttons | BUTTON_LEFT);
    let far = survival(g).fight.tracers.iter().map(|t| ((t.bx - g.ch.x).powi(2) + (t.by - g.ch.y).powi(2)).sqrt()).fold(0.0, f64::max);
    hold(g, 70, keys, buttons);
    far
}

fn stand(g: &mut Game, x: f64, y: f64, yaw: f32) {
    g.ch.place(x, y, yaw);
    g.boom = Boom::new(yaw);
    let tilt = g.boom.tilt;
    g.boom.look(0.0, -0.05 - tilt);
    arm(g, weapon::PISTOL);
    survival_mut(g).fight.loaded[weapon::PISTOL as usize] = 12;
    hold(g, 30, 0, 0);
}

// Places behind a corner, near where one starts: a wall ahead of the figure, and none ahead of who leans to `side` (-1 left).
fn corners(g: &Game, side: f64) -> Vec<(f64, f64, f32)> {
    let mut near: Vec<Obstacle> = Vec::new();
    let mut found = Vec::new();
    let (cx, cy) = (g.ch.x, g.ch.y);
    for k in 0..(90 * 90) {
        let (x, y) = (cx + ((k % 90) - 45) as f64 * 14.0, cy + ((k / 90) - 45) as f64 * 14.0);
        for q in 0..4 {
            let yaw = q as f32 * 0.5 * PI;
            let (fx, fy) = (-sin(yaw) as f64, -cos(yaw) as f64);
            let (rx, ry) = (cos(yaw) as f64 * side, -sin(yaw) as f64 * side);
            let z = g.world.footing(x, y);
            let ahead = |s: f64, up: f64, far: f64, near: &mut Vec<Obstacle>| {
                let (a, b) = (x + rx * s, y + ry * s);
                g.world.sight_blocked([a, b, z + up], [a + fx * far, b + fy * far, z + up], near)
            };
            // (a wall, not a post; close by, so that one could hide there; level ground and nothing about on the other side)
            let hidden = [-10.0, 0.0, 4.0].iter().all(|s| [CHEST, 54.0].iter().all(|up| ahead(*s, *up, 70.0, &mut near).map_or(false, |t| t * 70.0 > 24.0)));
            let open = hidden && [11.0, OUT, OUT + 6.0].iter().all(|s| [CHEST, 54.0].iter().all(|up| ahead(*s, *up, 420.0, &mut near).is_none()));
            let clear = open && [30.0, 44.0].iter().all(|d| g.world.sight_blocked([x - rx * 20.0, y - ry * 20.0, z + *d], [x + rx * 44.0, y + ry * 44.0, z + *d], &mut near).is_none());
            let level = clear && (1..6).all(|n| (g.world.footing(x + fx * 80.0 * n as f64, y + fy * 80.0 * n as f64) - z).abs() < 10.0);
            if level {
                found.push((x, y, yaw));
            }
        }
    }
    found
}

// One round of a bot at `from` (it looks back along `yaw`) at the point `to`, the player holding `keys`: what he loses.
fn shot_at(g: &mut Game, from: [f64; 2], yaw: f32, keys: u64, to: [f64; 3]) -> f64 {
    hold(g, 30, keys, 0);
    let who = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Regular, band: 0, number: 0, at: [from[0], from[1], 0.0], indoors: false, yaw: yaw + PI, kit: false };
    let s = g.survival.as_mut().unwrap();
    let id = s.npc_spawn(&g.world, who);
    let i = s.npcs.at(id).unwrap();
    let n = &mut s.npcs.list[i];
    n.driver = Driver::Outside;
    n.controls = Controls::still();
    n.controls.aim = true;
    n.bag.add(item::AK, 1);
    n.hands.weapon = weapon::AK;
    n.hands.loaded[weapon::AK as usize] = 5;
    let mut lost = 0.0;
    for k in 0..60 {
        let s = survival_mut(g);
        s.needs.health = 100.0;
        if let Some(i) = s.npcs.at(id) {
            let n = &mut s.npcs.list[i];
            let c = n.chest();
            let (dx, dy) = (to[0] - c[0], to[1] - c[1]);
            n.look = atan2(-(dx as f32), -(dy as f32));
            n.pitch = atan2((to[2] - c[2]) as f32, (dx * dx + dy * dy).sqrt() as f32);
            n.controls.fire = k >= 40 && k < 42;
        }
        hold(g, 1, keys, 0);
        lost += 100.0 - survival(g).needs.health;
    }
    survival_mut(g).npcs.list.clear();
    survival_mut(g).needs = survival::needs::Needs::new();
    if lost > 1.0 { lost } else { 0.0 }
}

fn past_corners(c: &mut Check, key: u64, side: f64, word: &str) {
    let mut g = game(true);
    let places = corners(&g, side);
    let (mut tried, mut held, mut sighted, mut shoulder, mut seen_there, mut harmed, mut after) = (0, 0, 0, 0, 0, 0, 0);
    let mut farthest: f64 = 0.0;
    for k in 0..places.len().min(6) {
        let (x, y, yaw) = places[k * places.len() / places.len().min(6)];
        stand(&mut g, x, y, yaw);
        if (g.ch.x - x).abs() + (g.ch.y - y).abs() > 1.0 {
            continue; // (something pushed him off)
        }
        tried += 1;
        // down the sights: a tap of the right button
        hold(&mut g, 4, 0, BUTTON_RIGHT);
        hold(&mut g, 40, 0, 0);
        // (that turned the view to where the cross-hair was, on the wall close by: ahead again, as the mouse would)
        g.boom.yaw = yaw;
        let tilt = g.boom.tilt;
        g.boom.look(0.0, -0.05 - tilt);
        hold(&mut g, 5, 0, 0);
        let upright = shoots(&mut g, 0, 0);
        hold(&mut g, 30, key, 0);
        let leant = shoots(&mut g, key, 0);
        farthest = farthest.max((out(&g) * side - OUT).abs());
        held += (upright < 100.0) as i32;
        sighted += (leant > 300.0) as i32;
        // whoever is out there sees and hits what leans out
        let a = survival(&g).player.aside;
        let (fx, fy) = (-sin(yaw) as f64 * 400.0, -cos(yaw) as f64 * 400.0);
        let mut near: Vec<Obstacle> = Vec::new();
        let z = g.ch.z + CHEST;
        seen_there += (g.world.sight_blocked([x + a[0] + fx, y + a[1] + fy, z], [x + a[0], y + a[1], z], &mut near).is_none() && g.world.sight_blocked([x + fx, y + fy, z], [x, y, z], &mut near).is_some()) as i32;
        // a bot out there shoots at him: at where he stands upright, and at where he is leaning
        // (out in the open past the corner: straight ahead is the house)
        let far = [x + a[0] + fx * 0.75, y + a[1] + fy * 0.75];
        let safe = shot_at(&mut g, far, yaw, 0, [x, y, z]);
        let hit = shot_at(&mut g, far, yaw, key, [x + a[0], y + a[1], z]);
        harmed += (safe == 0.0 && hit > 0.0) as i32;
        // leaning first, and then a tap down the sights
        stand(&mut g, x, y, yaw);
        hold(&mut g, 30, key, 0);
        hold(&mut g, 4, key, BUTTON_RIGHT);
        hold(&mut g, 40, key, 0);
        after += (survival(&g).sights.up && shoots(&mut g, key, 0) > 200.0) as i32;
        // over the shoulder
        stand(&mut g, x, y, yaw);
        hold(&mut g, 40, key, BUTTON_RIGHT);
        shoulder += (shoots(&mut g, key, BUTTON_RIGHT) > 300.0) as i32;
        hold(&mut g, 40, 0, 0);
        farthest = farthest.max(out(&g).abs());
    }
    c.line(tried >= 3 && held == tried, &format!("{}: at {} corners the wall stops the shot of one who stands upright ({})", word, tried, held));
    c.line(tried >= 3 && sighted == tried && shoulder == tried, &format!("{}: leaning, it goes past the corner, down the sights ({}) and over the shoulder ({})", word, sighted, shoulder));
    c.line(tried >= 3 && seen_there == tried, &format!("{}: and there he can be seen and hit, where upright he could not ({})", word, seen_there));
    c.line(tried >= 3 && harmed == tried, &format!("{}: a bot's round finds him there, and the wall stops it when he stands upright ({})", word, harmed));
    c.line(tried >= 3 && after == tried, &format!("{}: leaning first and then down the sights it goes past too ({})", word, after));
    c.line(farthest < 0.5, &format!("{}: he leans all the way out, and upright he is again when the key is let go", word));
}

fn leaning(c: &mut Check) {
    past_corners(c, KEY_Q, -1.0, "Q, to the left");
    past_corners(c, KEY_E, 1.0, "E, to the right");
    let mut g = game(true);
    let (x, y) = (g.ch.x, g.ch.y);
    stand(&mut g, x, y, 0.0);
    let torch = |g: &Game| survival(g).torch;
    let was = torch(&g);
    hold(&mut g, 5, KEY_Q, 0);
    hold(&mut g, 2, 0, 0);
    let tapped = torch(&g) != was;
    hold(&mut g, 30, KEY_Q, 0);
    let leans = out(&g) < -0.9 * OUT;
    hold(&mut g, 30, 0, 0);
    let kept = torch(&g) != was;
    hold(&mut g, 5, 0, BUTTON_RIGHT);
    hold(&mut g, 5, KEY_Q, BUTTON_RIGHT);
    hold(&mut g, 30, 0, 0);
    c.line(tapped && leans && kept && torch(&g) != was, "Q tapped is the torch, held it leans, and the torch stays as it was; aiming it never is the torch");
    // a thing at one's feet is what E is for, unless one aims
    let floor = g.ch.z;
    let id = lay(&mut g, &[bag::loose(item::BANDAGE, 1)]);
    let (px, py) = (g.ch.x - sin(g.ch.yaw) as f64 * 30.0, g.ch.y - cos(g.ch.yaw) as f64 * 30.0);
    if let Some(t) = survival_mut(&mut g).loot.ground.iter_mut().find(|t| t.id == id) {
        t.x = px;
        t.y = py;
    }
    crate::loot::point_at(&mut g, px, py, floor + 2.0);
    let offered = survival(&g).use_prompt().is_some();
    hold(&mut g, 20, 0, BUTTON_RIGHT);
    hold(&mut g, 20, KEY_E, BUTTON_RIGHT);
    let stays = survival(&g).bag.count(item::BANDAGE) == 0 && out(&g) > 0.9 * OUT;
    hold(&mut g, 40, 0, 0);
    crate::loot::point_at(&mut g, px, py, floor + 2.0);
    hold(&mut g, 10, KEY_E, 0);
    c.line(offered && stays && survival(&g).bag.count(item::BANDAGE) == 1 && out(&g) == 0.0, "E takes what is offered and does not lean; aiming it leans and takes nothing");
    // running, and with the bag open, one does not lean; walking one does
    hold(&mut g, 30, 0, 0);
    hold(&mut g, 30, KEY_Q | KEY_D, 0);
    let walks = out(&g) < -0.9 * OUT && g.ch.speed > 5.0;
    hold(&mut g, 30, 0, 0);
    hold(&mut g, 30, KEY_UP | KEY_THRUST, 0);
    hold(&mut g, 30, KEY_UP | KEY_THRUST | KEY_Q, 0);
    let runs = out(&g) == 0.0;
    c.line(walks && runs, "walking one can lean, running one does not");
    // no farther than a wall lets one
    let mut least = 1.0e9f64;
    let mut most = 0.0f64;
    let mut near: Vec<Obstacle> = Vec::new();
    let mut n = 0;
    let (cx, cy) = (x, y);
    for k in 0..(80 * 80) {
        if n >= 4 {
            break;
        }
        let (x, y) = (cx + ((k % 80) - 40) as f64 * 15.0, cy + ((k / 80) - 40) as f64 * 15.0);
        let z = g.world.footing(x, y);
        let gap = |up: f64, near: &mut Vec<Obstacle>| g.world.sight_blocked([x, y, z + up], [x + 40.0, y, z + up], near).map_or(99.0, |t| t * 40.0);
        let wall = gap(34.0, &mut near);
        if wall < 13.0 || wall > 20.0 || (gap(54.0, &mut near) - wall).abs() > 0.5 {
            continue;
        }
        stand(&mut g, x, y, 0.0);
        if (g.ch.x - x).abs() + (g.ch.y - y).abs() > 1.0 {
            continue;
        }
        n += 1;
        hold(&mut g, 30, KEY_E, BUTTON_RIGHT);
        least = least.min(wall - out(&g));
        most = most.max(out(&g));
        hold(&mut g, 20, 0, 0);
    }
    c.line(n >= 2 && least > 8.5 && most < 0.75 * OUT, &format!("beside a wall he leans only as far as there is room: {} walls, never nearer than {:.1} units", n, least));
    let mut g = game(false);
    let was = survival(&g).torch;
    hold(&mut g, 1, KEY_Q, 0);
    hold(&mut g, 30, KEY_Q, BUTTON_RIGHT);
    c.line(survival(&g).torch != was && out(&g) == 0.0, "in survival Q is the torch at once, and nobody leans");
}

// Out of the aeroplane, falling and under the canopy: the keys lean nowhere, and Q is the torch at once as elsewhere.
fn in_the_air(c: &mut Check) {
    let mut plain = ROYALE;
    plain.leans = false;
    let (_, was) = drop_in(plain);
    let (mut g, is) = drop_in(ROYALE);
    c.line(is.0 > 300 && is.1 == 0 && is == was, "in the aeroplane and in the air nobody leans, and Q is what it is in a round without leaning");
    let mut i = input(0, 0);
    i.dt = 1.0 / 30.0;
    for _n in 0..90 {
        frame(&mut g, &i);
    }
    i.keys = KEY_Q;
    for _n in 0..30 {
        frame(&mut g, &i);
    }
    c.line(g.ch.peek.out < -0.9, "and once down he leans");
}

// One drop: steps in the air, of them leaning, and how often the torch went on or off.
fn drop_in(mode: Mode) -> (Game, (u32, u32, u32)) {
    let (mut g, _) = crate::royale::start_as(7, 4, mode);
    survival_mut(&mut g).npcs.ghost = true;
    let (mut steps, mut aloft, mut leant, mut torch, mut fell) = (0u32, 0u32, 0u32, 0u32, false);
    while steps < 6000 {
        steps += 1;
        let before = survival(&g).torch;
        // (Space jumps once the coast is passed; Q and E in turn, half a second each)
        let key = if steps % 60 < 30 { KEY_Q } else { KEY_E };
        let jump = if g.carried().is_some() && steps % 2 == 0 { KEY_FIRE } else { 0 };
        let mut i = input(key | jump, 0);
        i.dt = 1.0 / 30.0;
        frame(&mut g, &i);
        let air = g.dive.is_some();
        fell = fell || air;
        if fell && !air {
            break;
        }
        aloft += air as u32;
        leant += (g.ch.peek.out != 0.0) as u32;
        torch += (survival(&g).torch != before) as u32;
    }
    (g, (aloft, leant, torch))
}

pub fn run(c: &mut Check) {
    one_pack(c);
    keys(c);
    leaning(c);
    in_the_air(c);
}
