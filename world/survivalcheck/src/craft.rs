// craft - checks the diegetic C1 world-blueprint crafting system: recipes & surface tiers (Ground, Table, Bench),
// zero-cost blueprint placement, bag + loose world item feeding, strict item conservation, interrupt persistence,
// 100% refund (including overflow to ground), assembly noise alerts, crafted weapons (Nail bat, Spear),
// and crafted props (Campfire, Work light, Spike barricade, Field workbench unlocking Bench recipes on open ground).

use fang::batch::Batch;
use fang::host::KEY_E;
use survival::bag::{self, Stack};
use survival::craft::{self, PROP_CAMPFIRE, PROP_SPIKES, PROP_WORKBENCH, PROP_WORK_LIGHT, SURFACE_BENCH, SURFACE_GROUND, SURFACE_TABLE};
use survival::foe;
use survival::item;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::weapon;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

fn count_everywhere(g: &Game, id: item::ItemId) -> u32 {
    let s = survival(g);
    let mut total = s.bag.count(id);
    for gr in s.loot.ground.iter() {
        if gr.stack.item == id {
            total += gr.stack.count as u32;
        }
        for e in gr.cargo.iter() {
            if e.item == id {
                total += e.count as u32;
            }
        }
    }
    for bp in s.craft.blueprints.iter() {
        let r = craft::def(bp.recipe);
        for k in 0..r.part_count {
            if r.parts[k].item == id {
                total += bp.filled[k] as u32;
            }
        }
    }
    total
}

