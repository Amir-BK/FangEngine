// Exercise the same placement, hunger, animation, ecosystem and alarm paths as a running life.
use fang::batch::Batch;
use fang::math::Vec3;
use survival::item;
use survival::loot;
use survival::needs::{Consumed, Needs};
use survival::senses::Mind;
use worldgen::furnish::{Piece, OF_SEED};
use worldgen::houseplan::ROOM_KITCHEN;
use worldlib::chunk::WATER_Y;
use worldlib::fauna_sim::{FaunaSim, Sight};
use worldlib::game::SEEDS;
use worldlib::obstacle::{Obstacle, KIND_ROCK};
use worldlib::survive_loot::{room_things, shape, Loot};
use worldlib::walker;
use worldlib::wildlife::{draw_all, goes, Animal, EcoContext, EcoEvents, FireSpot, Threat, Wildlife, BOAR, CROW, DEER, FOX, RABBIT, WOLF};
use worldlib::world::World;

use crate::harness::{frame, input, new_game, survival, survival_mut, Check};

// Every quadruped drawn at 240 moments of a stride, walking and at full speed: what stands on the ground stays where it is while the body
// goes on, no foot goes into the ground, and at any moment of a walk something stands.
fn strides(c: &mut Check) {
    for (kind, name, walk, run) in [
        (DEER, "a deer", 33.0f32, 219.0f32),
        (FOX, "a fox", 22.0, 149.0),
        (RABBIT, "a rabbit", 26.0, 172.0),
        (WOLF, "a wolf", 36.0, 205.0),
        (BOAR, "a boar", 28.0, 168.0),
    ] {
        for speed in [walk, run] {
            let mut a = Animal::new(kind, 0.0, 0.0, 0.0, 3);
            a.yaw = 0.0;
            a.speed = speed;
            a.stride = 0.0;
            let mut far = 0.0;
            let mut old: Vec<Vec3> = Vec::new();
            // (drawn points: y is up, a hundred game units to one)
            let (mut slid, mut stood, mut lowest, mut aloft, mut sound) = (0.0f32, 0u32, 0.0f32, 0u32, true);
            for _ in 0..240 {
                let mut b = Batch::new();
                draw_all(&[a], 0.0, 0.0, &mut b);
                let mut down = 0;
                for (i, v) in b.positions.iter().enumerate() {
                    sound = sound && v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
                    lowest = lowest.min(v.y * 100.0);
                    if v.y < 0.0005 {
                        down += 1;
                        if i < old.len() && old[i].y < 0.0005 {
                            slid += (v.x - old[i].x).abs() * 100.0;
                            stood += 1;
                        }
                    }
                }
                aloft += if down == 0 { 1 } else { 0 };
                old = b.positions;
                far = goes(&mut a, 1.0 / 240.0);
            }
            let part = slid / stood.max(1) as f32 / far;
            c.line(
                sound && stood > 200 && part < 0.05 && lowest > -0.05 && (speed > walk || kind == RABBIT || aloft == 0) && (speed == walk || aloft > 20),
                &format!("{} at {:.0}: what stands goes along by {:.3} of the body's way, no foot deeper than {:.2}, {} of 240 moments in the air", name, speed, part, -lowest, aloft),
            );
        }
    }

    // Crow perched & airborne draws cleanly with finite vertices, and carcass pose draws cleanly on ground.
    let mut crow = Animal::new(CROW, 0.0, 0.0, 0.0, 5);
    let mut b_perched = Batch::new();
    draw_all(&[crow], 0.0, 0.0, &mut b_perched);
    crow.altitude = 180.0;
    crow.stride = 1.1;
    let mut b_flying = Batch::new();
    draw_all(&[crow], 0.0, 0.0, &mut b_flying);
    let mut carc = Animal::new(DEER, 0.0, 0.0, 0.0, 7);
    carc.hp = 0.0;
    let mut b_carc = Batch::new();
    draw_all(&[carc], 0.0, 0.0, &mut b_carc);
    let all_finite = |b: &Batch| b.positions.iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
    c.line(
        all_finite(&b_perched) && b_perched.triangle_count() > 20 && all_finite(&b_flying) && b_flying.triangle_count() > 20 && all_finite(&b_carc) && b_carc.triangle_count() > 100,
        "crow perched/flying and deer carcass pose draw finite meshes",
    );
}

