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
use worldlib::obstacle::{Obstacle, KIND_ROCK};
use worldlib::survive_loot::{room_things, shape, Loot};
use worldlib::wildlife::{draw_all, goes, Animal, EcoContext, EcoEvents, FireSpot, Threat, Wildlife, BOAR, CROW, DEER, FOX, RABBIT, WOLF};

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

pub fn run(c: &mut Check) {
    strides(c);
    provisions(c);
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
}
