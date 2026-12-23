// island - checks island mode in survival: default on, toggling off/on, dry spawn, sea in all 8 directions,
// multiple towns (including west of LAND_MIN_X) and an airfield inside the coast, mountains tapering to zero at
// the shore, shallow surf walkable vs deep sea blocking, and farmap ocean height/water agreement.

use worldgen::biome::{biome_weights, field_weights, DESERT};
use worldgen::hash::Seed;
use worldgen::island;
use worldgen::relief;
use worldgen::upland;
use worldgen::roads::{organic_radius, town_at, LAND_MIN_X, OMT_F};
use worldgen::water::{cos64, sin64};
use worldgen::zones::{lake_for_region, spot_biome, REGION};
use worldlib::chunk::WATER_Y;
use worldlib::farmap::FarBaker;
use worldlib::game::{Game, SEEDS};
use worldlib::obstacle::Obstacle;

use crate::harness::{new_game, Check};

const PI: f64 = 3.141592653589793;

pub fn run(c: &mut Check) {
    // 1. Default on in survival
    let mut g = new_game();
    c.line(g.world.island == island::DEFAULT_RADIUS && g.world.seed.island == island::DEFAULT_RADIUS, "survival enables island mode by default");

    // 2. Toggle off and back on
    g.set_island(0);
    let off_ok = g.world.island == 0 && g.world.seed.island == 0;
    g.set_island(island::DEFAULT_RADIUS);
    let on_ok = g.world.island == island::DEFAULT_RADIUS && g.world.seed.island == island::DEFAULT_RADIUS;
    c.line(off_ok && on_ok, "set_island toggles off and back on cleanly");

    // 3. Spawn is dry land well inland
    let spawn_cd = island::coast_dist(&g.world.seed, 0.0, 0.0);
    let spawn_y = g.world.footing(0.0, 0.0);
    c.line(spawn_cd > 100_000.0 && spawn_y >= 0.0, "spawn is dry land well inside the island coast");

    // 4. Eight compass directions out at sea: underwater, empty chunks, no towns, no lakes
    let mut sea_ok = true;
    let seed = g.world.seed;
    for k in 0..8 {
        let ang = (k as f64) * PI * 0.25;
        let ux = cos64(ang);
        let uy = sin64(ang);
        let sr = island::shore_on_ray(&seed, ux, uy);
        let sx = ux * (sr + 8000.0);
        let sy = uy * (sr + 8000.0);
        let cd = island::coast_dist(&seed, sx, sy);
        if cd >= 0.0 {
            sea_ok = false;
        }
        let cx = (sx / 1000.0).floor() as i32;
        let cy = (sy / 1000.0).floor() as i32;
        g.world.stream(cx, cy, 0, 0);
        if g.world.surface(sx, sy) >= WATER_Y {
            sea_ok = false;
        }
        if let Some(slot) = g.world.get(cx, cy) {
            if !g.world.slots[slot].obs.is_empty() || !g.world.slots[slot].lots.is_empty() {
                sea_ok = false;
            }
        } else {
            sea_ok = false;
        }
        let rx = (sx / REGION).floor() as i32;
        let ry = (sy / REGION).floor() as i32;
        if lake_for_region(&seed, rx, ry).is_some() {
            sea_ok = false;
        }
    }
    let mut sea_towns = 0u32;
    let mut island_towns = 0u32;
    let mut west_town = false;
    let mut q_mask = 0u32;
    for ty in -7..8 {
        for tx in -7..8 {
            let t = town_at(&seed, tx, ty);
            if !t.ok {
                continue;
            }
            let x = (t.cx as f64) * OMT_F;
            let y = (t.cy as f64) * OMT_F;
            if island::coast_dist(&seed, x, y) < island::BEACH {
                sea_towns += 1;
            } else {
                island_towns += 1;
                if x < LAND_MIN_X {
                    west_town = true;
                }
                let qx = if x >= 0.0 { 1 } else { 0 };
                let qy = if y >= 0.0 { 2 } else { 0 };
                q_mask |= 1 << (qx + qy);
            }
        }
    }
    c.line(sea_ok && sea_towns == 0, "all 8 sea directions are empty ocean with no towns or lakes");
    c.line(island_towns >= 6 && q_mask == 15 && west_town, "multiple towns across all quadrants including west of LAND_MIN_X");

    // 5. At least one airfield on the island
    let af_ok = match g.world.airfield_near(0.0, 0.0) {
        Some(af) => af.ok && island::coast_dist(&seed, af.cx, af.cy) > island::BEACH,
        None => false,
    };
    c.line(af_ok, "airfield places cleanly on the island");

    // 6. Relief mountains inside the island, strictly zero at coast and sea
    let mut rg = Game::with_options(6, true, true, true);
    rg.enable_survival();
    let rseed = rg.world.seed;
    let mut max_h = 0.0f64;
    let mut coast_zero = true;
    for k in 0..16 {
        let ang = (k as f64) * PI * 0.125;
        let ux = cos64(ang);
        let uy = sin64(ang);
        let sr = island::shore_on_ray(&rseed, ux, uy);
        let mut d = 35_000.0;
        while d < sr - 20_000.0 {
            let h = relief::height(&rseed, ux * d, uy * d);
            if h > max_h {
                max_h = h;
            }
            d += 8000.0;
        }
        for off in [150.0, 2000.0, 8000.0] {
            let px = ux * (sr + off);
            let py = uy * (sr + off);
            if relief::height(&rseed, px, py) != 0.0 {
                coast_zero = false;
            }
        }
    }
    c.line(max_h > 500.0 && coast_zero, "island relief has interior mountains and zero height at sea");

    // 7. Shallow surf is walkable; deep sea pushes back
    let esr = island::shore_on_ray(&seed, 1.0, 0.0);
    let mut scratch: Vec<Obstacle> = Vec::new();
    // out along the ray to where the water is that deep: the shore need not lie square to it
    let mut shallow = esr;
    while island::sea_depth(&seed, shallow, 0.0) < 250.0 {
        shallow += 20.0;
    }
    let mut deep = shallow;
    while island::sea_depth(&seed, deep, 0.0) < 1200.0 {
        deep += 20.0;
    }
    let mut wx = shallow;
    let mut wy = 0.0;
    let surf_hit = g.world.collide_circle(&mut wx, &mut wy, 12.0, WATER_Y - 5.0, &mut scratch);
    let mut dx = deep;
    let mut dy = 0.0;
    let deep_hit = g.world.collide_circle(&mut dx, &mut dy, 12.0, WATER_Y - 5.0, &mut scratch);
    c.line(!surf_hit && deep_hit && island::sea_depth(&seed, dx, dy) < island::DEEP_STOP + 20.0, "shallow surf allows wading and deep sea blocks walkers");

    // 8. Far map agrees: ocean is WATER_Y, inland is >= 0.0
    let mut baker = FarBaker::new();
    baker.bake_now(&g.world.pal, &seed, 0.0, 0.0);
    let sea_g = baker.front.ground_at(esr + 12_000.0, 0.0);
    let land_g = baker.front.ground_at(0.0, 0.0);
    let far_ok = match (sea_g, land_g) {
        (Some(sg), Some(lg)) => (sg.h - WATER_Y).abs() < 0.01 && lg.h >= 0.0,
        _ => false,
    };
    c.line(far_ok, "far map reports WATER_Y at sea and non-negative height inland");

    // 9. The small islands: dry in the middle, near and far; the sea between is deep, and pushes a walker back to the island he left
    let mut n = 0;
    let mut dry = true;
    let mut apart = true;
    let mut back = true;
    for i in 0..island::ISLETS {
        let e = island::islet(seed.sh, seed.island, i);
        if e.kind == island::ISLET_NONE {
            continue;
        }
        n += 1;
        g.world.stream((e.x / 1000.0).floor() as i32, (e.y / 1000.0).floor() as i32, 0, 0);
        if island::coast_dist(&seed, e.x, e.y) < island::BEACH || g.world.surface(e.x, e.y) < 0.0 {
            dry = false;
        }
        baker.bake_now(&g.world.pal, &seed, e.x, e.y);
        match baker.front.ground_at(e.x, e.y) {
            Some(q) => if q.h < 0.0 { dry = false; },
            None => dry = false,
        }
        // towards the main island: open water, all of it nearer to one shore than the other
        let l = (e.x * e.x + e.y * e.y).sqrt();
        let ux = -e.x / l;
        let uy = -e.y / l;
        if island::coast_dist(&seed, e.x + ux * (e.r + 14000.0), e.y + uy * (e.r + 14000.0)) > -island::SURF {
            apart = false;
        }
        let mut px = e.x + ux * (e.r + 9000.0);
        let mut py = e.y + uy * (e.r + 9000.0);
        let hit = g.world.collide_circle(&mut px, &mut py, 12.0, WATER_Y - 5.0, &mut scratch);
        let left = ((px - e.x) * (px - e.x) + (py - e.y) * (py - e.y)).sqrt();
        if !hit || left > e.r + 9000.0 || island::sea_depth(&seed, px, py) > island::DEEP_STOP + 60.0 {
            back = false;
        }
    }
    c.line(n > 0 && dry, "small islands are dry land, near and in the far map");
    c.line(apart && back, "deep water parts the small islands from the main one and pushes a walker back to his own");

    // 10. The coast of four worlds has cliffs, lagoons and bays, and no town stands in the water or on a cliff
    let mut varied = true;
    let mut clear = true;
    for name in ["dead-signal", "ashfall", "mirelands", "cinder-fork"] {
        let mut s = worldgen::hash::Seed::new(name);
        s.relief = true;
        s.island = island::DEFAULT_RADIUS;
        let mut cliffs = 0;
        let mut lagoons = 0;
        let mut near = 1.0e12f64;
        let mut far = 0.0f64;
        for k in 0..360 {
            let ang = (k as f64) * PI / 180.0;
            let ux = cos64(ang);
            let uy = sin64(ang);
            let sr = island::shore_on_ray(&s, ux, uy);
            near = near.min(sr);
            far = far.max(sr);
            let mut top = 0.0f64;
            let mut wet = false;
            for j in 1..60 {
                let r = sr - (j as f64) * 200.0;
                top = top.max(island::cliff_height(&s, ux * r, uy * r, None));
                if island::main_dist(s.sh, s.island, ux * r, uy * r) < -100.0 {
                    wet = true;
                }
            }
            if top > 800.0 {
                cliffs += 1;
            }
            if wet {
                lagoons += 1;
            }
        }
        println!("  {}: of 360 stretches {} cliffs, {} with water behind the shore; shore {} to {} m out", name, cliffs, lagoons, (near * 0.03) as i32, (far * 0.03) as i32);
        if cliffs < 30 || lagoons < 30 || far - near < 60000.0 {
            varied = false;
        }
        for ty in -13..14 {
            for tx in -13..14 {
                let t = town_at(&s, tx, ty);
                if t.ok {
                    let x = (t.cx as f64) * OMT_F;
                    let y = (t.cy as f64) * OMT_F;
                    if island::coast_dist(&s, x, y) < island::BEACH || island::cliff_height(&s, x, y, None) > 0.0 {
                        println!("  {}: town at {} {} is {} from the shore", name, x, y, island::coast_dist(&s, x, y));
                        clear = false;
                    }
                }
            }
        }
    }
    c.line(varied, "every coast has cliffs, lagoons and bays");
    c.line(clear, "no town stands in the water or on a cliff");
    uplands(c);
}