fn provisions(c: &mut Check) {
    let mut pieces = Vec::new();
    for kind in [loot::COUNTER, loot::FRIDGE, loot::SINK, loot::DESK, loot::TV] {
        pieces.push(Piece { kind: kind, floor: 0, room: 0, x: 0.0, y: 0.0, hx: 0.0, hy: 0.0, base: 0.0, height: 0.0, turn: 0, blocks: false, house: 0, tint: 0, state: OF_SEED });
    }
    let mut counts = [0u32; item::COUNT];
    let mut rolled = Vec::new();
    let mut fits = true;
    for house in 0..300 {
        room_things(house, &pieces, 0, 0, ROOM_KITCHEN, &mut rolled);
        for r in rolled.iter() {
            let id = r.stack.item;
            counts[id as usize] += 1;
            let piece = if r.at == loot::NOWHERE { 0 } else { pieces[r.at].kind };
            fits = fits && match id {
                item::JAM | item::TWINE => piece == loot::COUNTER,
                item::CHEESE => piece == loot::FRIDGE,
                item::SOAP => piece == loot::SINK,
                item::BATTERIES => piece == loot::TV,
                item::TAPE => piece == loot::DESK,
                item::MUSHROOMS | item::BERRIES => false,
                _ => true,
            };
        }
    }
    let mut edible = true;
    let mut drawn = true;
    for i in item::BREAD as usize..(item::SOAP as usize + 1) {
        let id = i as u8;
        if id != item::MUSHROOMS && id != item::BERRIES {
            fits = fits && counts[i] > 0;
        }
        let mut b = Batch::new();
        shape(&mut b, 0.0, 0.0, 0.0, 0.4, id);
        drawn = drawn && b.triangle_count() >= 24 && item::find(item::WORDS[i]) == Some(id);
        let mut needs = Needs::new();
        needs.food = 50.0;
        let used = needs.consume(item::def(id));
        if id <= item::MUSHROOMS {
            edible = edible && used == Consumed::Ate && needs.food > 50.0;
        } else {
            edible = edible && used == Consumed::Nothing;
        }
    }
    c.line(fits, "pantry food and supplies match the furniture, wild foods stay outdoors");
    c.line(edible && drawn, "ten new objects have meshes and bag names, only the six foods feed the player");
}

fn flat_paddock(g: &mut worldlib::game::Game) {
    let at = g.world.slot_of(22, 0);
    let slot = &mut g.world.slots[at];
    slot.obs.clear();
    slot.air.clear();
    slot.hn = [5.0; 121];
    slot.lift.clear();
}

fn sight(world: &World, who: u16, x: f64, y: f64, rise: f64) -> Sight {
    Sight { who: who, x: walker::grid(x), y: walker::grid(y), z: walker::grid(world.surface(x, y) + rise), sneaks: false, runs: false, on_foot: true, in_reach: true }
}

// Whom an animal of that kind bites in `steps` steps that is put 40 to the east of the second of two players, who moves `pace` to the west in each, and after how many.
fn bite(world: &World, kind: u8, a: &Sight, at: (f64, f64), rise: f64, reach: bool, pace: f64, steps: u32) -> Option<(u16, u32)> {
    let mut sim = FaunaSim::new(7);
    sim.put(world, kind, at.0 + 40.0, at.1);
    for n in 0..steps {
        let mut b = sight(world, 9, at.0 - pace * n as f64, at.1, rise);
        b.on_foot = false; // (so that no others are laid out round them)
        b.in_reach = reach;
        let mut a = *a;
        a.on_foot = false;
        let got = sim.step(world, &[a, b], &[], n);
        if let Some(who) = got.bitten.first() {
            return Some((*who, n));
        }
    }
    None
}