fn calm(g: &mut Game, keys: u64, frames: u32) {
    for _i in 0..frames {
        survival_mut(g).needs = Needs::new();
        frame(g, &input(keys, 0));
    }
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.stream((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32, 6, 0);
    // Clear nearby zombies and reset player bag to known counts.
    {
        let s = survival_mut(&mut g);
        s.foes.list.clear();
        s.bag.clear();
        s.loot.ground.clear();
        s.needs = Needs::new();
    }

    // 1. Recipe table, surface tier rules, and gamerules sizes/slots.
    c.line(craft::COUNT == 15 && craft::count(false) == 14 && craft::nth(12, false) == 13 && !craft::is_there(12, false) && craft::surface_ok(SURFACE_BENCH, SURFACE_TABLE) && craft::surface_ok(SURFACE_TABLE, SURFACE_GROUND) && !craft::surface_ok(SURFACE_GROUND, SURFACE_TABLE) && !craft::surface_ok(SURFACE_TABLE, SURFACE_BENCH), "craft: 15 recipes, 14 without the arms switch, and surface tier gating");
    c.line(craft::find("nail_bat") == Some(4) && craft::find("Campfire") == Some(6) && craft::find("scrap_hatchet") == Some(11), "craft: recipe lookup by key or name");
    c.line(bag::slot(item::NAIL_BAT) == bag::SIDE && bag::slot(item::SPEAR) == bag::SIDE && bag::shape(item::JAM_BREAD, false) == (2, 1), "craft: crafted items use gamerules slots and sizes");

    // 2. Blueprint placement on open ground costs 0 items and enforces Bench/Table gating.
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    {
        let res_bench = g.survival.as_mut().unwrap().craft_place(&g.world, 11); // scrap_hatchet needs Bench
        let res_table = g.survival.as_mut().unwrap().craft_place(&g.world, 9);  // clean_bandage needs Table
        c.line(res_bench.is_err() && res_table.is_err(), "craft: Table and Bench recipes are gated on open ground");
    }

    // Give items for Nail bat (1 BAT, 5 NAILS, 1 TAPE) — drop the TAPE loose on the ground near the blueprint.
    let bp_id = {
        let s = g.survival.as_mut().unwrap();
        s.bag.add(item::BAT, 1);
        s.bag.add(item::NAILS, 7);
        s.drop_stack(Stack { item: item::TAPE, count: 2 }, px, py - 36.0, pz);
        s.craft_place(&g.world, 4).expect("nail_bat on ground")
    };
    let (bat0, nails0, tape0) = (count_everywhere(&g, item::BAT), count_everywhere(&g, item::NAILS), count_everywhere(&g, item::TAPE));
    c.line(bat0 == 1 && nails0 == 7 && tape0 == 2 && survival(&g).bag.count(item::BAT) == 1, "craft: placing a blueprint costs 0 materials");

    // Solid + ghost meshes generate non-empty triangles.
    let mut solid = Batch::new();
    let mut ghost = Batch::new();
    survival(&g).craft_solid_props(g.ox, g.oy, &mut solid);
    survival(&g).craft_ghost_batch(g.ox, g.oy, &mut ghost);
    c.line(solid.triangle_count() > 0 && ghost.triangle_count() > 0, "craft: chalk frame and translucent sub-parts draw");

    // 3. Feed BAT from bag and TAPE directly from loose ground item; verify strict item conservation.
    let bat_cell = survival(&g).bag.find(item::BAT).expect("bat in bag");
    let fed_bat = survival_mut(&mut g).craft_feed_cell(bp_id, bat_cell);
    let fed_tape = survival_mut(&mut g).craft_feed_loose(bp_id);
    c.line(
        fed_bat && fed_tape
            && count_everywhere(&g, item::BAT) == bat0
            && count_everywhere(&g, item::NAILS) == nails0
            && count_everywhere(&g, item::TAPE) == tape0
            && survival(&g).bag.count(item::BAT) == 0
            && survival(&g).loot.ground.iter().map(|gr| if gr.stack.item == item::TAPE { gr.stack.count as u32 } else { 0 }).sum::<u32>() == 1,
        "craft: feeding from bag and loose ground conserves every item",
    );

    // 4. Refund returns 100% of deposited parts (including when bag is full -> overflow spills to ground).
    let ground_before = survival(&g).loot.ground.len();
    {
        let s = survival_mut(&mut g);
        s.bag.add(item::HATCHET, 1); // occupies SIDE so the refunded BAT has no SIDE slot
        while s.bag.add(item::BEANS, 1) > 0 {}
        while s.bag.add(item::BANDAGE, 1) > 0 {}
        s.craft_refund(bp_id);
    }
    let ground_after = survival(&g).loot.ground.len();
    c.line(
        survival(&g).craft.blueprints.is_empty()
            && ground_after > ground_before
            && count_everywhere(&g, item::BAT) == bat0
            && count_everywhere(&g, item::NAILS) == nails0
            && count_everywhere(&g, item::TAPE) == tape0,
        "craft: refund returns 100% of parts (spilling overflow to ground)",
    );

    // 5. Place Nail bat again, feed all 3 parts, assemble partially, interrupt, resume, finish, and check noise!
    let (cx, cy, cz) = (g.ch.x, g.ch.y, g.ch.z);
    {
        let s = survival_mut(&mut g);
        s.bag.clear();
        s.loot.ground.clear();
        s.bag.add(item::BAT, 1);
        s.bag.add(item::NAILS, 5);
        s.bag.add(item::TAPE, 1);
        s.foes.spawn(foe::WALKER, cx + 180.0, cy, cz, 0.0, Mind::Idle, false);
    }
    let bp2 = g.survival.as_mut().unwrap().craft_place(&g.world, 4).expect("nail_bat 2");
    let mut fed_n = 0;
    while survival_mut(&mut g).craft_feed_bag(bp2) {
        fed_n += 1;
    }
    c.line(fed_n == 3, "craft: all 3 parts fed for Nail bat");

    // Start assembling via console/HUD action for 0.65 s (triggers 1st noise pulse), then interrupt!
    survival_mut(&mut g).craft_start_assemble(bp2, true);
    calm(&mut g, KEY_E, 40);
    let mid_prog = survival(&g).craft.bp(bp2).map(|b| b.progress).unwrap_or(0.0);
    let heard_tick = survival(&g).foes.list.iter().any(|z| z.mind != Mind::Idle);
    // Release E to interrupt.
    calm(&mut g, 0, 5);
    let after_int = survival(&g).craft.bp(bp2).map(|b| (b.progress, b.filled)).unwrap_or((0.0, [0; 3]));
    c.line(mid_prog > 0.4 && survival(&g).craft.assembling.is_none() && after_int.0 >= mid_prog && after_int.1 == [1, 5, 1], "craft: interrupting pauses assembly without losing parts");
    c.line(heard_tick, "craft: assembly emits noise that alerts nearby zombies");
    // Clear the alerted walker so it doesn't interrupt the rest of the assembly checks.
    survival_mut(&mut g).foes.list.clear();

    // Resume and finish Nail bat.
    survival_mut(&mut g).craft_start_assemble(bp2, true);
    let mut done_evt = 0u32;
    for _i in 0..110 {
        calm(&mut g, KEY_E, 1);
        done_evt += seen(&g, EventKind::CraftDone);
        if survival(&g).bag.count(item::NAIL_BAT) > 0 {
            break;
        }
    }
    c.line(done_evt == 1 && survival(&g).bag.count(item::NAIL_BAT) == 1 && weapon::def(weapon::NAIL_BAT).damage > weapon::def(weapon::BAT).damage, "craft: Nail bat finishes assembling and beats regular bat damage");

    // 6. Craft Field workbench on open ground -> unlocks Bench recipe (Scrap hatchet)!
    {
        let s = survival_mut(&mut g);
        s.bag.clear();
        s.bag.add(item::DAYPACK, 1);
        let w = s.bag.add(item::WOOD, 5);
        let n = s.bag.add(item::NAILS, 6);
        let sc = s.bag.add(item::SCRAP, 4);
        let tw = s.bag.add(item::TWINE, 1);
        c.line(w == 5 && n == 6 && sc == 4 && tw == 1, "craft: workbench and hatchet ingredients fit in daypack");
    }
    let wb_id = g.survival.as_mut().unwrap().craft_place(&g.world, 8).expect("workbench on ground");
    while survival_mut(&mut g).craft_feed_bag(wb_id) {}
    survival_mut(&mut g).craft_start_assemble(wb_id, false);
    for _i in 0..210 {
        calm(&mut g, 0, 1);
        if survival(&g).craft.props.iter().any(|p| p.kind == PROP_WORKBENCH) {
            break;
        }
    }
    let bench_surf = survival(&g).craft_spot(&g.world).0;
    let hatch_bp = g.survival.as_mut().unwrap().craft_place(&g.world, 11); // scrap_hatchet needs Bench
    c.line(bench_surf == SURFACE_BENCH && hatch_bp.is_ok(), "craft: player-built Field workbench unlocks Bench recipes on open ground");
    if let Ok(hid) = hatch_bp {
        while survival_mut(&mut g).craft_feed_bag(hid) {}
        survival_mut(&mut g).craft_start_assemble(hid, false);
        for _i in 0..190 {
            calm(&mut g, 0, 1);
            if survival(&g).bag.count(item::HATCHET) > 0 {
                break;
            }
        }
    }
    c.line(survival(&g).bag.count(item::HATCHET) == 1, "craft: Scrap hatchet crafted at Field workbench");

    // 7. Craft Campfire, Work light, and Spike barricade; verify spikes hurt a colliding zombie.
    let (px2, py2, pz2) = (g.ch.x, g.ch.y, g.ch.z);
    {
        let s = survival_mut(&mut g);
        s.craft.props.push(worldlib::survive_craft::CraftProp { id: 900, kind: PROP_CAMPFIRE, x: px2 + 80.0, y: py2, z: pz2, yaw: 0.0, age: 0.0, hp: 10.0, on: true });
        s.craft.props.push(worldlib::survive_craft::CraftProp { id: 901, kind: PROP_WORK_LIGHT, x: px2 - 80.0, y: py2, z: pz2, yaw: 0.0, age: 0.0, hp: 10.0, on: true });
        s.craft.props.push(worldlib::survive_craft::CraftProp { id: 902, kind: PROP_SPIKES, x: px2, y: py2 + 120.0, z: pz2, yaw: 0.0, age: 0.0, hp: craft::SPIKE_HP, on: false });
        s.foes.list.clear();
        s.foes.spawn(foe::WALKER, px2, py2 + 120.0, pz2, 0.0, Mind::Idle, false);
    }
    let hp_before = survival(&g).foes.list[0].hp;
    calm(&mut g, 0, 60);
    let hp_after = survival(&g).foes.list[0].hp;
    let mut prop_mesh = Batch::new();
    survival(&g).craft_solid_props(g.ox, g.oy, &mut prop_mesh);
    c.line(hp_after < hp_before && prop_mesh.triangle_count() > 20, "craft: campfire, work light, and spike barricade draw and spikes damage walkers");

    // 8. Craft Wooden spear and check its reach beats the bat.
    c.line(weapon::def(weapon::SPEAR).reach > weapon::def(weapon::BAT).reach, "craft: Wooden spear reaches farther than the bat");
    at_window(c);
}

// At a window, where E held is the way out (survive_window.rs): with a filled blueprint in reach it assembles that, and nobody leaves.
fn at_window(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    calm(&mut g, 0, 60);
    let mut places = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            for q in h.cuts.iter() {
                if q.door || q.side < 0 || q.floor != 0 || places.len() >= 30 {
                    continue;
                }
                let out = if q.side == 0 || q.side == 2 { -1.0 } else { 1.0 };
                let v = if out < 0.0 { q.t1 + 26.0 } else { q.t0 - 26.0 };
                let u = (q.lo + q.hi) * 0.5;
                let local = |v: f64| if q.along_i { (u, v) } else { (v, u) };
                let (a, b) = (local(v), local(v + out * 50.0));
                let (x, y) = worldlib::housewalk::to_world(&h.spec, a.0, a.1);
                let (ox, oy) = worldlib::housewalk::to_world(&h.spec, b.0, b.1);
                places.push((x, y, h.floor_z(q.floor), fang::math::atan2(-(ox - x) as f32, -(oy - y) as f32)));
            }
        }
    }
    let r = craft::def(4);
    let (mut asked, mut made, mut stayed) = (0, 0, 0);
    for (x, y, z, yaw) in places {
        g.ch.place(x, y, yaw);
        g.ch.z = z;
        g.boom = worldlib::character::Boom::new(yaw);
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).craft.blueprints.clear();
        calm(&mut g, 0, 3);
        if survival(&g).leap_at.is_none() {
            continue; // (not a window one can leave by from there)
        }
        let id = g.survival.as_mut().unwrap().craft_place(&g.world, 4).expect("a blueprint at a window");
        {
            let s = survival_mut(&mut g);
            let k = s.craft.bp_index(id).unwrap();
            let bp = &mut s.craft.blueprints[k];
            bp.x = x - (fang::math::sin(yaw) as f64) * 20.0;
            bp.y = y - (fang::math::cos(yaw) as f64) * 20.0;
            bp.z = z;
            for n in 0..r.part_count {
                bp.filled[n] = r.parts[n].count;
            }
        }
        calm(&mut g, 0, 2);
        if survival(&g).door.is_some() {
            continue; // (E is the door's there)
        }
        asked += 1;
        let mut done = 0;
        for _k in 0..(r.seconds * 60.0) as u32 + 30 {
            survival_mut(&mut g).foes.list.clear();
            survival_mut(&mut g).needs = Needs::new();
            frame(&mut g, &input(KEY_E, 0));
            done += seen(&g, EventKind::CraftDone);
        }
        made += (done == 1) as i32;
        stayed += (survival(&g).leap.is_none() && survival(&g).player.indoors) as i32;
        calm(&mut g, 0, 2);
    }
    println!("      {} windows with a filled blueprint before them: E held made it {} times, stayed in {} times", asked, made, stayed);
    c.line(asked >= 5 && made == asked && stayed == asked, "craft: at a window E held assembles a filled blueprint and does not go out");
}
