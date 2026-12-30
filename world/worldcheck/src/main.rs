// worldcheck - writes samples of the worldgen port as raw little-endian f64 values on stdout, in a fixed order.
// tools/golden/golden.mjs runs the ORIGINAL JavaScript functions on the same inputs and compares.
// The order and the inputs (a xorshift32 stream, below) are mirrored by the script: change both together.

use std::io::Write;

use worldgen::biome::biome_weights;
use worldgen::colour::{cover_colour, grass_colour, grass_tone, hex_rgb, relief_colour, Look, CANOPY, GRASS, ROOFS, WALLS};
use worldgen::hash::{hash2, hash_int, mix, Seed};
use worldgen::noise::{lattice_noise, vnoise2, vnoise_b, vnoise_t};
use worldgen::rng::Mulberry;
use worldgen::roads::{build_lattice, build_town, connector, hub, lot_at, town_at, KIND_CONN, KIND_STREET};
use worldgen::terrain::{altitude_raw, ground_height, hills_raw, Cache, HEIGHT_SCALE};
use worldgen::trees::{tree_kind, tree_style};
use worldgen::water::{depth, state};
use worldgen::zones::{lake_for_region, lakes_near, zone_for_chunk, Lobes};

const N: usize = 1500;

const SEEDS: [&str; 6] = ["dead-signal", "ashfall", "mirelands", "cinder-fork", "x", "Zombie Seed 42"];

struct Stream {
    s: u32,
}

impl Stream {
    fn new() -> Stream {
        Stream { s: 2463534242 }
    }
    fn next(&mut self) -> u32 {
        let mut x = self.s;
        x = x ^ (x << 13);
        x = x ^ (x >> 17);
        x = x ^ (x << 5);
        self.s = x;
        x
    }
    // an exact binary fraction in [-lim, lim]
    fn coord(&mut self, lim: f64) -> f64 {
        ((self.next() % 4000001) as f64) / 4000000.0 * 2.0 * lim - lim
    }
    fn small(&mut self, n: u32) -> i32 {
        (self.next() % n) as i32
    }
}

struct Out {
    v: Vec<f64>,
}

impl Out {
    fn put(&mut self, x: f64) {
        self.v.push(x);
    }
    fn put3(&mut self, c: [f64; 3]) {
        self.v.push(c[0]);
        self.v.push(c[1]);
        self.v.push(c[2]);
    }
}

// A seed whose lakes lie where the original puts them.
fn original(name: &str) -> Seed {
    let mut s = Seed::new(name);
    s.rolled = true;
    s
}