// The animals of a server (fauna_sim.rs): they live round every player, wherever in the list and on the island each is, and what bites bites the one beside it.
fn several(c: &mut Check) {
    let mut world = World::for_many(SEEDS[walker::SEED], 4);
    world.pictures = false;
    walker::dress(&mut world);
    // two places in the country, far apart: the first two on a coarse grid with dry, open ground
    let mut spots: Vec<(f64, f64)> = Vec::new();
    for n in 0..64 {
        let (cx, cy) = ((n % 8) * 9 - 32, (n / 8) * 9 - 32);
        world.set_eyes(&[[cx, cy]]);
        world.settle(cx, cy, 1);
        let (x, y) = (cx as f64 * 1000.0 + 500.0, cy as f64 * 1000.0 + 500.0);
        let i = match world.get(cx, cy) {
            Some(i) => i,
            None => continue,
        };
        let open = world.slots[i].obs.iter().all(|o| (o.x - x).abs() > 160.0 || (o.y - y).abs() > 160.0);
        let level = [(-120.0, 0.0), (120.0, 0.0), (0.0, 120.0), (0.0, -120.0)].iter().all(|d| (world.surface(x + d.0, y + d.1) - world.surface(x, y)).abs() < 25.0);
        if open && level && world.surface(x, y) > world.water(x, y) + 20.0 {
            spots.push((x, y));
            if spots.len() == 2 {
                break;
            }
        }
    }
    if spots.len() < 2 {
        return c.line(false, "two open places in the country for two players");
    }
    let chunks: Vec<[i32; 2]> = spots.iter().map(|p| [(p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32]).collect();
    world.set_eyes(&chunks);
    for k in chunks.iter() {
        world.settle(k[0], k[1], 2);
    }
    let (a, b) = (sight(&world, 4, spots[0].0, spots[0].1, 0.0), sight(&world, 9, spots[1].0, spots[1].1, 0.0));
    let round = |list: &[Animal], p: (f64, f64)| list.iter().filter(|o| (o.x - p.0).abs() < 3000.0 && (o.y - p.1).abs() < 3000.0).count();
    let mut both = FaunaSim::new(7);
    let mut alone = [FaunaSim::new(7), FaunaSim::new(7)];
    both.step(&world, &[a, b], &[], 1);
    alone[0].step(&world, &[a], &[], 1);
    alone[1].step(&world, &[b], &[], 1);
    let (n, m) = (round(both.animals(), spots[0]), round(both.animals(), spots[1]));
    let same = n == alone[0].animals().len() && m == alone[1].animals().len();
    let mut ids: Vec<u32> = both.animals().iter().map(|o| o.id).collect();
    ids.sort();
    ids.dedup();
    c.line(n > 0 && m > 0 && same && ids.len() == n + m, &format!("two players far apart have animals round them both, as many as each would have alone: {} and {}, none with the number of another", n, m));
    // both live on: the first one's going does not take the other one's animals
    let was: Vec<u32> = both.animals().iter().filter(|o| round(&[**o], spots[1]) == 1).map(|o| o.id).collect();
    let mut kept = true;
    for k in 0..40 {
        both.step(&world, &[b], &[], 2 + k);
        kept = kept && was.iter().all(|id| both.animals().iter().any(|o| o.id == *id));
    }
    c.line(kept && round(both.animals(), spots[0]) == 0, "when the first of them goes, the other one's animals stay, and nobody's go");
    // sixteen who stand together, or have all left but one, do not leave the last with none
    let mut crowd: Vec<Sight> = (0..15).map(|k| sight(&world, 20 + k, spots[0].0 + k as f64 * 10.0, spots[0].1, 0.0)).collect();
    crowd.push(b);
    let mut many = FaunaSim::new(7);
    many.step(&world, &crowd, &[], 1);
    c.line(round(many.animals(), spots[1]) > 0, "the last of sixteen has animals, too");

    for (kind, name) in [(WOLF, "a wolf"), (BOAR, "a boar")] {
        let stands = bite(&world, kind, &a, spots[1], 0.0, true, 0.0, 90);
        let after = stands.map_or(0, |s| s.1);
        let goes = bite(&world, kind, &a, spots[1], 0.0, true, 2.0, 26);
        let above = bite(&world, kind, &a, spots[1], 60.0, true, 0.0, 90);
        let apart = bite(&world, kind, &a, spots[1], 0.0, false, 0.0, 90);
        c.line(stands.map(|s| s.0) == Some(9) && after >= 24 && after < 40, &format!("{} bites the player beside it, not the first of the list, and draws back before: after {} steps", name, after));
        c.line(goes.is_none() && above.is_none() && apart.is_none(), &format!("{} does not bite who has run on by then, stands on another floor, sits in a car or has only just come", name));
        let at = world.slot_of(chunks[1][0], chunks[1][1]);
        let z = world.surface(spots[1].0, spots[1].1);
        world.slots[at].obs.push(Obstacle::circle(KIND_ROCK, spots[1].0 + 20.0, spots[1].1, 4.0, z - 10.0, z + 200.0));
        let behind = bite(&world, kind, &a, spots[1], 0.0, true, 0.0, 26);
        world.slots[at].obs.pop();
        c.line(behind.is_none(), &format!("nor does {} through what stands between", name));
    }
}

pub fn run(c: &mut Check) {
    strides(c);
    provisions(c);
    several(c);
    let mut g = new_game();
    g.teleport(22500.0, 0.0, 0.0);
    frame(&mut g, &input(0, 0));
    let started_on = survival(&g).wildlife.is_on();
    let _ = survival_mut(&mut g).command("animals", "off");
    frame(&mut g, &input(0, 0));
    let turned_off = survival(&g).wildlife.animals.is_empty() && !survival(&g).wildlife.is_on();
    let _ = survival_mut(&mut g).command("animals", "on");
    frame(&mut g, &input(0, 0));
    let back = !survival(&g).wildlife.animals.is_empty() && survival(&g).wildlife.is_on();
    c.line(started_on && turned_off && back, "animals start on by default and animals off/on toggle them");

    let s = survival(&g);
    let mut p = s.player;
    let mut w = Wildlife::new();
    let mut loot = Loot::new(s.seed);
    w.step(&g.world, &p, s.seed, 0.016, false, &mut loot);
    let mut ok = !w.animals.is_empty() && !loot.ground.is_empty();
    for a in w.animals.iter() {
        ok = ok && a.z > WATER_Y && a.z == g.world.footing(a.x, a.y) && !g.world.indoors(a.x, a.y, a.z + 8.0);
    }
    for v in loot.ground.iter() {
        ok = ok && v.z > WATER_Y && (v.stack.item == item::BERRIES || v.stack.item == item::MUSHROOMS);
    }
    c.line(ok, "wildlife and forage placed on dry ground in the countryside");

    // Without animals: exact same forage patches as with them.
    let mut none = Wildlife::without_animals();
    let mut left = Loot::new(s.seed);
    none.step(&g.world, &p, s.seed, 0.016, false, &mut left);
    let same = left.ground.len() == loot.ground.len() && left.ground.iter().zip(loot.ground.iter()).all(|(a, b)| a.x == b.x && a.y == b.y && a.stack.item == b.stack.item);
    c.line(same && none.animals.is_empty(), "without_animals keeps forage patches in the exact same places");

    loot.ground.clear();
    p.x += 12000.0;
    w.step(&g.world, &p, s.seed, 0.016, false, &mut loot);
    p.x -= 12000.0;
    w.step(&g.world, &p, s.seed, 0.016, false, &mut loot);
    c.line(loot.ground.is_empty(), "returning to a picked patch does not replenish it");

    // A level, open test paddock with a single rock directly in the path of a fleeing deer.
    let seed = s.seed;
    flat_paddock(&mut g);
    {
        let at = g.world.slot_of(22, 0);
        g.world.slots[at].obs.push(Obstacle::circle(KIND_ROCK, 22600.0, 500.0, 22.0, 5.0, 39.0));
    }
    p.x = 22260.0;
    p.y = 500.0;
    p.z = 5.0;
    p.sneaking = true;
    w.animals.clear();
    w.animals.push(Animal::new(DEER, 22500.0, 500.0, 5.0, 0));
    w.step(&g.world, &p, seed, 0.016, false, &mut loot);
    let quiet = w.animals[0].alarm == 0.0;
    let mut avoided = true;
    for i in 0..54 {
        w.step(&g.world, &p, seed, 0.016, i == 0, &mut loot);
        let a = w.animals[0];
        let dx = a.x - 22600.0;
        let dy = a.y - 500.0;
        avoided = avoided && dx * dx + dy * dy >= 43.0 * 43.0;
    }
    let deer = w.animals[0];
    c.line(quiet && deer.alarm > 0.0 && deer.x > 22540.0 && avoided, "a deer ignores a distant sneak, bolts at a shot and keeps clear of a rock");

    // Clear the rock for ecosystem interaction tests.
    flat_paddock(&mut g);
    p.x = 22100.0;
    p.y = 720.0;
    p.z = 5.0;
    p.sneaking = true;

    // 1. Fox chases and catches a rabbit into a carcass.
    w.animals.clear();
    w.animals.push(Animal::new(FOX, 22450.0, 720.0, 5.0, 0));
    w.animals.push(Animal::new(RABBIT, 22680.0, 720.0, 5.0, 0));
    for _i in 0..24 {
        w.step(&g.world, &p, seed, 0.016, false, &mut loot);
    }
    let mut b = Batch::new();
    w.draw(22000.0, 0.0, &mut b);
    let chased = w.animals[0].x > 22470.0 && w.animals[1].x > 22700.0 && w.animals[1].alarm > 0.0 && b.triangle_count() > 200;
    // Place fox within bite range of a rabbit to verify kill -> carcass.
    w.animals.clear();
    let mut fox = Animal::new(FOX, 22500.0, 500.0, 5.0, 1);
    fox.id = 1;
    let mut rabbit = Animal::new(RABBIT, 22524.0, 500.0, 5.0, 2);
    rabbit.id = 2;
    w.animals.push(fox);
    w.animals.push(rabbit);
    let mut ev = EcoEvents::new();
    w.step_eco(&g.world, &p, seed, 0.05, &EcoContext::quiet(false, [p.x, p.y, p.z]), &mut loot, &mut ev);
    let fox_killed = w.animals.len() == 2 && !w.animals[1].alive() && w.animals[0].feeding > 0.0;
    c.line(chased && fox_killed, "a fox chases a rabbit, kills it into a carcass and feeds");

    // 2. Wolf pack hunts deer down to a carcass, and wolf flees from a lit campfire.
    p.x = 21700.0;
    w.animals.clear();
    let mut deer_prey = Animal::new(DEER, 22500.0, 500.0, 5.0, 3);
    deer_prey.id = 10;
    deer_prey.hp = 25.0; // weakened for quick deterministic kill check
    w.animals.push(deer_prey);
    for k in 0..2u32 {
        let mut wolf = Animal::new(WOLF, 22470.0 - k as f64 * 10.0, 500.0 + k as f64 * 8.0, 5.0, 4 + k);
        wolf.id = 11 + k;
        wolf.group = 5;
        w.animals.push(wolf);
    }
    let night_ctx = EcoContext { hour: 21.0, rain: 0.0, shot: false, shot_at: [p.x, p.y, p.z], zombies: &[], zombie_bodies: &[], fires: &[] };
    for _ in 0..8 {
        ev.clear();
        w.step_eco(&g.world, &p, seed, 0.05, &night_ctx, &mut loot, &mut ev);
    }
    let wolf_killed_deer = !w.animals[0].alive();

    // Wolf flees lit campfire.
    w.animals.clear();
    let mut lone_wolf = Animal::new(WOLF, 22500.0, 500.0, 5.0, 9);
    lone_wolf.id = 20;
    w.animals.push(lone_wolf);
    let fire = [FireSpot { x: 22400.0, y: 500.0, z: 5.0 }];
    let fire_ctx = EcoContext { hour: 21.0, rain: 0.0, shot: false, shot_at: [p.x, p.y, p.z], zombies: &[], zombie_bodies: &[], fires: &fire };
    for _ in 0..20 {
        ev.clear();
        w.step_eco(&g.world, &p, seed, 0.05, &fire_ctx, &mut loot, &mut ev);
    }
    let wolf_fears_fire = w.animals[0].alarm > 0.0 && w.animals[0].x > 22550.0;
    c.line(wolf_killed_deer && wolf_fears_fire, "a wolf pack kills a deer into a carcass and flees a lit campfire");

    // 3. Wild boar charges a player nearby and deals a hit.
    w.animals.clear();
    let mut boar = Animal::new(BOAR, 22500.0, 500.0, 5.0, 11);
    boar.id = 30;
    w.animals.push(boar);
    p.x = 22460.0;
    p.y = 500.0;
    p.sneaking = false;
    let mut boar_hit = false;
    for _ in 0..20 {
        ev.clear();
        w.step_eco(&g.world, &p, seed, 0.05, &EcoContext::quiet(false, [p.x, p.y, p.z]), &mut loot, &mut ev);
        if !ev.player_hits.is_empty() {
            boar_hit = true;
            break;
        }
    }
    c.line(boar_hit && w.animals[0].anger > 0.0, "a cornered boar charges the player and lands an attack");

    // 4. Crows circle above a carcass and flush noisily at a shot.
    w.animals.clear();
    let mut dead_deer = Animal::new(DEER, 22500.0, 500.0, 5.0, 12);
    dead_deer.id = 40;
    dead_deer.hp = 0.0;
    let mut crow = Animal::new(CROW, 22480.0, 520.0, 5.0, 13);
    crow.id = 41;
    crow.altitude = 0.0;
    w.animals.push(dead_deer);
    w.animals.push(crow);
    p.x = 22100.0;
    p.sneaking = true;
    let calm_ctx = EcoContext::quiet(false, [p.x, p.y, p.z]);
    for _ in 0..40 {
        ev.clear();
        w.step_eco(&g.world, &p, seed, 0.05, &calm_ctx, &mut loot, &mut ev);
    }
    let circling = w.animals[1].altitude > 100.0;
    ev.clear();
    w.step_eco(&g.world, &p, seed, 0.05, &EcoContext::quiet(true, [p.x, p.y, p.z]), &mut loot, &mut ev);
    let flushed = w.animals[1].alarm > 0.0 && !ev.noises.is_empty();
    c.line(circling && flushed, "a crow climbs to circle a carcass and flushes noisily at a shot");

    // 5. Wildlife <-> Zombie: deer flees zombie, idle zombie investigates and strikes deer.
    w.animals.clear();
    let mut z_deer = Animal::new(DEER, 22500.0, 500.0, 5.0, 14);
    z_deer.id = 50;
    w.animals.push(z_deer);
    let threat = [Threat { x: 22460.0, y: 500.0, z: 5.0, kind: 0 }];
    let z_ctx = EcoContext { hour: 12.0, rain: 0.0, shot: false, shot_at: [p.x, p.y, p.z], zombies: &threat, zombie_bodies: &[], fires: &[] };
    ev.clear();
    w.step_eco(&g.world, &p, seed, 0.05, &z_ctx, &mut loot, &mut ev);
    let deer_flees_z = w.animals[0].alarm > 0.0;

    let foes = &mut survival_mut(&mut g).foes;
    foes.list.clear();
    let zid = foes.spawn(survival::foe::WALKER, 22475.0, 500.0, 5.0, 0.0, Mind::Idle, false);
    let mut near_deer = Animal::new(DEER, 22500.0, 500.0, 5.0, 15);
    near_deer.id = 51;
    let hp_before = near_deer.hp;
    let mut list = [near_deer];
    foes.notice_wildlife(&mut list, 0.05);
    let z_reacted = foes.list.iter().any(|z| z.id == zid && z.mind == Mind::Investigate) && list[0].hp < hp_before;
    c.line(deer_flees_z && z_reacted, "a deer flees a zombie and an idle zombie investigates and strikes a nearby deer");

    // 6. New items (RAW_MEAT, COOKED_MEAT, PELT): names, shapes >= 24 tris, COOKED_MEAT feeds more and heals.
    let mut items_ok = true;
    for id in [item::RAW_MEAT, item::COOKED_MEAT, item::PELT] {
        let mut bm = Batch::new();
        let has_shape = worldlib::survive_loot::shaped(&mut bm, 0.0, 0.0, 0.0, 0.3, id);
        items_ok = items_ok && has_shape && bm.triangle_count() >= 24 && item::find(item::WORDS[id as usize]) == Some(id);
    }
    let mut n_raw = Needs::new();
    n_raw.food = 20.0;
    let raw_ate = n_raw.consume(item::def(item::RAW_MEAT)) == Consumed::Ate;
    let mut n_cook = Needs::new();
    n_cook.food = 20.0;
    n_cook.health = 50.0;
    let cook_ate = n_cook.consume(item::def(item::COOKED_MEAT)) == Consumed::Ate;
    c.line(
        items_ok && raw_ate && cook_ate && n_cook.food > n_raw.food && n_cook.health > 50.0,
        "raw_meat, cooked_meat, pelt have shapes and names; cooked meat feeds more and heals",
    );

    // 7. Hunting: rifle ray_hit + melee_hit damage/kill animals into carcasses.
    let mut hg = new_game();
    hg.teleport(22500.0, 500.0, 0.0);
    flat_paddock(&mut hg);
    frame(&mut hg, &input(0, 0));
    {
        let sv = survival_mut(&mut hg);
        sv.wildlife.set_on(true);
        let mut h_deer = Animal::new(DEER, 22620.0, 500.0, sv.player.z, 21);
        h_deer.id = 101;
        let mut h_rab = Animal::new(RABBIT, 22540.0, 500.0, sv.player.z, 22);
        h_rab.id = 102;
        sv.wildlife.animals.push(h_deer);
        sv.wildlife.animals.push(h_rab);
        let ray = sv.wildlife.ray_hit([sv.player.x, sv.player.y, sv.player.z + 25.0], [1.0, 0.0, 0.0], 500.0);
        let mut killed = false;
        if let Some((idx, _, _)) = ray {
            killed = sv.hurt_animal(idx, 100.0, [22620.0, 500.0, sv.player.z + 20.0]);
        }
        let rab_hit = sv.wildlife.melee_hit(sv.player.x, sv.player.y, sv.player.z, 1.0, 0.0, survival::weapon::BAT);
        let mut rab_killed = false;
        if let Some((ri, _)) = rab_hit {
            rab_killed = sv.hurt_animal(ri, 50.0, [22540.0, 500.0, sv.player.z + 5.0]);
        }
        c.line(ray.is_some() && killed && rab_hit.is_some() && rab_killed, "hunting ray_hit and melee_hit kill deer and rabbit into carcasses");
    }

    // 8. Field-dressing: faster with a blade, yields 3 RAW_MEAT + 2 PELT from a deer carcass.
    {
        let mut dg = new_game();
        dg.teleport(22500.0, 500.0, 0.0);
        flat_paddock(&mut dg);
        frame(&mut dg, &input(0, 0));
        {
            let sv = survival_mut(&mut dg);
            sv.bag.clear();
            sv.bag.add(item::HIKING_PACK, 1);
            let bare_time = survival::fauna::dress_seconds(sv.has_blade());
            sv.bag.add(item::KNIFE, 1);
            let blade_time = survival::fauna::dress_seconds(sv.has_blade());
            sv.wildlife.animals.clear();
            let mut d_carc = Animal::new(DEER, sv.player.x + 40.0, sv.player.y, sv.player.z, 31);
            d_carc.id = 201;
            d_carc.hp = 0.0;
            sv.wildlife.animals.push(d_carc);
            sv.dress_start(201);
            assert!(blade_time < bare_time);
        }
        for _ in 0..160 {
            frame(&mut dg, &input(fang::host::KEY_E, 0));
            if survival(&dg).bag.count(item::RAW_MEAT) >= 3 {
                break;
            }
        }
        let sv = survival(&dg);
        let dressed = sv.wildlife.animals.iter().any(|a| a.id == 201 && a.dressed);
        c.line(
            dressed && sv.bag.count(item::RAW_MEAT) == 3 && sv.bag.count(item::PELT) == 2,
            "field-dressing a deer carcass with a knife yields 3 raw meat and 2 pelt",
        );
    }

    // 9. Campfire cooking: holding E at a lit campfire with RAW_MEAT yields COOKED_MEAT + MeatCooked event + noise.
    {
        let mut cg = new_game();
        cg.teleport(22500.0, 500.0, 0.0);
        flat_paddock(&mut cg);
        frame(&mut cg, &input(0, 0));
        {
            let sv = survival_mut(&mut cg);
            sv.bag.clear();
            sv.bag.add(item::HIKING_PACK, 1);
            sv.bag.add(item::RAW_MEAT, 1);
            sv.craft.props.clear();
            let fx = -(fang::math::sin(sv.gaze) as f64);
            let fy = -(fang::math::cos(sv.gaze) as f64);
            sv.craft.props.push(worldlib::survive_craft::CraftProp {
                id: 700,
                kind: survival::craft::PROP_CAMPFIRE,
                x: sv.player.x + fx * 45.0,
                y: sv.player.y + fy * 45.0,
                z: sv.player.z,
                yaw: sv.gaze,
                age: 0.0,
                hp: 10.0,
                on: true,
            });
        }
        let mut cooked_ev = false;
        let mut noise_emitted = false;
        // First frame acquires target_prop and starts cooking on KEY_E press; hold until done.
        frame(&mut cg, &input(0, 0));
        for _ in 0..240 {
            frame(&mut cg, &input(fang::host::KEY_E, 0));
            if survival(&cg).events.iter().any(|e| e.kind == worldlib::survive::EventKind::MeatCooked) {
                cooked_ev = true;
            }
            if !survival(&cg).foes.noises.is_empty() {
                noise_emitted = true;
            }
            if survival(&cg).bag.count(item::COOKED_MEAT) >= 1 {
                break;
            }
        }
        let sv = survival(&cg);
        c.line(
            cooked_ev && noise_emitted && sv.bag.count(item::RAW_MEAT) == 0 && sv.bag.count(item::COOKED_MEAT) == 1,
            "holding E at a lit campfire cooks raw meat into cooked meat and emits a noise lure",
        );
    }

    // 10. Rabbit snare: snaps when a rabbit runs into it, E collects 1 RAW_MEAT + 1 PELT and resets.
    {
        let mut sg = new_game();
        sg.teleport(22500.0, 500.0, 0.0);
        flat_paddock(&mut sg);
        frame(&mut sg, &input(0, 0));
        {
            let sv = survival_mut(&mut sg);
            sv.bag.clear();
            sv.bag.add(item::HIKING_PACK, 1);
            sv.craft.props.clear();
            sv.wildlife.animals.clear();
            let fx = -(fang::math::sin(sv.gaze) as f64);
            let fy = -(fang::math::cos(sv.gaze) as f64);
            let sx = sv.player.x + fx * 45.0;
            let sy = sv.player.y + fy * 45.0;
            sv.craft.props.push(worldlib::survive_craft::CraftProp {
                id: 800,
                kind: survival::craft::PROP_SNARE,
                x: sx,
                y: sy,
                z: sv.player.z,
                yaw: sv.gaze,
                age: 0.0,
                hp: 4.0,
                on: false,
            });
            let mut r = Animal::new(RABBIT, sx + 5.0, sy + 5.0, sv.player.z, 41);
            r.id = 301;
            sv.wildlife.animals.push(r);
        }
        frame(&mut sg, &input(0, 0));
        let sprung = survival(&sg).craft.props.iter().any(|p| p.id == 800 && p.on)
            && survival(&sg).events.iter().any(|e| e.kind == worldlib::survive::EventKind::SnareSprung);
        frame(&mut sg, &input(fang::host::KEY_E, 0));
        let sv = survival(&sg);
        let reset = sv.craft.props.iter().any(|p| p.id == 800 && !p.on);
        c.line(
            sprung && reset && sv.bag.count(item::RAW_MEAT) == 1 && sv.bag.count(item::PELT) == 1,
            "rabbit snare snaps on a rabbit, and E collects raw meat and pelt and resets it",
        );
    }
}
