// Fang world: run around an endless, seeded, streamed world in the clay-diorama look of ZombieGame, as a figure seen from a boom
// camera (character mode, the default), or fly over it (free-fly mode). The controls are listed in worldlib's game.rs.
// The terrain, roads, lots, biomes, trees and colours come from worldgen (a port of the game's generators); worldlib has the
// geometry, the figure and its camera, the modes, the chunk ring and the HUD. This file is the software-rasterized picture of
// it, 640 x 360 (examples/worldvk draws the same world with Vulkan).

use fang::host::Host;
use fang::math::{tan, Vec3};
use fang::render::Renderer;

use worldlib::game::{Game, FOG, SKY_TOP};

const WIDTH: i32 = 640;
const HEIGHT: i32 = 360;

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

    let mut game = Game::new();
    let half_tan = tan(r.camera.fov_y * 0.5);

    loop {
        let input = match host.poll() {
            Some(i) => i,
            None => break,
        };
        game.update(&input);
        // the fog and far plane follow the view distance
        let reach = game.reach;
        r.camera.far = reach + 10.0;
        r.fog_end = reach - 2.0;
        r.fog_start = (reach - 2.0) * 0.586;
        r.camera.position = game.cam_pos;
        r.camera.orientation = game.cam_orient;

        r.begin_frame(FOG);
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
        game.ch.draw(&mut r, game.ox, game.oy);
        game.draw_hud(&mut r.fb, 1, r.tris_drawn as i32);

        host.present(&r.fb);
    }
}