// worldcheck streets R SEED ...: the streets of the towns up to R regions from the middle, for tools/golden/streets.mjs.
fn streets(args: &Vec<String>) {
    let r = args[2].parse::<i32>().unwrap_or(0);
    let mut o = String::new();
    for name in args.iter().skip(3) {
        o.push_str(&format!("S {}\n", name));
        let seed = original(name);
        for ty in -r..r + 1 {
            for tx in -r..r + 1 {
                let t = town_at(&seed, tx, ty);
                if !t.ok {
                    continue;
                }
                let g = build_town(&seed, &t);
                o.push_str(&format!("{} {}", tx, ty));
                for y in (ty * 40 - 20)..(ty * 40 + 21) {
                    for x in (tx * 40 - 20)..(tx * 40 + 21) {
                        if g.has(x, y) {
                            o.push_str(&format!(" {},{}", x, y));
                        }
                    }
                }
                o.push('\n');
            }
        }
    }
    print!("{}", o);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 3 && args[1] == "streets" {
        streets(&args);
        return;
    }
    let mut o = Out { v: Vec::new() };
    let mut r = Stream::new();
    let look = Look::new();

    // 0 fnv: "<seed>|<a>|<b>" strings
    for _k in 0..N {
        let seed = original(SEEDS[r.small(6) as usize]);
        let a = (r.next() as i32) as i64;
        let b = r.small(100000) as i64 - 50000;
        let mut key = seed.key();
        key.int(a);
        key.int(b);
        key.word("x");
        o.put(key.hash() as f64);
    }
    // 1 mix
    for _k in 0..N {
        let a = r.next();
        let b = r.next() as i32;
        o.put(mix(a, b as u32) as f64);
    }
    // 2 hash2
    for _k in 0..N {
        let x = r.small(200001) - 100000;
        let y = r.small(200001) - 100000;
        let s = r.small(2000) - 1000;
        o.put(hash2(x, y, s));
    }
    // 3..6 value noises
    let waves = [95000.0, 40000.0, 12000.0, 3000.0, 800.0, 300.0];
    for k in 0..N {
        let seed = original(SEEDS[k % 6]);
        let x = r.coord(150000.0);
        let y = r.coord(150000.0);
        let salt = r.small(300) as u32;
        let wave = waves[k % 6];
        o.put(vnoise_t(seed.sh, salt, x, y, wave));
    }
    for k in 0..N {
        let seed = original(SEEDS[k % 6]);
        let x = r.coord(150000.0);
        let y = r.coord(150000.0);
        let salt = r.small(300) as u32;
        let wave = waves[k % 6];
        o.put(vnoise_b(seed.sh, salt, x, y, wave));
    }
    for k in 0..N {
        let seed = original(SEEDS[k % 6]);
        let x = r.coord(900.0);
        let y = r.coord(900.0);
        let salt = seed.sh ^ (r.next() & 0xffff);
        o.put(lattice_noise(salt, x, y));
    }
    for _k in 0..N {
        let x = r.coord(3000.0);
        let y = r.coord(3000.0);
        let salt = r.small(60);
        o.put(vnoise2(x, y, salt));
    }
    // 7 seededRandom / makeRng streams
    for i in 0..6 {
        let mut g = Mulberry::from_name(SEEDS[i]);
        for _k in 0..8 {
            o.put(g.next());
        }
        let mut key = original(SEEDS[i]).key();
        key.int(3);
        key.int(-4);
        key.word("outdoors");
        let mut m = Mulberry::from_key(&key);
        for _k in 0..8 {
            o.put(m.next());
        }
    }
    // 8 colours
    for k in 0..300 {
        let seed = original(SEEDS[k % 6]);
        let x = r.coord(60000.0);
        let y = r.coord(60000.0);
        o.put3(hex_rgb(GRASS[k % 3]));
        o.put3(hex_rgb(WALLS[k % 4]));
        o.put3(hex_rgb(ROOFS[k % 4]));
        o.put(grass_tone(&seed, x, y));
        let g = grass_colour(&seed, x, y, &look.tones);
        o.put3(g);
        let c = cover_colour(&seed, x, y, g, &look);
        o.put3(c);
        let h = r.coord(300.0);
        let slope = ((r.next() % 1000) as f64) / 1000.0;
        o.put3(relief_colour(c, h, slope, &look, HEIGHT_SCALE));
        o.put3(hex_rgb(CANOPY[k % 3]));
    }
    // 9 trees
    for k in 0..500 {
        let x = r.coord(80000.0);
        let y = r.coord(80000.0);
        let hs = if k % 3 == 0 { 1.45 } else { 1.0 };
        let t = tree_style(x, y, hs);
        o.put(tree_kind(x, y, hs) as f64);
        o.put(t.height);
        o.put(t.trunk_h);
        o.put(t.trunk_r);
        o.put(t.canopy_r);
        o.put(t.tint);
        o.put(t.layer_r[1]);
        o.put(t.layer_z[2]);
    }
    // 10 biome weights
    for k in 0..300 {
        let seed = original(SEEDS[k % 6]);
        let x = r.coord(150000.0);
        let y = r.coord(150000.0);
        let w = biome_weights(&seed, x, y);
        o.put(w.temperate);
        o.put(w.desert);
        o.put(w.swamp);
    }
    // 11 towns, hubs, connectors, streets
    let mut cache = Cache::new();
    for si in 0..2 {
        let seed = original(SEEDS[si]);
        for ty in -3..4 {
            for tx in -3..4 {
                let t = town_at(&seed, tx, ty);
                o.put(if t.ok { 1.0 } else { 0.0 });
                o.put(t.cx as f64);
                o.put(t.cy as f64);
                o.put(t.size as f64);
                o.put(t.class as f64);
                let h = hub(&seed, tx, ty);
                o.put(h.0 as f64);
                o.put(h.1 as f64);
                let e = hub(&seed, tx + 1, ty);
                let cn = connector(&seed, h.0, h.1, e.0, e.1, true);
                // cell count and a checksum of the connector's cells
                let mut n = 0.0;
                let mut sum = 0.0;
                for ri in 0..cn.n {
                    let rr = cn.r[ri];
                    let sx = if rr[2] > rr[0] { 1 } else if rr[2] < rr[0] { -1 } else { 0 };
                    let sy = if rr[3] > rr[1] { 1 } else if rr[3] < rr[1] { -1 } else { 0 };
                    let mut x = rr[0];
                    let mut y = rr[1];
                    loop {
                        n += 1.0;
                        sum += ((x * 7 + y * 13) as f64) + 1000.0;
                        if x == rr[2] && y == rr[3] {
                            break;
                        }
                        x += sx;
                        y += sy;
                    }
                }
                o.put(n);
                o.put(sum);
                if t.ok && tx >= -1 && tx <= 1 && ty >= -1 && ty <= 1 {
                    let g = build_town(&seed, &t);
                    let mut cells = 0.0;
                    let mut cs = 0.0;
                    for yy in (ty * 40 - 20)..(ty * 40 + 21) {
                        for xx in (tx * 40 - 20)..(tx * 40 + 21) {
                            if g.has(xx, yy) {
                                cells += 1.0;
                                cs += ((xx * 31 + yy * 17) as f64) + 5000.0;
                            }
                        }
                    }
                    o.put(cells);
                    o.put(cs);
                } else {
                    o.put(-1.0);
                    o.put(-1.0);
                }
            }
        }
    }
    // 12 lattice windows: street / country cells and lots of the interior 13 x 13 around a few places
    for si in 0..2 {
        let seed = original(SEEDS[si]);
        for k in 0..6 {
            let ox = r.small(80) - 40;
            let oy = r.small(80) - 40;
            let x0 = if k == 0 { -6 } else { ox };
            let y0 = if k == 0 { -6 } else { oy };
            let lat = build_lattice(&seed, &mut cache.towns, x0 - 1, y0 - 1);
            let mut streets = 0.0;
            let mut conns = 0.0;
            let mut lots = 0.0;
            let mut lot_sum = 0.0;
            for j in 0..13 {
                for i in 0..13 {
                    let kd = lat.at(x0 + i, y0 + j);
                    if kd == KIND_STREET {
                        streets += 1.0;
                    }
                    if kd == KIND_CONN {
                        conns += 1.0;
                    }
                    let l = lot_at(&seed, &lat, x0 + i, y0 + j);
                    if l.ok {
                        lots += 1.0;
                        lot_sum += (l.front as f64) + ((i * 5 + j * 3) as f64);
                    }
                }
            }
            o.put(streets);
            o.put(conns);
            o.put(lots);
            o.put(lot_sum);
        }
    }
    // 13 lakes of regions and zones of chunks
    for si in 0..3 {
        let seed = original(SEEDS[si]);
        for ry in -4..5 {
            for rx in -4..5 {
                match lake_for_region(&seed, rx, ry) {
                    Some(l) => {
                        o.put(1.0);
                        o.put(l.x);
                        o.put(l.y);
                        o.put(l.r);
                    }
                    None => {
                        o.put(0.0);
                        o.put(0.0);
                        o.put(0.0);
                        o.put(0.0);
                    }
                }
            }
        }
        for cy in -12..13 {
            for cx in -12..13 {
                let mut rects: Vec<[f64; 4]> = Vec::new();
                let lakes = lakes_near(&seed, &mut cache.lakes, cx, cy, &mut rects);
                let mut lobes = Lobes::new();
                o.put(zone_for_chunk(&seed, &lakes, &mut lobes, cx, cy) as f64);
            }
        }
    }
    // 14 height layers: raw altitude and hill layers (pure noise) at points
    for k in 0..N {
        let seed = original(SEEDS[k % 6]);
        let x = r.coord(120000.0);
        let y = r.coord(120000.0);
        o.put(altitude_raw(seed.sh, x, y));
        let dune = ((r.next() & 1) as f64) * 1.0;
        let factor = ((r.next() % 1000) as f64) / 1000.0;
        o.put(hills_raw(seed.sh, x, y, dune, factor));
    }
    // 15 the ground height of the whole field (lattice, lots, lakes) at points
    for k in 0..90 {
        let seed = original(SEEDS[k % 3]);
        let x = r.coord(60000.0);
        let y = r.coord(60000.0);
        o.put(x);
        o.put(y);
        o.put(ground_height(&seed, &mut cache, x, y));
    }

    // 16 hashInt of world-chunk.js
    for k in 0..N {
        let x = r.next() as i32;
        let y = if k % 2 == 1 { r.small(2000) - 1000 } else { r.next() as i32 };
        o.put(hash_int(x, y) as f64);
    }

    // 17 lake cover rectangles of the regions around the origin (spawn regions excluded: the game forces their lakes)
    for si in 0..3 {
        let seed = original(SEEDS[si]);
        for ry in -3..4 {
            for rx in -3..4 {
                if (rx == 0 || rx == -1) && (ry == 0 || ry == -1) {
                    continue;
                }
                let s = cache.lakes.slot(&seed, rx, ry);
                if !cache.lakes.s[s].has {
                    o.put(0.0);
                    o.put(0.0);
                    o.put(0.0);
                    continue;
                }
                o.put(1.0);
                let n = cache.lakes.s[s].rects.len();
                o.put(n as f64);
                let mut cs = 0.0;
                for i in 0..n {
                    let q = cache.lakes.s[s].rects[i];
                    cs += ((i + 1) as f64) * (q[0] * 3.0 + q[1] * 5.0 + q[2] * 7.0 + q[3] * 11.0);
                }
                o.put(cs);
            }
        }
    }
    // 18 depth and state of those lakes at fixed points
    for si in 0..3 {
        let seed = original(SEEDS[si]);
        for ry in -3..4 {
            for rx in -3..4 {
                if (rx == 0 || rx == -1) && (ry == 0 || ry == -1) {
                    continue;
                }
                let s = cache.lakes.slot(&seed, rx, ry);
                if !cache.lakes.s[s].has {
                    continue;
                }
                let l = cache.lakes.s[s].lake;
                let f = cache.lakes.s[s].field;
                for k in 0..8 {
                    let px = l.x + (((k % 4) as f64) - 1.5) * 0.45 * l.r;
                    let py = l.y + (((k / 4) as f64) - 0.5) * 0.7 * l.r;
                    o.put(depth(&f, px, py));
                    o.put(state(&f, px, py) as f64);
                }
            }
        }
    }

    // write: 8 bytes per value
    let n = o.v.len();
    let mut buf = vec![0u8; n * 8];
    for i in 0..n {
        let b = o.v[i].to_bits().to_le_bytes();
        for j in 0..8 {
            buf[i * 8 + j] = b[j];
        }
    }
    let mut out = std::io::stdout();
    let _ = out.write_all(&buf);
    let _ = out.flush();
}
