// royaledraw - the wall of a battle royale's circle (worldlib's royale.rs): a see-through band standing on the ground along it, denser near the
// ground, high enough to show over the houses of a town. Plain triangles through the pipeline of the see-through things, no shader of its own.
// And a small light over every gun that lies about near the player: they are dark, and so are a floor by day and the grass.
// Call both after everything opaque.

use fang::color::Color;
use fang::math::{cos, sin, TWO_PI};
use fangvk::gpu::Gpu;
use fangvk::mesh::{Vertex, VERTEX_BYTES};
use survival::item;
use survival::weapon;
use worldlib::game::Game;

const COLOR: Color = Color { r: 110, g: 120, b: 255 };
// (bottom above the ground, top, how much of it shows): game units, 1 m is 33
const BANDS: [(f64, f64, u8); 2] = [(-60.0, 80.0, 140), (80.0, 600.0, 66)];
const PIECE: f64 = 150.0; // game units of the circle a piece stands for, within FEW..MANY pieces
const FEW: usize = 24;
const MANY: usize = 400;
const ROOM: usize = 1 << 20; // left in the dynamic buffer for what is drawn after it

const LIGHT: Color = Color { r: 255, g: 196, b: 84 };
// (half its width, how high it stands over the gun, how much of it shows)
const LIGHTS: [(f64, f64, u8); 2] = [(8.0, 9.0, 130), (2.0, 48.0, 100)];
const SEEN: f64 = 1500.0; // so near a gun has its light
const MOST: usize = 160;

pub fn lights(gpu: &mut Gpu, game: &Game, verts: &mut Vec<Vertex>) {
    let s = match game.survival.as_ref() {
        Some(s) if s.round.is_some() => s,
        _ => return,
    };
    let near = |x: f64, y: f64| (x - s.player.x) * (x - s.player.x) + (y - s.player.y) * (y - s.player.y) < SEEN * SEEN;
    let gun = |id: item::ItemId| weapon::def(item::def(id).weapon).gun;
    let mut at: Vec<[f64; 3]> = Vec::new();
    for g in s.loot.ground.iter() {
        if gun(g.stack.item) && near(g.x, g.y) {
            at.push([g.x, g.y, g.z]);
        }
    }
    for h in s.loot.shelves.houses.iter() {
        for t in h.things.iter() {
            // (not of one behind a cupboard's doors)
            if gun(t.stack.item) && !t.inside && near(t.x, t.y) {
                at.push([t.x, t.y, t.z]);
            }
        }
    }
    at.truncate(MOST);
    let color = [LIGHT.r, LIGHT.g, LIGHT.b, 255];
    for light in LIGHTS.iter() {
        verts.clear();
        for p in at.iter() {
            // two upright sheets across each other, each seen from both sides
            for (dx, dy) in [(light.0, 0.0), (0.0, light.0)] {
                let corner = |side: f64, up: f64| Vertex { pos: [((p[0] + dx * side - game.ox) * 0.01) as f32, ((p[2] + up) * 0.01) as f32, ((p[1] + dy * side - game.oy) * 0.01) as f32], normal: [0, 127, 0, 0], color: color };
                let q = [corner(-1.0, 0.0), corner(1.0, 0.0), corner(1.0, light.1), corner(-1.0, light.1)];
                for k in [0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2] {
                    verts.push(q[k]);
                }
            }
        }
        if !verts.is_empty() && verts.len() * VERTEX_BYTES + ROOM <= gpu.dynamic_free() {
            gpu.draw_dynamic_blend(verts, light.2);
        }
    }
}

pub fn wall(gpu: &mut Gpu, game: &Game, verts: &mut Vec<Vertex>) {
    let r = match game.round() {
        Some(r) => r,
        None => return,
    };
    let c = r.placed(r.now.current);
    if c[2] < 1.0 {
        return;
    }
    let n = ((c[2] * (TWO_PI as f64) / PIECE) as usize).max(FEW).min(MANY);
    // the circle's points and the ground under them
    let mut at: Vec<[f64; 3]> = Vec::new();
    for i in 0..n {
        let a = i as f32 / n as f32 * TWO_PI;
        let (x, y) = (c[0] + c[2] * (cos(a) as f64), c[1] + c[2] * (sin(a) as f64));
        at.push([x, y, game.world.footing(x, y).max(game.world.water(x, y))]);
    }
    let color = [COLOR.r, COLOR.g, COLOR.b, 255];
    for band in BANDS.iter() {
        verts.clear();
        for i in 0..n {
            let (a, b) = (at[i], at[(i + 1) % n]);
            let corner = |p: [f64; 3], up: f64| Vertex { pos: [((p[0] - game.ox) * 0.01) as f32, ((p[2] + up) * 0.01) as f32, ((p[1] - game.oy) * 0.01) as f32], normal: [0, 127, 0, 0], color: color };
            let q = [corner(a, band.0), corner(b, band.0), corner(b, band.1), corner(a, band.1)];
            // both ways round: it is seen from inside and from outside
            for k in [0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2] {
                verts.push(q[k]);
            }
        }
        if verts.len() * VERTEX_BYTES + ROOM <= gpu.dynamic_free() {
            gpu.draw_dynamic_blend(verts, band.2);
        }
    }
}
