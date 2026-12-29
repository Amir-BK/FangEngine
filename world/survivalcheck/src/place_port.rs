// place_port - the port as the player meets it (places.rs): what it costs to draw, and that its ways are free.

use fang::batch::Batch;
use worldgen::places::{Quay, PORT};
use worldlib::chunk::LIFT_N;
use worldlib::game::Game;
use worldlib::gfx::Pal;
use worldlib::landmarks;

use crate::harness::{frame, Check};
use crate::places::{keys, put, walk};

// The port: a lorry's way from the road to the end of the pier, the stack up to the warehouse's roof, its sliding door and its gallery.
pub fn port(c: &mut Check, g: &mut Game, q: &Quay) {
    // what the port's own things cost: by chunk, near with everything and from afar
    if let Some(n) = g.world.cache.laid(&g.world.seed) {
        let places = n.places.clone();
        let mut pal = Pal::new();
        pal.rich = true;
        let (mut near, mut far) = (0, 0);
        let hn = [q.at.z as f32; 121];
        let (mx, my) = ((q.at.x / 1000.0).floor() as i32, (q.at.y / 1000.0).floor() as i32);
        for cy in my - 6..my + 7 {
            for cx in mx - 6..mx + 7 {
                let mut b = Batch::new();
                let (mut obs, mut lifts) = (Vec::new(), vec![0u8; LIFT_N * LIFT_N]);
                landmarks::add(&mut b, &mut obs, &mut lifts, &hn, &places, &pal, cx, cy, true);
                near = near.max(b.positions.len());
            }
        }
        for s in landmarks::stands(&places).iter().filter(|s| s.kind == PORT) {
            for p in landmarks::pieces(&places, s, &pal) {
                far = far.max(p.batch.positions.len());
            }
        }
        // (4,000 until its cargo was redrawn as closed solids, docs/design/props.md: 6,421 then)
        c.line(near > 500 && near <= 7000 && far > 100 && far <= 1500, &format!("port: {} vertices in its dearest chunk near, {} from afar", near, far));
    }
    let way: [(f64, f64); 8] = [(-2300.0, 0.0), (-700.0, 0.0), (250.0, 0.0), (250.0, -1200.0), (250.0, -60.0), (250.0, 620.0), (250.0, 1625.0), (3350.0, 1625.0)];
    let mut scratch = Vec::new();
    let mut held = 0;
    for n in 0..way.len() - 1 {
        let (u, v) = (way[n], way[n + 1]);
        let steps = (((v.0 - u.0) * (v.0 - u.0) + (v.1 - u.1) * (v.1 - u.1)).sqrt() / 20.0).ceil() as i32;
        for k in 0..steps + 1 {
            let t = k as f64 / steps as f64;
            let p = q.at.at(u.0 + (v.0 - u.0) * t, u.1 + (v.1 - u.1) * t);
            g.world.stream((p.0 / 1000.0).floor() as i32, (p.1 / 1000.0).floor() as i32, 1, 0);
            let (mut x, mut y) = p;
            let z = g.world.footing(x, y);
            g.world.collide_solid(&mut x, &mut y, 45.0, z, &mut scratch);
            if (x - p.0).abs() + (y - p.1).abs() > 0.01 {
                if held == 0 {
                    let at = q.at.of(p.0, p.1);
                    println!("      held at a {:.0} o {:.0}", at.0, at.1);
                }
                held += 1;
            }
        }
    }
    c.line(held == 0, &format!("port: a car's way from the road under the crane to the pier's end is free ({} places held)", held));
    // what is left free for the ship's side and the light: from the quay over the beach, and out along the mole
    for (from, to, what) in [((-520.0, 1800.0), (-520.0, 2090.0), "to the ship's side"), ((-450.0, -2350.0), (1600.0, -2350.0), "out along the mole")] {
        let went = put(g, q.at.at(from.0, from.1));
        for _ in 0..30 {
            frame(g, &keys(0));
        }
        let short = walk(g, &q.at, &[to]).0;
        c.line(went && short < 40.0, &format!("port: the way {} is free ({:.0} short)", what, short));
    }
    let went = put(g, q.at.at(-720.0, -1525.0));
    for _ in 0..30 {
        frame(g, &keys(0));
    }
    let short = walk(g, &q.at, &[(-870.0, -1525.0), (-905.0, -1525.0), (-950.0, -1525.0), (-990.0, -1525.0), (-1030.0, -1525.0), (-1030.0, -1440.0), (-1030.0, -1360.0), (-1000.0, -1200.0)]).0;
    let roof = q.at.z + 194.0;
    c.line(went && short < 40.0 && (g.ch.z - roof).abs() < 2.0, &format!("port: up the containers to the warehouse's roof, at {:.0} of {:.0} ({:.0} short)", g.ch.z, roof, short));
    let went = put(g, q.at.at(-640.0, -1100.0));
    for _ in 0..30 {
        frame(g, &keys(0));
    }
    let short = walk(g, &q.at, &[(-800.0, -1100.0), (-1150.0, -1100.0), (-1150.0, -990.0), (-1235.0, -950.0)]).0;
    c.line(went && short < 40.0 && (g.ch.z - q.at.z - 18.0).abs() < 2.0, &format!("port: in through the warehouse's sliding door, at {:.0} ({:.0} short)", g.ch.z, short));
    let short = walk(g, &q.at, &[(-1235.0, -700.0), (-1000.0, -700.0)]).0;
    c.line(short < 40.0 && (g.ch.z - q.at.z - 118.0).abs() < 2.0, &format!("port: up the stair and along the gallery, at {:.0} of {:.0} ({:.0} short)", g.ch.z, q.at.z + 118.0, short));
}
