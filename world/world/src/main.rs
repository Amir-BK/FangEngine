// Fang world: run around an endless, seeded, streamed world in the clay-diorama look of ZombieGame, as a figure seen from a boom
// camera (character mode, the default), or fly over it (free-fly mode). The controls are listed in worldlib's game.rs.
// The terrain, roads, lots, biomes, trees and colours come from worldgen (a port of the game's generators); worldlib has the
// geometry, the figure and its camera, the modes, the chunk ring and the HUD. This file is the software-rasterized picture of
// it, 640 x 360 (world/worldvk draws the same world with Vulkan).
// FANG_RIVERS=1 (with island mode and FANG_RELIEF=1) makes the island's rivers (worldgen's islerivers.rs); nothing draws them yet.

use fang::batch::Batch;
use fang::host::Host;
use fang::math::{tan, Vec3};
use fang::render::Renderer;

use worldlib::chute;
use worldlib::game::{Game, FOG, SKY_TOP};
use worldlib::logdraw;
use worldlib::onslaught::Figure;
use worldlib::world;

const WIDTH: i32 = 640;
const HEIGHT: i32 = 360;
const HORDE_LOD: f32 = 1.0; // renderer units (100 game units): nearer than this a zombie is drawn with the detailed body, else the low-detail one
const HORDE_CAP: usize = 400; // the most zombies alive at once in the onslaught mode that this renderer holds at about 60 frames a second

// A non-negative number from an environment variable, if it is set and is one.
fn env_count(name: &str) -> Option<usize> {
    match std::env::var(name) {
        Ok(v) => match v.trim().parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => None,
        },
        Err(_) => None,
    }
}

// True if an environment variable is set to 1 (FANG_RELIEF=1 turns the mountain layer on).
fn env_on(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    }
}

// True if an environment variable is set to 0.
fn env_float(name: &str) -> Option<f64> {
    match std::env::var(name) {
        Ok(v) => match v.trim().parse::<f64>() {
            Ok(n) => Some(n),
            Err(_) => None,
        },
        Err(_) => None,
    }
}

fn env_off(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "0",
        Err(_) => false,
    }
}