// 11. The hills of four worlds: high ground and valley floors, and all that is built or wet keeps to the ground it needs
fn uplands(c: &mut Check) {
    let mut shaped = true;
    let mut smooth = true;
    let mut towns_ok = true;
    let mut lakes_ok = true;
    let mut air_ok = true;
    for name in ["dead-signal", "ashfall", "mirelands", "cinder-fork"] {
        let mut s = worldgen::hash::Seed::new(name);
        s.relief = true;
        s.island = island::DEFAULT_RADIUS;
        s.grown = true;
        let mut land = 0;
        let mut floor = 0;
        let mut top = 0.0f64;
        for j in -100..100 {
            for i in -100..100 {
                let x = (i as f64) * 3800.0;
                let y = (j as f64) * 3800.0;
                if island::main_dist(s.sh, s.island, x, y) < 0.0 {
                    continue;
                }
                land += 1;
                let h = upland::height(&s, x, y);
                top = top.max(h);
                if h <= 0.0 {
                    floor += 1;
                }
                if (upland::height(&s, x + 100.0, y) - h).abs() > 80.0 || (upland::height(&s, x, y + 100.0) - h).abs() > 80.0 {
                    smooth = false;
                }
            }
        }
        let mut cache = worldgen::terrain::Cache::new();
        cache.air.on = true;
        cache.towns.organic = true;
        let mut towns = 0;
        let mut fields = 0;
        let mut hill_towns = 0;
        for ty in -9..10 {
            for tx in -9..10 {
                let t = town_at(&s, tx, ty);
                if !t.ok {
                    continue;
                }
                let x = (t.cx as f64) * OMT_F;
                let y = (t.cy as f64) * OMT_F;
                if island::main_dist(s.sh, s.island, x, y) < 0.0 {
                    continue;
                }
                towns += 1;
                if upland::height(&s, x, y) > 1000.0 {
                    hill_towns += 1;
                }
                if (tx != 0 || ty != 0) && !upland::gentle(&s, x, y, organic_radius(&t), 0.0701) {
                    towns_ok = false;
                }
                let af = cache.air.get(&s, &mut cache.towns, &mut cache.lakes, &t);
                if af.ok {
                    fields += 1;
                    if af.range > 1600.0 || upland::highest_round(&s, af.cx, af.cy, 14000.0) > upland::height(&s, af.cx, af.cy) + 1000.0 {
                        air_ok = false;
                    }
                }
            }
        }
        let mut lakes = 0;
        for ry in -42..42 {
            for rx in -42..42 {
                if let Some(l) = lake_for_region(&s, rx, ry) {
                    lakes += 1;
                    // (a corner of a foot may reach between the points that were asked: under a metre there)
                    if upland::highest_round(&s, l.x, l.y, l.r).max(upland::highest_round(&s, l.x, l.y, l.r * 0.6)) > 30.0 {
                        lakes_ok = false;
                    }
                }
            }
        }
        println!("  {}: {} of 100 parts valley floor, hills to {} m, {} towns ({} high up), {} airfields, {} lakes", name, floor * 100 / land, (top * 0.03) as i32, towns, hill_towns, fields, lakes);
        if top < 2700.0 || floor * 100 < land * 20 || floor * 100 > land * 70 || towns < 40 || hill_towns < 5 || lakes < 40 {
            shaped = false;
        }
        if fields < 2 {
            air_ok = false;
        }
    }
    c.line(shaped, "every island has hills, valleys, lakes and towns high and low");
    c.line(smooth, "no step in the hills");
    c.line(towns_ok, "every town stands on gentle ground");
    c.line(lakes_ok, "every lake lies on a valley floor");
    c.line(air_ok, "the airfields are level, with no hill beside the circuit");

    // 11. No desert on any seed's island, though the endless world has some in the same place; the swamps are the same in both
    let mut none = true;
    let mut swamps = true;
    let mut was = 0u32;
    for name in SEEDS {
        let endless = Seed::new(name);
        let mut isle = endless;
        isle.island = island::DEFAULT_RADIUS;
        for j in -25..26 {
            for i in -25..26 {
                let x = (i as f64) * 8000.0;
                let y = (j as f64) * 8000.0;
                let w = field_weights(&isle, x, y);
                let e = field_weights(&endless, x, y);
                none = none && w.desert == 0.0 && biome_weights(&isle, x, y).desert == 0.0 && spot_biome(&isle, x, y) != DESERT;
                swamps = swamps && w.swamp == e.swamp && w.temperate == 1.0 - w.swamp;
                if e.desert > 0.5 && island::on_land(&isle, x, y, 0.0) {
                    was += 1;
                }
            }
        }
    }
    c.line(none && swamps && was > 500, "no seed's island has desert, and its swamps are the endless world's");
}