fn main() {
    let mut host = Host::new(WIDTH, HEIGHT);
    let mut r = Renderer::new(WIDTH, HEIGHT);
    r.camera.near = 0.05;
    r.camera.far = 70.0;
    r.fog_color = FOG;
    r.fog_start = 34.0;
    r.fog_end = 58.0;
    r.light_dir = Vec3::new(0.45, 0.85, 0.35);
    r.ambient = 0.6;

    // FANG_RELIEF=1: the mountain layer (off by default)
    let mut game = Game::with_options(world::R_MAX, true, true, env_on("FANG_RELIEF"));
    // Island mode: on by default in survival; FANG_ISLAND=0 turns it off, FANG_ISLAND=1 or FANG_ISLAND_KM=k turns it on anywhere.
    let survival = env_on("FANG_SURVIVAL");
    if env_off("FANG_ISLAND") {
        game.set_island(0);
    } else if let Some(km) = env_float("FANG_ISLAND_KM") {
        game.set_island(worldgen::island::radius_from_km(km));
    } else if env_on("FANG_ISLAND") || survival {
        game.set_island(worldgen::island::DEFAULT_RADIUS);
    }
    // FANG_HOUSES=1: the houses near the camera have rooms one can walk into (worldlib's housewalk.rs)
    if env_on("FANG_HOUSES") {
        game.enable_houses();
    }
    // FANG_CARS=1: cars parked in the towns, to be driven (worldlib's cars.rs)
    if env_on("FANG_CARS") {
        game.enable_cars();
    }
    // FANG_AUTOPILOT=takeoff|circuit: board the An-2 on the first frame and fly it by script; FANG_FLIGHT_CAM=chase|cockpit|flyby: the camera aboard
    if let Ok(v) = std::env::var("FANG_AUTOPILOT") {
        game.set_autopilot(v.trim());
    }
    if let Ok(v) = std::env::var("FANG_FLIGHT_CAM") {
        game.set_flight_camera(v.trim());
    }
    // FANG_DIVE=n: out in the air n metres over where one starts, to skydive (the console's `jump n`)
    game.dive_at_start = std::env::var("FANG_DIVE").ok().and_then(|v| v.trim().parse::<f64>().ok());
    // FANG_TRAFFIC=n: n other aeroplanes in the sky (worldlib's traffic.rs; drawn as far as this renderer's view)
    if let Some(n) = env_count("FANG_TRAFFIC") {
        game.set_traffic(n);
    }
    // FANG_EDITS=FILE: hand-made changes on top of the seed (docs/design/edits.md), after the town layout is chosen
    worldlib::editfile::from_env(&mut game, "world");
    // FANG_ROADS=1: the island's roads, and with them its rivers, organic towns and sites; FANG_RIVERS=1: its rivers alone. Made now, while the
    // world loads
    if env_on("FANG_ROADS") && !env_off("FANG_RIVERS") {
        game.set_roads(true);
    } else if env_on("FANG_RIVERS") {
        game.set_rivers(true);
    }
    // FANG_SURVIVAL=1: the survival game (worldlib's survive.rs). Last: the player goes on foot where the camera is by now.
    // FANG_TIME=HH:MM and FANG_DAY=minutes set its clock.
    // FANG_HARDCORE=1: the slow mode (the crate survival's mode.rs).
    if env_on("FANG_SURVIVAL") {
        if env_on("FANG_HARDCORE") {
            game.mode = survival::mode::HARDCORE;
        }
        // FANG_BALLISTICS=0|1: whether bullets fly, whatever the mode says
        if std::env::var("FANG_BALLISTICS").is_ok() {
            game.ballistics = Some(env_on("FANG_BALLISTICS"));
        }
        // FANG_VOXEL_BUILD=0 or 1: Voxel Build Mode, whatever the mode has
        game.mode = game.mode.with_voxel_build(if env_on("FANG_VOXEL_BUILD") { Some(true) } else if env_off("FANG_VOXEL_BUILD") { Some(false) } else { None });
        // FANG_BLUEPRINT_BUILD=0 or 1: the same of making houses fast
        game.mode = game.mode.with_blueprint_build(if env_on("FANG_BLUEPRINT_BUILD") { Some(true) } else if env_off("FANG_BLUEPRINT_BUILD") { Some(false) } else { None });
        game.newcomers = true;
        game.sights_on = env_on("FANG_SIGHTS");
        game.arms_on = env_on("FANG_ARMS");
        game.npcs_on = env_on("FANG_NPCS");
        game.enable_survival();
        if let Some(s) = game.survival.as_mut() {
            s.set_clock(std::env::var("FANG_TIME").ok(), std::env::var("FANG_DAY").ok());
        }
    }
    // onslaught mode (key O): FANG_HORDE=n starts every run with n zombies alive and holds the count
    game.onslaught.horde_cap = HORDE_CAP;
    game.onslaught.lod_dist = HORDE_LOD;
    if let Some(n) = env_count("FANG_HORDE") {
        game.onslaught.stress = n.min(4000);
    }
    let mut announced = false;
    let mut figures: Vec<Figure> = Vec::new(); // survival: its zombies, listed for the crowd's drawing
    let mut ruins = worldlib::ruindraw::Plain::new(); // the houses that have come down

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        game.update(&input);
        game.update_horde(&input);
        if game.onslaught.on && !announced {
            announced = true;
            let (hi, lo) = game.onslaught.triangle_counts();
            eprintln!("world: onslaught: zombie body {} triangles ({} in the low-detail variant), at most {} alive", hi, lo, game.onslaught.horde_cap);
        }
        // the fog and far plane follow the view distance
        let reach = game.reach;
        r.camera.far = reach + 10.0;
        r.fog_end = reach - 2.0;
        r.fog_start = (reach - 2.0) * 0.586;
        r.camera.position = game.cam_pos;
        r.camera.orientation = game.cam_orient;
        r.camera.fov_y = game.fov();
        let half_tan = tan(r.camera.fov_y * 0.5);

        r.begin_frame(FOG);
        if game.onslaught.on {
            let cull = r.cull_view();
            game.onslaught.prepare(game.ox, game.oy, &cull, r.fog_end);
        }
        if let Some(s) = &game.survival {
            let cull = r.cull_view();
            s.figures(&mut figures);
            game.onslaught.prepare_figures(&figures, s.dolls(), s.tracers(), game.ox, game.oy, &cull, r.fog_end);
        }
        // sky: blue at the top fading into the fog colour at the horizon
        let mut hy = (HEIGHT as f32) * 0.5 + (HEIGHT as f32) * 0.5 * tan(game.cam.pitch) / half_tan;
        if hy > (HEIGHT as f32) {
            hy = HEIGHT as f32;
        }
        if hy > 1.0 {
            r.fb.gradient_rows(0, hy as i32, SKY_TOP, FOG);
        }
        let rad = game.world.radius;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                if let Some(i) = game.world.get(game.ccx + dx, game.ccy + dy) {
                    r.draw_batch(&game.world.slots[i].land, Vec3::new((dx * 10) as f32, 0.0, (dy * 10) as f32));
                }
            }
        }
        if let Some(c) = &game.cars {
            c.draw(&mut r, game.ccx, game.ccy, game.ox, game.oy, game.world.radius);
        }
        if let Some(b) = &game.boats {
            b.draw(&mut r, &game.world, game.ccx, game.ccy, game.ox, game.oy, game.seconds);
        }
        let mut canopy = Batch::new();
        game.parachute(&mut canopy);
        chute::as_wound(&mut canopy);
        canopy.finish();
        r.draw_batch(&canopy, Vec3::ZERO);
        if game.character_visible() {
            game.ch.draw(&mut r, game.ox, game.oy);
        }
        for v in game.plane_views().iter() {
            if let Some(f) = &game.flight {
                f.draw(&mut r, v);
            }
        }
        // the other aeroplanes (FANG_TRAFFIC)
        let others = game.traffic_views((reach as f64) * 100.0 + 800.0);
        if let Some(t) = &game.traffic {
            for o in others.iter() {
                t.draw(&mut r, o);
            }
        }
        game.onslaught.draw(&mut r, game.ox, game.oy);
        // the felled trees and their notches (logdraw.rs)
        let notches = match &game.survival {
            Some(s) => s.notches(),
            None => Vec::new(),
        };
        if game.world.logs.any() || !notches.is_empty() {
            let mut timber = Batch::new();
            game.world.draw_logs(game.cam.x, game.cam.y, game.ox, game.oy, &mut timber);
            for n in notches.iter() {
                logdraw::notch(n, game.world.footing(n.x, n.y), game.ox, game.oy, &mut timber);
            }
            timber.finish();
            r.draw_batch(&timber, Vec3::ZERO);
        }
        if let Some(s) = &game.survival {
            let mut props = Batch::new();
            s.props(game.ox, game.oy, &mut props);
            game.world.draw_doors(game.cam.x, game.cam.y, game.ox, game.oy, &mut props);
            game.world.blocks.draw(game.cam.x, game.cam.y, game.ox, game.oy, &mut props);
            props.finish();
            r.draw_batch(&props, Vec3::ZERO);
        }
        for (mesh, at) in ruins.list(&mut game.world, game.cam.x, game.cam.y, game.ox, game.oy) {
            r.draw_batch(mesh, at); // the houses that have come down
        }
        // the see-through propeller disc goes over everything opaque, under the HUD
        for v in game.plane_views().iter() {
            if let Some(f) = &game.flight {
                f.draw_disc(&mut r, v);
            }
        }
        if let Some(t) = &game.traffic {
            for o in others.iter() {
                t.draw_disc(&mut r, o);
            }
        }
        game.draw_hud(&mut r.fb, 1, r.tris_drawn as i32);

        host.present(&r.fb);
    }
}
