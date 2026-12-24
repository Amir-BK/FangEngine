// reliefcheck - looks at the mountain layer (worldgen::relief) without drawing a frame.
//   reliefcheck map SEED OUT.ppm [PIXELS [CHUNKS_PER_PIXEL [CX CY]]]   a top-down height map (grey = height with a hill shade; blue lakes,
//                                                                      red roads, yellow towns, magenta airfields); default 1000 pixels, 2 chunks
//                                                                      a pixel (60 km square) round chunk (0, 0)
//   reliefcheck stats SEED                                            numbers over 2000 x 2000 chunks (the layer, the ground of sampled
//                                                                      chunks, road grades, pad heights) with the layer on and off
//   reliefcheck ceiling SEED                                          how high a mountain could go if it had to stay a gentle slope away from
//                                                                      every lake and road (the reason the layer keeps settlements out)
//   reliefcheck wet SEED [HALF_KM [CX_KM CY_KM]]                      fails if a road or a house pad stands in a lake (grid and organic towns)
// Every number is printed as an integer or a fixed-point text built by hand.

use std::time::Instant;

use worldgen::airfield::Airfield;
use worldlib::flight::Flight;
use worldgen::colour::{snow_cover, snow_of, Look};
use worldlib::chunk;
use worldlib::fardetail;
use worldlib::farmap;
use worldlib::gfx::Pal;
use worldgen::hash::Seed;
use worldgen::noise::vnoise2;
use worldgen::relief;
use worldgen::roads::{connector, connector_raw, hub, town_at, OMT_F, TOWN_REGION};
use worldgen::terrain::{altitude_raw, spawn_mask, Cache, Ctx};
use worldgen::water::depth;
use worldgen::zones::{lake_for_region, LakeCache, CHUNK_F, REGION};

fn fx(v: f64, d: u32) -> String {
    let mut scale = 1.0f64;
    for _ in 0..d {
        scale = scale * 10.0;
    }
    let neg = v < 0.0;
    let a = if neg { -v } else { v };
    let n = (a * scale + 0.5) as u64;
    let s = scale as u64;
    let ip = n / s;
    let fp = n % s;
    let mut out = String::new();
    if neg && n != 0 {
        out.push('-');
    }
    out.push_str(&ip.to_string());
    if d > 0 {
        out.push('.');
        let f = fp.to_string();
        for _ in f.len()..(d as usize) {
            out.push('0');
        }
        out.push_str(&f);
    }
    out
}

const GU: f64 = 100.0 / 3.0; // game units per metre

fn seed_of(name: &str, relief: bool) -> Seed {
    let mut s = Seed::new(name);
    s.relief = relief;
    s
}

// ground of the world as the chunks draw it, roughly: the long-wave altitude (the lakes' fade left out) and the layer
fn coarse(seed: &Seed, x: f64, y: f64) -> f64 {
    let base = altitude_raw(seed.sh, x, y) * spawn_mask(x, y) + worldgen::upland::height(seed, x, y);
    if seed.relief {
        base + relief::height(seed, x, y)
    } else {
        base
    }
}

// ---------------------------------------------------------------- the map

fn put_px(img: &mut Vec<u8>, w: i32, h: i32, px: i32, py: i32, c: [u8; 3]) {
    if px < 0 || py < 0 || px >= w || py >= h {
        return;
    }
    let k = ((py * w + px) as usize) * 3;
    if k + 2 < img.len() {
        img[k] = c[0];
        img[k + 1] = c[1];
        img[k + 2] = c[2];
    }
}

fn line_px(img: &mut Vec<u8>, w: i32, h: i32, x0: f64, y0: f64, x1: f64, y1: f64, c: [u8; 3]) {
    let n = (((x1 - x0).abs() + (y1 - y0).abs()) as i32).max(1) * 2;
    for s in 0..(n + 1) {
        let f = (s as f64) / (n as f64);
        put_px(img, w, h, (x0 + (x1 - x0) * f) as i32, (y0 + (y1 - y0) * f) as i32, c);
    }
}

fn map(name: &str, out: &str, size: i32, cpp: i32, ccx: i32, ccy: i32) {
    let seed = seed_of(name, true);
    let unit = (cpp as f64) * CHUNK_F; // world units a pixel covers
    let wx0 = (ccx as f64) * CHUNK_F - (size as f64) * unit * 0.5;
    let wy0 = (ccy as f64) * CHUNK_F - (size as f64) * unit * 0.5;
    let mut img: Vec<u8> = vec![0u8; (size * size * 3) as usize];
    for py in 0..size {
        for px in 0..size {
            let x = wx0 + ((px as f64) + 0.5) * unit;
            let y = wy0 + ((py as f64) + 0.5) * unit;
            let h = coarse(&seed, x, y);
            let hx = coarse(&seed, x + unit, y) - coarse(&seed, x - unit, y);
            let hy = coarse(&seed, x, y + unit) - coarse(&seed, x, y - unit);
            let shade = (-(hx + hy) * 0.012).max(-90.0).min(90.0);
            let g = (40.0 + 190.0 * (h / 30000.0).min(1.0) + shade).max(0.0).min(255.0) as u8;
            put_px(&mut img, size, size, px, py, [g, g, g]);
        }
    }
    let to_px = |x: f64| (x - wx0) / unit;
    let to_py = |y: f64| (y - wy0) / unit;
    // lakes (the candidate's disc), regions are 8000 units
    let rx0 = (wx0 / 8000.0).floor() as i32 - 1;
    let rx1 = ((wx0 + (size as f64) * unit) / 8000.0).floor() as i32 + 1;
    let ry0 = (wy0 / 8000.0).floor() as i32 - 1;
    let ry1 = ((wy0 + (size as f64) * unit) / 8000.0).floor() as i32 + 1;
    for ry in ry0..(ry1 + 1) {
        for rx in rx0..(rx1 + 1) {
            if let Some(l) = lake_for_region(&seed, rx, ry) {
                let r = (l.r / unit).max(1.0);
                let cx = to_px(l.x);
                let cy = to_py(l.y);
                let ri = r.ceil() as i32;
                for dy in -ri..(ri + 1) {
                    for dx in -ri..(ri + 1) {
                        if ((dx * dx + dy * dy) as f64) <= r * r {
                            put_px(&mut img, size, size, (cx as i32) + dx, (cy as i32) + dy, [40, 90, 220]);
                        }
                    }
                }
            }
        }
    }
    // roads: the connectors between the hubs of neighbouring regions, and the towns
    let span = (TOWN_REGION as f64) * OMT_F;
    let tx0 = (wx0 / span).floor() as i32 - 1;
    let tx1 = ((wx0 + (size as f64) * unit) / span).floor() as i32 + 1;
    let ty0 = (wy0 / span).floor() as i32 - 1;
    let ty1 = ((wy0 + (size as f64) * unit) / span).floor() as i32 + 1;
    let mut cache = Cache::new();
    cache.air.on = true;
    let mut afs: Vec<Airfield> = Vec::new();
    for ty in ty0..(ty1 + 1) {
        for tx in tx0..(tx1 + 1) {
            let a = hub(&seed, tx, ty);
            let e = hub(&seed, tx + 1, ty);
            let s = hub(&seed, tx, ty + 1);
            for pass in 0..2 {
                let runs = if pass == 0 { connector(&seed, a.0, a.1, e.0, e.1, true) } else { connector(&seed, a.0, a.1, s.0, s.1, false) };
                for q in 0..runs.n {
                    let r = runs.r[q];
                    line_px(&mut img, size, size, to_px((r[0] as f64) * OMT_F), to_py((r[1] as f64) * OMT_F), to_px((r[2] as f64) * OMT_F), to_py((r[3] as f64) * OMT_F), [225, 40, 40]);
                }
            }
            let t = town_at(&seed, tx, ty);
            if t.ok {
                let px = to_px((t.cx as f64) * OMT_F) as i32;
                let py = to_py((t.cy as f64) * OMT_F) as i32;
                let rr = if t.class == 2 { 3 } else if t.class == 1 { 2 } else { 1 };
                for dy in -rr..(rr + 1) {
                    for dx in -rr..(rr + 1) {
                        put_px(&mut img, size, size, px + dx, py + dy, [250, 220, 40]);
                    }
                }
                if t.class >= 1 {
                    let af = cache.air.get(&seed, &mut cache.towns, &mut cache.lakes, &t);
                    if af.ok {
                        afs.push(af);
                    }
                }
            }
        }
    }
    for k in 0..afs.len() {
        let a = afs[k].threshold_a();
        let b = afs[k].threshold_b();
        line_px(&mut img, size, size, to_px(a.0), to_py(a.1), to_px(b.0), to_py(b.1), [255, 0, 255]);
        line_px(&mut img, size, size, to_px(a.0) + 1.0, to_py(a.1), to_px(b.0) + 1.0, to_py(b.1), [255, 0, 255]);
    }
    let mut data: Vec<u8> = format!("P6\n{} {}\n255\n", size, size).into_bytes();
    for k in 0..img.len() {
        data.push(img[k]);
    }
    match std::fs::write(out, &data) {
        Ok(_) => println!("wrote {} ({} x {} pixels, {} chunks a pixel, {} airfields)", out, size, size, cpp, afs.len()),
        Err(_) => {
            println!("cannot write {}", out);
            std::process::exit(1);
        }
    }
}

// ---------------------------------------------------------------- statistics

struct Acc {
    n: u64,
    max: f64,
    over50: u64,
    over150: u64,
    slope_max: f64,
    slopes: Vec<f32>,
}

// reliefcheck spots SEED CX CY R: towns (and the airfields of the larger ones) within R units of (CX, CY), with the nearest high ground (layer over
// 2400 units) found along 24 directions up to 30000 units: where to stand for a picture of mountains behind a town or an airfield.
fn spots(name: &str, cx: f64, cy: f64, rr: f64) {
    let seed = seed_of(name, true);
    let span = (TOWN_REGION as f64) * OMT_F;
    let tx0 = ((cx - rr) / span).floor() as i32;
    let tx1 = ((cx + rr) / span).floor() as i32;
    let ty0 = ((cy - rr) / span).floor() as i32;
    let ty1 = ((cy + rr) / span).floor() as i32;
    let mut cache = Cache::new();
    cache.air.on = true;
    for ty in ty0..(ty1 + 1) {
        for tx in tx0..(tx1 + 1) {
            let t = town_at(&seed, tx, ty);
            if !t.ok {
                continue;
            }
            let x = (t.cx as f64) * OMT_F;
            let y = (t.cy as f64) * OMT_F;
            // the nearest high ground (over 270 m) in 24 directions, and the highest ground on that ray
            let mut best_d = 1.0e9;
            let mut best_a = 0.0;
            let mut best_h = 0.0;
            for k in 0..24 {
                let a = 6.283185307179586 * (k as f64) / 24.0;
                let mut d = 4000.0;
                while d <= 150000.0 {
                    if relief::height(&seed, x + d * a.cos(), y + d * a.sin()) > 9000.0 {
                        if d < best_d {
                            best_d = d;
                            best_a = a;
                            let mut top = 0.0;
                            let mut e = d;
                            while e < d + 60000.0 {
                                let h = relief::height(&seed, x + e * a.cos(), y + e * a.sin());
                                if h > top {
                                    top = h;
                                }
                                e += 1000.0;
                            }
                            best_h = top;
                        }
                        break;
                    }
                    d += 2000.0;
                }
            }
            if best_d > 150000.0 {
                continue;
            }
            let mut line = format!("town class {} at ({}, {}): high ground (over 270 m) {} units away towards {} deg (0 east, 90 south), up to {} m on that line behind it", t.class, fx(x, 0), fx(y, 0), fx(best_d, 0), fx(best_a.to_degrees(), 0), fx(best_h / GU, 0));
            if t.class >= 1 {
                let af = cache.air.get(&seed, &mut cache.towns, &mut cache.lakes, &t);
                if af.ok {
                    // the high ground (over 270 m) and the foot of the nearest range, as seen from the airfield's own centre
                    let mut fd = 1.0e9;
                    let mut fa = 0.0;
                    let mut ft = 0.0;
                    let mut foot = 1.0e9;
                    for k in 0..72 {
                        let a = 6.283185307179586 * (k as f64) / 72.0;
                        let mut d = 1000.0;
                        let mut top = 0.0;
                        let mut first = 1.0e9;
                        while d <= 150000.0 {
                            let h = relief::height(&seed, af.cx + d * a.cos(), af.cy + d * a.sin());
                            if h > 0.0 && first > 1.0e8 {
                                first = d;
                            }
                            if h > top {
                                top = h;
                            }
                            if h > 9000.0 && d < fd {
                                fd = d;
                                fa = a;
                                ft = top;
                            }
                            d += 1000.0;
                        }
                        if first < foot {
                            foot = first;
                        }
                    }
                    line.push_str(&format!("; seen from the airfield: foot of the nearest range {} units away, high ground (over 270 m) {} units away towards compass {} deg, {} m high on that line", fx(foot, 0), fx(fd, 0), fx(((fa.to_degrees() + 90.0) + 360.0) % 360.0, 0), fx(ft / GU, 0)));
                    line.push_str(&format!("; airfield at ({}, {}) axis ({}, {}) alt {}, standing view yaw {} rad, looking at {} deg heading", fx(af.cx, 0), fx(af.cy, 0), fx(af.dx, 2), fx(af.dy, 2), fx(af.alt, 0), fx(Flight::arrival_at(&af, false).2 as f64, 3), fx(-(Flight::arrival_at(&af, false).2 as f64).to_degrees(), 0)));
                }
            }
            println!("{}", line);
        }
    }
}

fn pct(v: &mut Vec<f32>, p: f64) -> f64 {
    if v.len() == 0 {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = (((v.len() - 1) as f64) * p) as usize;
    v[i] as f64
}

fn slope_coarse(seed: &Seed, x: f64, y: f64) -> f64 {
    let d = 100.0;
    let gx = (coarse(seed, x + d, y) - coarse(seed, x - d, y)) / (2.0 * d);
    let gy = (coarse(seed, x, y + d) - coarse(seed, x, y - d)) / (2.0 * d);
    (gx * gx + gy * gy).sqrt()
}

fn layer_stats(name: &str) {
    println!("-- {}: the layer and the long-wave altitude over 2000 x 2000 chunks (one sample every 4 chunks), heights in metres, slopes in per cent", name);
    for pass in 0..2 {
        let seed = seed_of(name, pass == 1);
        let mut a = Acc { n: 0, max: 0.0, over50: 0, over150: 0, slope_max: 0.0, slopes: Vec::new() };
        let mut cover = 0u64;
        for j in 0..500 {
            for i in 0..500 {
                let x = ((i * 4 - 1000) as f64) * CHUNK_F + 500.0;
                let y = ((j * 4 - 1000) as f64) * CHUNK_F + 500.0;
                let h = coarse(&seed, x, y) / GU;
                a.n += 1;
                if h > a.max {
                    a.max = h;
                }
                if h > 50.0 {
                    a.over50 += 1;
                }
                if h > 150.0 {
                    a.over150 += 1;
                }
                if pass == 1 && relief::height(&seed, x, y) > 0.0 {
                    cover += 1;
                }
                let s = slope_coarse(&seed, x, y);
                if s > a.slope_max {
                    a.slope_max = s;
                }
                a.slopes.push(s as f32);
            }
        }
        let p99 = pct(&mut a.slopes, 0.99);
        let p50 = pct(&mut a.slopes, 0.5);
        println!(
            "relief {}: max height {} m, ground above 50 m {}%, above 150 m {}%, slope max {}%, 99th percentile {}%, median {}%{}",
            if pass == 1 { "on " } else { "off" },
            fx(a.max, 0),
            fx(100.0 * (a.over50 as f64) / (a.n as f64), 2),
            fx(100.0 * (a.over150 as f64) / (a.n as f64), 2),
            fx(100.0 * a.slope_max, 1),
            fx(100.0 * p99, 1),
            fx(100.0 * p50, 1),
            if pass == 1 { format!(", layer covers {}% of the area", fx(100.0 * (cover as f64) / (a.n as f64), 1)) } else { String::new() }
        );
    }
}

// the largest height difference of the free field over a rotated pad rectangle [cx, cy, lx, ly, half l, half w, ...]
fn pad_spread(c: &Ctx, p: &[f64; 9], rotated: bool) -> f64 {
    let mut lo: f64 = 1.0e12;
    let mut hi: f64 = -1.0e12;
    for a in 0..9 {
        for b in 0..5 {
            let fu = ((a as f64) - 4.0) / 4.0;
            let fv = ((b as f64) - 2.0) / 2.0;
            let (x, y) = if rotated {
                (p[0] + p[2] * p[4] * fu - p[3] * p[5] * fv, p[1] + p[3] * p[4] * fu + p[2] * p[5] * fv)
            } else {
                (p[0] + (p[2] - p[0]) * (fu * 0.5 + 0.5), p[1] + (p[3] - p[1]) * (fv * 0.5 + 0.5))
            };
            let h = c.free(x, y);
            if h < lo {
                lo = h;
            }
            if h > hi {
                hi = h;
            }
        }
    }
    hi - lo
}

fn chunk_stats(name: &str) {
    println!("-- {}: the ground of sampled chunks (a Ctx each, one chunk in 25 over 2000 x 2000 chunks), relief on / off", name);
    let mut res_slope: Vec<Vec<f32>> = vec![Vec::new(), Vec::new()];
    let mut max_h = [0.0f64; 2];
    let mut n_nodes = [0u64; 2];
    let mut over50 = [0u64; 2];
    let mut over150 = [0u64; 2];
    let mut slope_max = [0.0f64; 2];
    let mut grade_max = [0.0f64; 2];
    let mut road_nodes = [0u64; 2];
    let mut pad_max = [0.0f64; 2];
    let mut air_max = [0.0f64; 2];
    let mut n_pads = [0u64; 2];
    let mut n_air = [0u64; 2];
    let mut n_chunks = 0u64;
    for pass in 0..2 {
        let seed = seed_of(name, pass == 0);
        let mut cache = Cache::new();
        cache.air.on = true;
        for j in 0..80 {
            for i in 0..80 {
                let cx = i * 25 - 1000;
                let cy = j * 25 - 1000;
                let c = Ctx::new(&seed, &mut cache, cx, cy);
                if pass == 0 {
                    n_chunks += 1;
                }
                let ox = (cx as f64) * CHUNK_F;
                let oy = (cy as f64) * CHUNK_F;
                for q in 0..11 {
                    for p in 0..11 {
                        let x = ox + (p as f64) * 100.0 + 50.0;
                        let y = oy + (q as f64) * 100.0 + 50.0;
                        if p < 10 && q < 10 {
                            let h = c.ground(x, y) / GU;
                            n_nodes[pass] += 1;
                            if h > max_h[pass] {
                                max_h[pass] = h;
                            }
                            if h > 50.0 {
                                over50[pass] += 1;
                            }
                            if h > 150.0 {
                                over150[pass] += 1;
                            }
                            let s = c.slope(x, y);
                            if s > slope_max[pass] {
                                slope_max[pass] = s;
                            }
                            res_slope[pass].push(s as f32);
                        }
                    }
                }
                // grade along the lattice roads: 100-unit steps along every segment of the chunk's window
                for k in 0..c.lat.nseg {
                    let sg = c.lat.seg[k];
                    let ax = (sg[0] as f64) * OMT_F;
                    let ay = (sg[1] as f64) * OMT_F;
                    let bx = (sg[2] as f64) * OMT_F;
                    let by = (sg[3] as f64) * OMT_F;
                    // only the part inside the chunk's own square knows its nodes
                    let mut prev = 0.0;
                    let mut have = false;
                    for t in 0..10 {
                        let f = (t as f64) / 9.0;
                        let x = ax + (bx - ax) * f;
                        let y = ay + (by - ay) * f;
                        if x < ox || x > ox + CHUNK_F || y < oy || y > oy + CHUNK_F {
                            have = false;
                            continue;
                        }
                        let h = c.ground(x, y);
                        if have {
                            let step = (((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt()) / 9.0;
                            let g = (h - prev).abs() / step.max(1.0);
                            if g > grade_max[pass] {
                                grade_max[pass] = g;
                            }
                            road_nodes[pass] += 1;
                        }
                        prev = h;
                        have = true;
                    }
                }
                for k in 0..c.npads {
                    let d = pad_spread(&c, &c.pads[k], false);
                    n_pads[pass] += 1;
                    if d > pad_max[pass] {
                        pad_max[pass] = d;
                    }
                }
                for k in 0..c.rpads.len() {
                    let d = pad_spread(&c, &c.rpads[k], true);
                    n_pads[pass] += 1;
                    if d > pad_max[pass] {
                        pad_max[pass] = d;
                    }
                }
                for k in 0..c.apads.len() {
                    let d = pad_spread(&c, &c.apads[k], true);
                    n_air[pass] += 1;
                    if d > air_max[pass] {
                        air_max[pass] = d;
                    }
                }
            }
        }
    }
    println!("{} chunks sampled", n_chunks);
    for pass in 0..2 {
        let p99 = pct(&mut res_slope[pass], 0.99);
        println!(
            "relief {}: max ground {} m, above 50 m {}%, above 150 m {}% | slope max {}%, 99th percentile {}% | max road grade {}% over {} steps | lot pads {} (largest height spread {} m), airfield pads {} (largest spread {} m)",
            if pass == 0 { "on " } else { "off" },
            fx(max_h[pass], 0),
            fx(100.0 * (over50[pass] as f64) / (n_nodes[pass] as f64), 2),
            fx(100.0 * (over150[pass] as f64) / (n_nodes[pass] as f64), 2),
            fx(100.0 * slope_max[pass], 1),
            fx(100.0 * p99, 1),
            fx(100.0 * grade_max[pass], 1),
            road_nodes[pass],
            n_pads[pass],
            fx(pad_max[pass] / GU, 2),
            n_air[pass],
            fx(air_max[pass] / GU, 2)
        );
    }
}


// reliefcheck shape SEED: the layer alone over 2000 x 2000 chunks (a sample every 4 chunks) and, for the largest steps, a dense pass: heights in
// metres, the share of the ground above 50 / 150 / 400 m, the slope (the 100-unit mesh's, as a ratio) inside the footprints, the largest
// height step between adjacent mesh nodes (100 units) and between adjacent texels of the far map (2000 units), the highest point.
fn shape(name: &str) {
    let seed = seed_of(name, true);
    let sh = seed.sh;
    let mut n = 0u64;
    let mut inside = 0u64;
    let mut over = [0u64; 4];
    let mut hmax = 0.0f64;
    let mut hmax_at = (0.0f64, 0.0f64);
    let mut slopes: Vec<f32> = Vec::new();
    let mut steps2: Vec<f32> = Vec::new();
    let mut best: Vec<[f64; 3]> = Vec::new();
    for j in 0..500 {
        for i in 0..500 {
            let x = ((i * 4 - 1000) as f64) * CHUNK_F + 500.0;
            let y = ((j * 4 - 1000) as f64) * CHUNK_F + 500.0;
            let h = relief::height_at(sh, x, y);
            n += 1;
            if h > 0.0 {
                inside += 1;
                let gx = (relief::height_at(sh, x + 50.0, y) - relief::height_at(sh, x - 50.0, y)) / 100.0;
                let gy = (relief::height_at(sh, x, y + 50.0) - relief::height_at(sh, x, y - 50.0)) / 100.0;
                let sl = (gx * gx + gy * gy).sqrt();
                slopes.push(sl as f32);
                let s2 = (relief::height_at(sh, x + 2000.0, y) - h).abs().max((relief::height_at(sh, x, y + 2000.0) - h).abs());
                steps2.push((s2 / 2000.0) as f32);
                if sl > 0.9 || h > 20000.0 {
                    best.push([x, y, sl]);
                }
            }
            if h > 50.0 * GU {
                over[0] += 1;
            }
            if h > 150.0 * GU {
                over[1] += 1;
            }
            if h > 400.0 * GU {
                over[2] += 1;
            }
            if h > 800.0 * GU {
                over[3] += 1;
            }
            if h > hmax {
                hmax = h;
                hmax_at = (x, y);
            }
        }
    }
    let p50 = pct(&mut slopes, 0.5);
    let p90 = pct(&mut slopes, 0.9);
    let p99 = pct(&mut slopes, 0.99);
    let smax = pct(&mut slopes, 1.0);
    let t50 = pct(&mut steps2, 0.5);
    let t99 = pct(&mut steps2, 0.99);
    // the dense pass: 100 x 100 nodes round up to 60 of the steep or tall samples
    let mut node_max = 0.0f64;
    let mut node_at = (0.0f64, 0.0f64);
    let mut slope_dense_max = 0.0f64;
    let mut tex_max = 0.0f64;
    let mut dense_n = 0u64;
    let mut hdense = 0.0f64;
    let stride = (best.len() / 60).max(1);
    let mut k = 0;
    while k < best.len() {
        let x0 = best[k][0] - 5000.0;
        let y0 = best[k][1] - 5000.0;
        for b in 0..100 {
            for a in 0..100 {
                let x = x0 + (a as f64) * 100.0;
                let y = y0 + (b as f64) * 100.0;
                let h = relief::height_at(sh, x, y);
                let dx = (relief::height_at(sh, x + 100.0, y) - h).abs();
                let dy = (relief::height_at(sh, x, y + 100.0) - h).abs();
                if dx.max(dy) > node_max {
                    node_max = dx.max(dy);
                    node_at = (x, y);
                }
                let hx = relief::height_at(sh, x + 2000.0, y);
                let hy = relief::height_at(sh, x, y + 2000.0);
                tex_max = tex_max.max((hx - h).abs()).max((hy - h).abs());
                let sl = ((dx * dx + dy * dy).sqrt()) / 100.0;
                slope_dense_max = slope_dense_max.max(sl);
                hdense = hdense.max(h);
                dense_n += 1;
            }
        }
        k += stride;
    }
    println!("-- {} (layer only, {} samples of 4 chunks, footprints cover {}% of them)", name, n, fx(100.0 * (inside as f64) / (n as f64), 1));
    println!(
        "highest {} m at ({}, {}); above 50 m {}%, 150 m {}%, 400 m {}%, 800 m {}% of the ground; slope inside the footprints (100-unit step) median {}%, 90th {}%, 99th {}%, largest sample {}%",
        fx(hmax / GU, 0),
        fx(hmax_at.0, 0),
        fx(hmax_at.1, 0),
        fx(100.0 * (over[0] as f64) / (n as f64), 2),
        fx(100.0 * (over[1] as f64) / (n as f64), 2),
        fx(100.0 * (over[2] as f64) / (n as f64), 2),
        fx(100.0 * (over[3] as f64) / (n as f64), 2),
        fx(100.0 * p50, 0),
        fx(100.0 * p90, 0),
        fx(100.0 * p99, 0),
        fx(100.0 * smax, 0)
    );
    println!(
        "far texels (2000 units): median step slope {}%, 99th {}%; dense pass over {} nodes of the steep and tall places (highest {} m): largest step between adjacent mesh nodes {} m ({}% of 100 units, the steepest triangle edge), largest between texels 2000 units apart {} m ({}%)",
        fx(100.0 * t50, 0),
        fx(100.0 * t99, 0),
        dense_n,
        fx(hdense / GU, 0),
        fx(node_max / GU, 2),
        fx(100.0 * node_max / 100.0, 0),
        fx(tex_max / GU, 1),
        fx(100.0 * tex_max / 2000.0, 0)
    );
    println!("largest node step at ({}, {})", fx(node_at.0, 0), fx(node_at.1, 0));
    let _ = slope_dense_max;
}


// ---------------------------------------------------------------- the settlements against the ranges, by direct sampling

// The distance from a point to the nearest point where the layer is above 0, found by looking along 24 directions in steps of 100 units out
// to `maxd` (maxd when there is none; 0 where the layer is above 0 at the point itself). Does not use the distance estimate.
fn near_height(sh: u32, x: f64, y: f64, maxd: f64) -> f64 {
    if relief::height_at(sh, x, y) > 0.0 {
        return 0.0;
    }
    let mut best = maxd;
    for k in 0..24 {
        let a = 6.283185307179586 * (k as f64) / 24.0;
        let ca = a.cos();
        let sa = a.sin();
        let mut d = 100.0;
        while d < best {
            if relief::height_at(sh, x + d * ca, y + d * sa) > 0.0 {
                best = d;
                break;
            }
            d += 100.0;
        }
    }
    best
}

struct Dist {
    v: Vec<f32>,
}

impl Dist {
    fn new() -> Dist {
        Dist { v: Vec::new() }
    }
    fn add(&mut self, d: f64) {
        self.v.push(d as f32);
    }
    // "n 123: min 0 p10 .. median .. p90 .. max .." in the unit given (units / div)
    fn text(&mut self, div: f64) -> String {
        if self.v.len() == 0 {
            return String::from("none");
        }
        let n = self.v.len();
        let a = pct(&mut self.v, 0.0) / div;
        let b = pct(&mut self.v, 0.1) / div;
        let c = pct(&mut self.v, 0.5) / div;
        let d = pct(&mut self.v, 0.9) / div;
        let e = pct(&mut self.v, 1.0) / div;
        format!("n {} min {} p10 {} median {} p90 {} max {}", n, fx(a, 2), fx(b, 2), fx(c, 2), fx(d, 2), fx(e, 2))
    }
}

// reliefcheck settle SEED [HALF_KM [CX_KM CY_KM]]: every town, connector road, lake and airfield of a square of the world (centre (CX_KM, CY_KM) km,
// default (12, 9) = (400000, 300000) units; half side HALF_KM km, default 25), and the lots and airfield pads of one chunk in 9 of it, with the
// layer on and off. Prints how many each loses, how far the ones it drops really are from the nearest ground the layer lifts (against the margin they
// were dropped for), and every kept one that is
// closer than the safety distance (SAFE, 600 units) to such ground. The truth is the height itself, sampled around each item.
fn settle(name: &str, half_km: f64, centre_km: [f64; 2]) {
    let on = seed_of(name, true);
    let off = seed_of(name, false);
    let sh = on.sh;
    let half = half_km * 1000.0 * GU;
    let cx0 = centre_km[0] * 1000.0 * GU;
    let cy0 = centre_km[1] * 1000.0 * GU;
    let safe = 600.0;
    let span = (TOWN_REGION as f64) * OMT_F;
    let tx0 = ((cx0 - half) / span).floor() as i32;
    let tx1 = ((cx0 + half) / span).floor() as i32;
    let ty0 = ((cy0 - half) / span).floor() as i32;
    let ty1 = ((cy0 + half) / span).floor() as i32;
    println!("-- {}: {} x {} km square, relief on against off (safety distance {} units = {} m)", name, fx(2.0 * half_km, 0), fx(2.0 * half_km, 0), fx(safe, 0), fx(safe / GU, 0));
    // the area: how much of the ground is under a range, and within the margins of one (a grid sample every 1500 units)
    {
        let n = ((2.0 * half) / 1500.0) as i32;
        let mut total = 0u64;
        let mut under = 0u64;
        let mut within = [0u64; 4];
        let margins = [1200.0, 11000.0, 14000.0, 45000.0];
        for j in 0..n {
            for i in 0..n {
                let x = cx0 - half + ((i as f64) + 0.5) * 1500.0;
                let y = cy0 - half + ((j as f64) + 0.5) * 1500.0;
                if x < -108000.0 {
                    continue;
                }
                total += 1;
                if relief::height_at(sh, x, y) > 0.0 {
                    under += 1;
                }
                let d = relief::range_dist_at(sh, x, y);
                for m in 0..4 {
                    if d < margins[m] {
                        within[m] += 1;
                    }
                }
            }
        }
        println!(
            "land area: {}% under a range; within 1200 units of one {}%, 11000 {}%, 14000 {}%, 45000 {}% (by the distance estimate)",
            fx(100.0 * (under as f64) / (total as f64), 1),
            fx(100.0 * (within[0] as f64) / (total as f64), 1),
            fx(100.0 * (within[1] as f64) / (total as f64), 1),
            fx(100.0 * (within[2] as f64) / (total as f64), 1),
            fx(100.0 * (within[3] as f64) / (total as f64), 1)
        );
    }
    // towns, connectors, airfields
    let mut towns_off = 0;
    let mut towns_on = 0;
    let mut t_drop = Dist::new();
    let mut t_keep = Dist::new();
    let mut t_bad = 0;
    let mut conn_off = 0;
    let mut conn_on = 0;
    let mut c_drop = Dist::new();
    let mut c_bad = 0;
    let mut c_keep = Dist::new();
    let mut af_off = 0;
    let mut af_on = 0;
    let mut a_drop = Dist::new();
    let mut a_keep = Dist::new();
    let mut a_bad = 0;
    let mut cache_off = Cache::new();
    cache_off.air.on = true;
    let mut cache_on = Cache::new();
    cache_on.air.on = true;
    for ty in ty0..(ty1 + 1) {
        for tx in tx0..(tx1 + 1) {
            let t0 = town_at(&off, tx, ty);
            let t1 = town_at(&on, tx, ty);
            if t0.ok {
                towns_off += 1;
            }
            if t1.ok {
                towns_on += 1;
            }
            if t0.ok {
                let x = (t0.cx as f64) * OMT_F;
                let y = (t0.cy as f64) * OMT_F;
                let reach = ((t0.size as f64) + 2.5) * OMT_F;
                let margin = reach + relief::TOWN_MARGIN;
                let d = near_height(sh, x, y, 3.0 * margin + 4000.0);
                if !t1.ok {
                    t_drop.add(d / margin);
                    if d > 1.5 * margin {
                        println!("  town dropped, but lifted ground is {} margins away: ({}, {}) size {} estimate {}", fx(d / margin, 2), fx(x, 0), fx(y, 0), t0.size, fx(relief::range_dist_at(sh, x, y), 0));
                    }
                } else {
                    t_keep.add(d / margin);
                    if d < reach + safe {
                        t_bad += 1;
                    }
                }
            }
            if t0.ok && t0.class >= 1 {
                let a0 = cache_off.air.get(&off, &mut cache_off.towns, &mut cache_off.lakes, &t0);
                if a0.ok {
                    af_off += 1;
                    // the airfield of the same town with the layer on (none when the town or its site was dropped)
                    let mut kept = false;
                    let mut a1 = a0;
                    if t1.ok {
                        a1 = cache_on.air.get(&on, &mut cache_on.towns, &mut cache_on.lakes, &t1);
                        kept = a1.ok;
                    }
                    let d = near_height(sh, a0.cx, a0.cy, 3.0 * relief::AIR_MARGIN);
                    if kept {
                        af_on += 1;
                        a_keep.add(d / relief::AIR_MARGIN);
                        // its pads: every corner and the middle of the runway and the apron
                        let p = a1.pads();
                        for q in 0..2 {
                            for ca in 0..9 {
                                let fu = ((ca % 3) as f64) - 1.0;
                                let fv = ((ca / 3) as f64) - 1.0;
                                let x = p[q][0] + p[q][2] * p[q][4] * fu - p[q][3] * p[q][5] * fv;
                                let y = p[q][1] + p[q][3] * p[q][4] * fu + p[q][2] * p[q][5] * fv;
                                if near_height(sh, x, y, safe) < safe {
                                    a_bad += 1;
                                }
                            }
                        }
                    } else {
                        a_drop.add(d / relief::AIR_MARGIN);
                    }
                }
            }
            // connectors of this region: east and south
            let a = hub(&off, tx, ty);
            let e = hub(&off, tx + 1, ty);
            let so = hub(&off, tx, ty + 1);
            let a1 = hub(&on, tx, ty);
            let e1 = hub(&on, tx + 1, ty);
            let s1 = hub(&on, tx, ty + 1);
            for pass in 0..2 {
                let r0 = if pass == 0 { connector(&off, a.0, a.1, e.0, e.1, true) } else { connector(&off, a.0, a.1, so.0, so.1, false) };
                let r1 = if pass == 0 { connector(&on, a1.0, a1.1, e1.0, e1.1, true) } else { connector(&on, a1.0, a1.1, s1.0, s1.1, false) };
                if r0.n > 0 {
                    conn_off += 1;
                }
                // a kept connector is the one the layer-on world has (its hubs may have moved where a town was dropped); a dropped one is
                // measured as the layer-off world has it
                let rk = if r1.n > 0 {
                    r1
                } else if pass == 0 {
                    connector_raw(&on, a1.0, a1.1, e1.0, e1.1, true)
                } else {
                    connector_raw(&on, a1.0, a1.1, s1.0, s1.1, false)
                };
                if rk.n > 0 {
                    // the nearest ground of the layer to the run, sampled every 400 units
                    let mut dm = 1.0e9f64;
                    for q in 0..rk.n {
                        let rr = rk.r[q];
                        let x0 = (rr[0] as f64) * OMT_F;
                        let y0 = (rr[1] as f64) * OMT_F;
                        let x1 = (rr[2] as f64) * OMT_F;
                        let y1 = (rr[3] as f64) * OMT_F;
                        let len = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
                        let steps = ((len / 400.0).ceil() as i32).max(1);
                        for k in 0..(steps + 1) {
                            let f = (k as f64) / (steps as f64);
                            let d = near_height(sh, x0 + (x1 - x0) * f, y0 + (y1 - y0) * f, 4.0 * relief::ROAD_MARGIN);
                            if d < dm {
                                dm = d;
                            }
                        }
                    }
                    if r1.n > 0 {
                        conn_on += 1;
                        c_keep.add(dm / relief::ROAD_MARGIN);
                        if dm < safe {
                            c_bad += 1;
                            println!("  kept road within {} units of lifted ground, first run ({}, {}) - ({}, {})", fx(dm, 0), fx((r1.r[0][0] as f64) * OMT_F, 0), fx((r1.r[0][1] as f64) * OMT_F, 0), fx((r1.r[0][2] as f64) * OMT_F, 0), fx((r1.r[0][3] as f64) * OMT_F, 0));
                        }
                    } else {
                        c_drop.add(dm / relief::ROAD_MARGIN);
                    }
                }
            }
        }
    }
    println!("towns: {} off, {} on ({}% lost); a dropped town's distance to the nearest ground the layer lifts, in margins (reach of its streets + {}): {}", towns_off, towns_on, fx(100.0 * ((towns_off - towns_on) as f64) / (towns_off as f64), 1), fx(relief::TOWN_MARGIN, 0), t_drop.text(1.0));
    println!("  kept towns, same measure: {}; kept towns with their reach + safety distance not clear of the layer: {}", t_keep.text(1.0), t_bad);
    println!("connector roads: {} off, {} on ({}% lost); a dropped one's (as the layer-on hubs would have it) nearest approach to lifted ground, in margins ({}): {}", conn_off, conn_on, fx(100.0 * ((conn_off - conn_on) as f64) / (conn_off as f64), 1), fx(relief::ROAD_MARGIN, 0), c_drop.text(1.0));
    println!("  kept roads, same measure: {}; kept roads closer than the safety distance: {}", c_keep.text(1.0), c_bad);
    println!("airfields: {} off, {} on ({}% lost); a dropped one's distance from its centre to lifted ground, in margins ({}): {}", af_off, af_on, fx(100.0 * ((af_off - af_on) as f64) / (af_off as f64), 1), fx(relief::AIR_MARGIN, 0), a_drop.text(1.0));
    println!("  kept airfields, same measure: {}; kept airfield pads (9 points of the runway and the apron) closer than the safety distance: {}", a_keep.text(1.0), a_bad);
    // lakes
    let mut lakes_off = 0;
    let mut lakes_on = 0;
    let mut l_drop = Dist::new();
    let mut l_keep = Dist::new();
    let mut l_bad = 0;
    let rx0 = ((cx0 - half) / 8000.0).floor() as i32;
    let rx1 = ((cx0 + half) / 8000.0).floor() as i32;
    let ry0 = ((cy0 - half) / 8000.0).floor() as i32;
    let ry1 = ((cy0 + half) / 8000.0).floor() as i32;
    for ry in ry0..(ry1 + 1) {
        for rx in rx0..(rx1 + 1) {
            let l0 = lake_for_region(&off, rx, ry);
            let l1 = lake_for_region(&on, rx, ry);
            if let Some(l) = l0 {
                lakes_off += 1;
                let edge = l.r + 710.0;
                let margin = edge + relief::LAKE_MARGIN;
                // the nearest lifted ground to the disc: from the centre, less the radius
                let d = (near_height(sh, l.x, l.y, 3.0 * margin + 20000.0) - edge).max(0.0);
                match l1 {
                    Some(k) => {
                        let d = (near_height(sh, k.x, k.y, 3.0 * margin + 20000.0) - k.r - 710.0).max(0.0); // (it may have slid elsewhere)
                        lakes_on += 1;
                        l_keep.add(d / relief::LAKE_MARGIN);
                        if d < safe {
                            l_bad += 1;
                        }
                    }
                    None => l_drop.add(d / relief::LAKE_MARGIN),
                }
            } else if l1.is_some() {
                lakes_on += 1; // a lake that only exists with the layer on (a town that was dropped gave way to it)
            }
        }
    }
    println!("lakes: {} off, {} on ({}% lost, a few come in where a dropped town made room); a dropped one's gap between its shore (radius + 710) and lifted ground, in margins ({}): {}", lakes_off, lakes_on, fx(100.0 * ((lakes_off - lakes_on) as f64) / (lakes_off as f64), 1), fx(relief::LAKE_MARGIN, 0), l_drop.text(1.0));
    println!("  kept lakes, same measure: {}; kept lakes closer than the safety distance: {}", l_keep.text(1.0), l_bad);
    // lots and pads of one chunk in 9
    let mut lots_off = 0u64;
    let mut lots_on = 0u64;
    let mut apads_off = 0u64;
    let mut apads_on = 0u64;
    let mut p_bad = 0u64;
    let mut p_dist = Dist::new();
    let ccx0 = ((cx0 - half) / CHUNK_F) as i32;
    let ccy0 = ((cy0 - half) / CHUNK_F) as i32;
    let nch = ((2.0 * half) / CHUNK_F) as i32;
    let mut cj = 0;
    while cj < nch {
        let mut ci = 0;
        while ci < nch {
            let cx = ccx0 + ci;
            let cy = ccy0 + cj;
            if (cx as f64) * CHUNK_F < -108000.0 {
                ci += 9;
                continue;
            }
            let ox = (cx as f64) * CHUNK_F;
            let oy = (cy as f64) * CHUNK_F;
            let c0 = Ctx::new(&off, &mut cache_off, cx, cy);
            let c1 = Ctx::new(&on, &mut cache_on, cx, cy);
            // lots whose centre is in this chunk (the context holds those of the neighbours too)
            for k in 0..c0.npads {
                let p = c0.pads[k];
                let mx = (p[0] + p[2]) * 0.5;
                let my = (p[1] + p[3]) * 0.5;
                if mx >= ox && mx < ox + CHUNK_F && my >= oy && my < oy + CHUNK_F {
                    lots_off += 1;
                }
            }
            for k in 0..c0.rpads.len() {
                let p = c0.rpads[k];
                if p[0] >= ox && p[0] < ox + CHUNK_F && p[1] >= oy && p[1] < oy + CHUNK_F {
                    lots_off += 1;
                }
            }
            for k in 0..c1.npads {
                let p = c1.pads[k];
                let mx = (p[0] + p[2]) * 0.5;
                let my = (p[1] + p[3]) * 0.5;
                if mx >= ox && mx < ox + CHUNK_F && my >= oy && my < oy + CHUNK_F {
                    lots_on += 1;
                    for a in 0..9 {
                        let x = p[0] + (p[2] - p[0]) * ((a % 3) as f64) * 0.5;
                        let y = p[1] + (p[3] - p[1]) * ((a / 3) as f64) * 0.5;
                        let d = near_height(sh, x, y, 4.0 * safe);
                        p_dist.add(d);
                        if d < safe {
                            p_bad += 1;
                        }
                    }
                }
            }
            for k in 0..c1.rpads.len() {
                let p = c1.rpads[k];
                if p[0] >= ox && p[0] < ox + CHUNK_F && p[1] >= oy && p[1] < oy + CHUNK_F {
                    lots_on += 1;
                    for a in 0..9 {
                        let fu = ((a % 3) as f64) - 1.0;
                        let fv = ((a / 3) as f64) - 1.0;
                        let x = p[0] + p[2] * p[4] * fu - p[3] * p[5] * fv;
                        let y = p[1] + p[3] * p[4] * fu + p[2] * p[5] * fv;
                        let d = near_height(sh, x, y, 4.0 * safe);
                        p_dist.add(d);
                        if d < safe {
                            p_bad += 1;
                        }
                    }
                }
            }
            apads_off += c0.apads.len() as u64;
            apads_on += c1.apads.len() as u64;
            ci += 9;
        }
        cj += 9;
    }
    println!("lots (one chunk in 9): {} off, {} on ({}% lost); airfield pad rectangles in those chunks: {} off, {} on", lots_off, lots_on, fx(100.0 * ((lots_off - lots_on) as f64) / (lots_off.max(1) as f64), 1), apads_off, apads_on);
    println!("  kept lots, 9 points each: distance to lifted ground (units, searched out to {}): {}; points closer than the safety distance: {}", fx(4.0 * safe, 0), p_dist.text(1.0), p_bad);
    let bad = t_bad + c_bad + a_bad + l_bad + (p_bad as i32);
    if bad == 0 {
        println!("RESULT {}: no kept settlement within the safety distance of lifted ground", name);
    } else {
        println!("RESULT {}: {} kept items too close to lifted ground", name, bad);
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------- roads and houses in the water

// The deepest water (Ctx::depth, positive in a lake) at points every 60 units along a line, those inside the chunk at (ox, oy) only.
fn wettest(c: &Ctx, ox: f64, oy: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let len = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
    let n = ((len / 60.0).ceil() as i32).max(1);
    let mut top = -1.0e9f64;
    for s in 0..(n + 1) {
        let f = (s as f64) / (n as f64);
        let x = x0 + (x1 - x0) * f;
        let y = y0 + (y1 - y0) * f;
        if x >= ox && x < ox + CHUNK_F && y >= oy && y < oy + CHUNK_F {
            top = top.max(c.depth(x, y));
        }
    }
    top
}

// reliefcheck wet SEED HALF_KM [CX_KM CY_KM]: every lake of a square, and what the chunks round it would draw in its water: roads (the lattice's,
// an organic town's streets and its gate stubs) and house pads, with grid towns and with organic ones, the mountain layer on. Prints the
// lakes that hold some and fails if any does.
fn wet(name: &str, half_km: f64, centre: [f64; 2]) {
    let seed = seed_of(name, true);
    let km = 1000.0 * GU;
    let r0x = ((centre[0] - half_km) * km / REGION).floor() as i32;
    let r1x = ((centre[0] + half_km) * km / REGION).floor() as i32;
    let r0y = ((centre[1] - half_km) * km / REGION).floor() as i32;
    let r1y = ((centre[1] + half_km) * km / REGION).floor() as i32;
    let mut bad = 0;
    let t0 = Instant::now();
    let mut n = 0;
    for ry in r0y..(r1y + 1) {
        for rx in r0x..(r1x + 1) {
            if lake_for_region(&seed, rx, ry).is_some() {
                n += 1;
            }
        }
    }
    println!("{} regions, {} lakes: {} us a region to place", (r1x - r0x + 1) * (r1y - r0y + 1), n, fx((t0.elapsed().as_micros() as f64) / (((r1x - r0x + 1) * (r1y - r0y + 1)) as f64), 1));
    for pass in 0..2 {
        let mut cache = Cache::new();
        cache.towns.organic = pass == 1;
        let mut seed = seed;
        seed.grown = pass == 1; // as the game has them
        let mut lakes = 0;
        let mut wet_roads = 0;
        let mut wet_pads = 0;
        let mut wet_any = 0;
        for ry in r0y..(r1y + 1) {
            for rx in r0x..(r1x + 1) {
                let l = match lake_for_region(&seed, rx, ry) {
                    Some(l) => l,
                    None => continue,
                };
                lakes += 1;
                let mut roads = 0;
                let mut pads = 0;
                let mut at = [0.0f64; 2];
                for cy in ((l.y - l.r) / CHUNK_F).floor() as i32..((l.y + l.r) / CHUNK_F).floor() as i32 + 1 {
                    for cx in ((l.x - l.r) / CHUNK_F).floor() as i32..((l.x + l.r) / CHUNK_F).floor() as i32 + 1 {
                        let c = Ctx::new(&seed, &mut cache, cx, cy);
                        let ox = (cx as f64) * CHUNK_F;
                        let oy = (cy as f64) * CHUNK_F;
                        let mut lines: Vec<[f64; 4]> = Vec::new();
                        for k in 0..c.lat.nseg {
                            let s = c.lat.seg[k];
                            lines.push([(s[0] as f64) * OMT_F, (s[1] as f64) * OMT_F, (s[2] as f64) * OMT_F, (s[3] as f64) * OMT_F]);
                        }
                        for k in 0..c.opieces.len() {
                            let p = c.opieces[k];
                            lines.push([p.x1, p.y1, p.x2, p.y2]);
                        }
                        for k in 0..c.ostubs.len() {
                            let g = c.ostubs[k];
                            lines.push([g.gx, g.gy, (g.kx as f64) * OMT_F, (g.ky as f64) * OMT_F]);
                        }
                        for k in 0..lines.len() {
                            let s = lines[k];
                            if wettest(&c, ox, oy, s[0], s[1], s[2], s[3]) > 0.0 {
                                roads += 1;
                                at = [(s[0] + s[2]) * 0.5, (s[1] + s[3]) * 0.5];
                            }
                        }
                        // a pad is in the water when a line across it is
                        for k in 0..c.npads {
                            let p = c.pads[k];
                            if wettest(&c, ox, oy, p[0], p[1], p[2], p[3]).max(wettest(&c, ox, oy, p[0], p[3], p[2], p[1])) > 0.0 {
                                pads += 1;
                            }
                        }
                        for k in 0..c.rpads.len() {
                            let p = c.rpads[k];
                            let ux = p[2] * p[4];
                            let uy = p[3] * p[4];
                            let vx = -p[3] * p[5];
                            let vy = p[2] * p[5];
                            let a = wettest(&c, ox, oy, p[0] - ux - vx, p[1] - uy - vy, p[0] + ux + vx, p[1] + uy + vy);
                            let b = wettest(&c, ox, oy, p[0] + ux - vx, p[1] + uy - vy, p[0] - ux + vx, p[1] - uy + vy);
                            if a.max(b) > 0.0 {
                                pads += 1;
                            }
                        }
                    }
                }
                if roads + pads > 0 {
                    wet_any += 1;
                    if roads > 0 {
                        wet_roads += 1;
                    }
                    if pads > 0 {
                        wet_pads += 1;
                    }
                    if wet_any <= 12 {
                        println!("  lake at ({}, {}) radius {}: {} road pieces (one near {}, {}) and {} house pads in the water", fx(l.x, 0), fx(l.y, 0), fx(l.r, 0), roads, fx(at[0], 0), fx(at[1], 0), pads);
                    }
                }
            }
        }
        println!("{} towns: {} lakes, {} with a road or a house in the water ({} with roads, {} with house pads)", if pass == 1 { "organic" } else { "grid" }, lakes, wet_any, wet_roads, wet_pads);
        bad += wet_any;
    }
    if bad == 0 {
        println!("RESULT {}: no road or house stands in a lake", name);
    } else {
        println!("RESULT {}: {} lakes hold roads or houses", name, bad);
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------- the ceiling without the exclusion

fn ceiling(name: &str) {
    let seed = seed_of(name, false);
    // distance to the nearest lake edge (the candidate's disc plus its cover) and to the nearest road centre line, over a 24 km square
    let mut n = 0u64;
    let mut c3 = 0u64;
    let mut c6 = 0u64;
    let mut c10 = 0u64;
    let mut lake3 = 0u64;
    let mut lake6 = 0u64;
    let span = (TOWN_REGION as f64) * OMT_F;
    for j in 0..80 {
        for i in 0..80 {
            let x = ((i - 40) as f64) * 8000.0 + 4000.0;
            let y = ((j - 40) as f64) * 8000.0 + 4000.0;
            let mut dl: f64 = 1.0e12;
            let rx = (x / 8000.0).floor() as i32;
            let ry = (y / 8000.0).floor() as i32;
            for yy in (ry - 6)..(ry + 7) {
                for xx in (rx - 6)..(rx + 7) {
                    if let Some(l) = lake_for_region(&seed, xx, yy) {
                        let d = (((x - l.x) * (x - l.x) + (y - l.y) * (y - l.y)).sqrt() - l.r - 710.0).max(0.0);
                        if d < dl {
                            dl = d;
                        }
                    }
                }
            }
            let mut dr: f64 = 1.0e12;
            let tx = (x / span + 0.5).floor() as i32;
            let ty = (y / span + 0.5).floor() as i32;
            for yy in (ty - 2)..(ty + 2) {
                for xx in (tx - 2)..(tx + 2) {
                    let a = hub(&seed, xx, yy);
                    let e = hub(&seed, xx + 1, yy);
                    let s = hub(&seed, xx, yy + 1);
                    for pass in 0..2 {
                        let runs = if pass == 0 { connector(&seed, a.0, a.1, e.0, e.1, true) } else { connector(&seed, a.0, a.1, s.0, s.1, false) };
                        for q in 0..runs.n {
                            let r = runs.r[q];
                            let ax = (r[0] as f64) * OMT_F;
                            let ay = (r[1] as f64) * OMT_F;
                            let bx = (r[2] as f64) * OMT_F;
                            let by = (r[3] as f64) * OMT_F;
                            let vx = bx - ax;
                            let vy = by - ay;
                            let l2 = vx * vx + vy * vy;
                            let mut t = 0.0;
                            if l2 != 0.0 {
                                t = (((x - ax) * vx + (y - ay) * vy) / l2).min(1.0).max(0.0);
                            }
                            let ex = x - (ax + t * vx);
                            let ey = y - (ay + t * vy);
                            let d = (ex * ex + ey * ey).sqrt();
                            if d < dr {
                                dr = d;
                            }
                        }
                    }
                }
            }
            let d = dl.min(dr);
            // a slope of 30% away from the nearest lake or road
            let cap = 0.3 * d / GU;
            n += 1;
            if cap > 30.0 {
                c3 += 1;
            }
            if cap > 60.0 {
                c6 += 1;
            }
            if cap > 100.0 {
                c10 += 1;
            }
            let capl = 0.3 * dl / GU;
            if capl > 60.0 {
                lake3 += 1;
            }
            if capl > 120.0 {
                lake6 += 1;
            }
        }
    }
    println!(
        "-- {} (relief off, 640 x 640 region-sized steps of 8000 units): a mountain that must stay below a 30% slope away from every lake and road could be higher than 30 m on {}% of the ground, than 60 m on {}%, than 100 m on {}%; away from lakes alone higher than 60 m on {}%, than 120 m on {}%",
        name,
        fx(100.0 * (c3 as f64) / (n as f64), 1),
        fx(100.0 * (c6 as f64) / (n as f64), 1),
        fx(100.0 * (c10 as f64) / (n as f64), 1),
        fx(100.0 * (lake3 as f64) / (n as f64), 1),
        fx(100.0 * (lake6 as f64) / (n as f64), 1)
    );
}

// ---------------------------------------------------------------- what a chunk costs

// Builds 15 x 15 chunks (detail and far variant) twice with one cache, the first round warming the lakes, towns and airfields, and times the
// second: in the ranges, and on the plain, with the layer on and off.
fn bench(name: &str) {
    println!("-- {}: microseconds per chunk (15 x 15 chunks, second round with warm caches)", name);
    let spots: [[i32; 2]; 2] = [[500, 590], [-20, 40]];
    let look = Look::new();
    let pal = Pal::new();
    for sp in 0..2 {
        for pass in 0..2 {
            let seed = seed_of(name, pass == 1);
            let mut cache = Cache::new();
            cache.air.on = true;
            let mut times = [0u64; 2];
            let mut tris = [0u64; 2];
            for round in 0..2 {
                for v in 0..2 {
                    let t = Instant::now();
                    for j in 0..15 {
                        for i in 0..15 {
                            let ch = chunk::build(&seed, &mut cache, &look, &pal, spots[sp][0] + i - 7, spots[sp][1] + j - 7, v == 0);
                            if round == 1 {
                                tris[v] += ch.tris as u64;
                            }
                        }
                    }
                    if round == 1 {
                        times[v] = t.elapsed().as_micros() as u64;
                    }
                }
            }
            println!(
                "{} (chunk {}, {}), relief {}: detail {} us ({} triangles a chunk), far {} us ({} triangles a chunk)",
                if sp == 0 { "ranges" } else { "plain " },
                spots[sp][0],
                spots[sp][1],
                if pass == 1 { "on " } else { "off" },
                times[0] / 225,
                tris[0] / 225,
                times[1] / 225,
                tris[1] / 225
            );
        }
    }
}


// ---------------------------------------------------------------- the far map

// reliefcheck far SEED X Y [R [ROWS]]: bakes the far maps centred on game point (X, Y) and prints the cost (the whole map, and ROWS rows at a
// time), then compares the map with the chunks' own ground along the ring of chunks R (default 48) from the camera chunk: height differences
// (far minus chunk, game units) at the chunk nodes, and the colour differences (8-bit sRGB) between the map and the mean of the chunk's ground
// colour over a 5 x 5 spread of points.
fn far_check(name: &str, x: f64, y: f64, ring: i32, rows: usize) {
    let mut seed = seed_of(name, true);
    if std::env::var("FANG_ISLAND").is_ok() {
        seed.island = worldgen::island::DEFAULT_RADIUS;
    }
    let pal = Pal::new();
    let mut baker = farmap::FarBaker::new();
    let t = Instant::now();
    baker.bake_now(&pal, &seed, x, y);
    let ms = (t.elapsed().as_micros() as f64) / 1000.0;
    println!("far map {} x {} texels of {} units ({} km a side): whole bake {} ms ({} us a texel)", farmap::N, farmap::N, fx(farmap::TEXEL, 0), fx(farmap::extent() / GU / 1000.0, 1), fx(ms, 0), fx(ms * 1000.0 / ((farmap::N * farmap::N) as f64), 2));
    baker.start(&seed, x + farmap::extent() * 0.125, y);
    let mut worst = 0.0f64;
    let mut calls = 0;
    loop {
        let t = Instant::now();
        let done = baker.step(&pal, rows);
        let us = (t.elapsed().as_micros() as f64) / 1000.0;
        if us > worst {
            worst = us;
        }
        calls += 1;
        if done {
            break;
        }
    }
    println!("{} rows at a time: {} calls, the slowest {} ms", rows, calls, fx(worst, 2));
    // the overlap of the map in use and the one just baked (centred an eighth of the width away, one axis): the same texels of the world, so
    // heights have to agree exactly and colours too (except within 2 texels of the border, where the slope is taken against the edge)
    {
        let a = &baker.front;
        let b = &baker.back;
        let di = ((b.ox - a.ox) / farmap::TEXEL).round() as i32;
        let dj = ((b.oy - a.oy) / farmap::TEXEL).round() as i32;
        let n = farmap::N as i32;
        let mut hdiff = 0i32;
        let mut cdiff = 0i32;
        let mut cbad = 0u32;
        let mut compared = 0u32;
        for j in 2..(n - 2) {
            for i in 2..(n - 2) {
                let ai = i + di;
                let aj = j + dj;
                if ai < 2 || aj < 2 || ai >= n - 2 || aj >= n - 2 {
                    continue;
                }
                let kb = (j * n + i) as usize;
                let ka = (aj * n + ai) as usize;
                let d = ((b.height[kb] as i32) - (a.height[ka] as i32)).abs();
                if d > hdiff {
                    hdiff = d;
                }
                for c in 0..4 {
                    let e = ((b.color[kb * 4 + c] as i32) - (a.color[ka * 4 + c] as i32)).abs();
                    if e > cdiff {
                        cdiff = e;
                    }
                    if e > 0 {
                        cbad += 1;
                    }
                }
                compared += 1;
            }
        }
        println!("overlap of two maps {} texels apart ({} compared): height differs by at most {} steps of 0.25 units, colour by at most {} (of 255; {} channel values differ)", di.abs().max(dj.abs()), compared, hdiff, cdiff, cbad);
        // and their lake tables, over the regions both hold
        let rn = farmap::LAKE_REGIONS as i32;
        let ri = ((b.ox / REGION).floor() - (a.ox / REGION).floor()) as i32;
        let rj = ((b.oy / REGION).floor() - (a.oy / REGION).floor()) as i32;
        let mut lbad = 0u32;
        let mut lakes = 0u32;
        let mut both = 0u32;
        for j in 0..rn {
            for i in 0..rn {
                if i + ri < 0 || j + rj < 0 || i + ri >= rn || j + rj >= rn {
                    continue;
                }
                let kb = ((j * rn + i) as usize) * farmap::LAKE_BYTES;
                let ka = (((j + rj) * rn + i + ri) as usize) * farmap::LAKE_BYTES;
                both += 1;
                if b.lakes[kb + 6] > 0 {
                    lakes += 1;
                }
                for c in 0..farmap::LAKE_BYTES {
                    if b.lakes[kb + c] != a.lakes[ka + c] {
                        lbad += 1;
                        break;
                    }
                }
            }
        }
        println!("lake tables: {} regions in both ({} with a lake), {} records differ", both, lakes, lbad);
    }
    let ccx = (x / CHUNK_F).floor() as i32;
    let ccy = (y / CHUNK_F).floor() as i32;
    let look = Look::new();
    let mut cache = Cache::new();
    cache.air.on = true;
    let layer = &baker.front;
    // the fine map of the mountains: made in pieces after a move, it must be what it is when made at once
    let mut fine = fardetail::DetailBaker::new();
    let t = Instant::now();
    fine.bake_now(&seed, x - 20000.0, y + 14000.0);
    let whole = (t.elapsed().as_micros() as f64) / 1000.0;
    fine.start(&seed, x, y);
    let mut worst = 0.0f64;
    let mut calls = 0;
    loop {
        let t = Instant::now();
        let done = fine.step(2500);
        worst = worst.max((t.elapsed().as_micros() as f64) / 1000.0);
        calls += 1;
        if done {
            break;
        }
    }
    fine.swap();
    let mut anew = fardetail::DetailBaker::new();
    anew.bake_now(&seed, x, y);
    let mut other = 0u32;
    for k in 0..(fardetail::N * fardetail::N) {
        if anew.front.delta[k] != fine.front.delta[k] {
            other += 1;
        }
    }
    println!("fine map of the mountains: whole {} ms; after a move of 740 m in {} calls, the slowest {} ms, {} texels other than when made at once; lifts the ground by up to {} m", fx(whole, 0), calls, fx(worst, 2), other, fx(fine.front.top / GU, 1));
    if other > 0 {
        std::process::exit(1);
    }
    let mut dmax = -1.0e9f64;
    let mut dmin = 1.0e9f64;
    let mut dabs = 0.0f64;
    let mut hmax = -1.0e9f64;
    let mut hmin = 1.0e9f64;
    let mut hsum = 0.0f64;
    let mut habs = 0.0f64;
    let mut hmax_at = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut hmin_at = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut hn = 0u32;
    let mut cmax = [0.0f64; 3];
    let mut csum = [0.0f64; 3];
    let mut csgn = [0.0f64; 3];
    let mut worst_big = 0.0f64;
    let mut worst_info = String::new();
    let mut wet_n = 0;
    let mut cn = 0u32;
    let mut worst_c = (0i32, 0i32);
    for k in 0..(8 * ring) {
        // walk round the square ring
        let s = k % (2 * ring);
        let (dx, dy) = match k / (2 * ring) {
            0 => (-ring + s, -ring),
            1 => (ring, -ring + s),
            2 => (ring - s, ring),
            _ => (-ring, ring - s),
        };
        let cx = ccx + dx;
        let cy = ccy + dy;
        let ctx = Ctx::new(&seed, &mut cache, cx, cy);
        for j in 0..5 {
            for i in 0..5 {
                let px = (cx as f64) * CHUNK_F + 100.0 + (i as f64) * 200.0;
                let py = (cy as f64) * CHUNK_F + 100.0 + (j as f64) * 200.0;
                if ctx.depth(px, py) > -250.0 {
                    continue; // by a lake: the altitude fades towards the water, which the map only guesses
                }
                let hc = ctx.ground(px, py) + ctx.bed(px, py);
                let hf = layer.height_at(px, py);
                let d = hf - hc;
                if d > hmax {
                    hmax = d;
                    hmax_at = (px, py, hc, hf);
                }
                if d < hmin {
                    hmin = d;
                    hmin_at = (px, py, hc, hf);
                }
                let near = d + fine.front.at(px, py);
                dmax = dmax.max(near);
                dmin = dmin.min(near);
                dabs += near.abs();
                hsum += d;
                habs += d.abs();
                hn += 1;
            }
        }
        // colour: the chunk's ground over a spread of points against the map at the chunk centre
        let mut mean = [0.0f64; 3];
        let mut m = 0.0;
        let mut wet = false;
        for j in 0..5 {
            for i in 0..5 {
                let px = (cx as f64) * CHUNK_F + 100.0 + (i as f64) * 200.0;
                let py = (cy as f64) * CHUNK_F + 100.0 + (j as f64) * 200.0;
                let h = ctx.ground(px, py);
                if ctx.depth(px, py) > -250.0 {
                    wet = true;
                }
                let w = worldgen::biome::biome_weights(&seed, px, py);
                let c = chunk::ground_colour(&ctx, &look, &pal, px, py, h, ctx.slope(px, py), w, 0.0);
                mean[0] += c.r as f64;
                mean[1] += c.g as f64;
                mean[2] += c.b as f64;
                m += 1.0;
            }
        }
        if wet {
            wet_n += 1;
            continue;
        }
        let f = layer.color_at(((cx as f64) + 0.5) * CHUNK_F, ((cy as f64) + 0.5) * CHUNK_F);
        let mut big = 0.0f64;
        for c in 0..3 {
            let d = (f[c] - mean[c] / m).abs();
            if d > cmax[c] {
                cmax[c] = d;
            }
            csum[c] += d;
            csgn[c] += f[c] - mean[c] / m;
            if d > big {
                big = d;
            }
        }
        if big > worst_big {
            worst_big = big;
            worst_c = (cx, cy);
            worst_info = format!("far {} {} {} (forest {}), chunks' mean {} {} {}, ground {} units, slope {}", fx(f[0], 0), fx(f[1], 0), fx(f[2], 0), fx(f[3], 0), fx(mean[0] / m, 0), fx(mean[1] / m, 0), fx(mean[2] / m, 0), fx(ctx.ground(((cx as f64) + 0.5) * CHUNK_F, ((cy as f64) + 0.5) * CHUNK_F), 0), fx(ctx.slope(((cx as f64) + 0.5) * CHUNK_F, ((cy as f64) + 0.5) * CHUNK_F), 2));
        }
        cn += 1;
    }
    println!("ring {} (camera chunk {}, {}): height far minus chunk: max {} min {} mean {} units ({} m / {} m / {} m), mean size {} m, {} samples", ring, ccx, ccy, fx(hmax, 1), fx(hmin, 1), fx(hsum / (hn as f64), 1), fx(hmax / GU, 1), fx(hmin / GU, 1), fx(hsum / (hn as f64) / GU, 1), fx(habs / (hn as f64) / GU, 2), hn);
    println!("with the fine map: max {} m min {} m, mean size {} m", fx(dmax / GU, 1), fx(dmin / GU, 1), fx(dabs / (hn as f64) / GU, 2));
    println!("largest excess at ({}, {}): chunk {} far {}; largest deficit at ({}, {}): chunk {} far {}", fx(hmax_at.0, 0), fx(hmax_at.1, 0), fx(hmax_at.2, 1), fx(hmax_at.3, 1), fx(hmin_at.0, 0), fx(hmin_at.1, 0), fx(hmin_at.2, 1), fx(hmin_at.3, 1));
    println!("colour difference (8-bit) over {} chunks ({} by lakes left out): signed mean (far minus chunk) r {} g {} b {}; largest r {} g {} b {}, mean r {} g {} b {}; the worst chunk {}, {}: {}", cn, wet_n, fx(csgn[0] / (cn as f64), 1), fx(csgn[1] / (cn as f64), 1), fx(csgn[2] / (cn as f64), 1), fx(cmax[0], 0), fx(cmax[1], 0), fx(cmax[2], 0), fx(csum[0] / (cn as f64), 1), fx(csum[1] / (cn as f64), 1), fx(csum[2] / (cn as f64), 1), worst_c.0, worst_c.1, worst_info);
}
// ---------------------------------------------------------------- the far lakes

// reliefcheck lakes SEED X Y [HALF_KM]: bakes the far maps centred on game point (X, Y) and compares the water the far pass draws there
// (Layer::ground_at: low below WATER_Y) with the chunks' lakes (the water-field) over every region within HALF_KM (default 6) of the point,
// sampled every 3 m: the overlap (shared area over joint area), and the share of the real water where farforest.rs may put a stand-in tree
// (low not below WATER_Y + 5). Then, for the first 80 lakes, the far surface minus the chunks' (water plane or ground) within 120 m of them.
fn far_lakes(name: &str, x: f64, y: f64, half_km: f64) {
    let seed = seed_of(name, true);
    let pal = Pal::new();
    let mut baker = farmap::FarBaker::new();
    baker.bake_now(&pal, &seed, x, y);
    let layer = &baker.front;
    let half = half_km * 1000.0 * GU;
    let mut shapes = LakeCache::new();
    let mut lakes: Vec<[f64; 2]> = Vec::new();
    let mut real = 0u64;
    let mut drawn = 0u64;
    let mut both = 0u64;
    let mut treed = 0u64;
    let step = 100.0;
    let cells = (REGION / step) as i32;
    let rx0 = ((x - half) / REGION).floor() as i32;
    let rx1 = ((x + half) / REGION).floor() as i32 + 1;
    let ry0 = ((y - half) / REGION).floor() as i32;
    let ry1 = ((y + half) / REGION).floor() as i32 + 1;
    for ry in ry0..ry1 {
        for rx in rx0..rx1 {
            let s = shapes.slot(&seed, rx, ry);
            let has = shapes.s[s].has;
            if has {
                lakes.push([shapes.s[s].lake.x, shapes.s[s].lake.y]);
            }
            // (a lake lies wholly inside its region)
            for j in 0..cells {
                for i in 0..cells {
                    let px = (rx as f64) * REGION + ((i as f64) + 0.5) * step;
                    let py = (ry as f64) * REGION + ((j as f64) + 0.5) * step;
                    let low = match layer.ground_at(px, py) {
                        Some(g) => g.low,
                        None => continue,
                    };
                    let truth = has && depth(&shapes.s[s].field, px, py) > 0.0;
                    let wet = low < chunk::WATER_Y;
                    if truth {
                        real += 1;
                        if low >= chunk::WATER_Y + 5.0 {
                            treed += 1;
                        }
                    }
                    if wet {
                        drawn += 1;
                    }
                    if truth && wet {
                        both += 1;
                    }
                }
            }
        }
    }
    println!(
        "{} lakes within {} km: overlap {} (far water {}% of the real area, {}% of the real water not drawn); a stand-in tree can stand on {}% of the real water",
        lakes.len(),
        fx(half_km, 1),
        fx((both as f64) / ((real + drawn - both) as f64), 3),
        fx(100.0 * (drawn as f64) / (real as f64), 1),
        fx(100.0 * ((real - both) as f64) / (real as f64), 1),
        fx(100.0 * (treed as f64) / (real as f64), 3)
    );
    let mut cache = Cache::new();
    cache.air.on = true;
    // [dry, water]: max, min, sum, count
    let mut st = [[-1.0e9f64, 1.0e9, 0.0, 0.0]; 2];
    for k in 0..lakes.len().min(80) {
        let ccx = (lakes[k][0] / CHUNK_F).floor() as i32;
        let ccy = (lakes[k][1] / CHUNK_F).floor() as i32;
        for cy in (ccy - 4)..(ccy + 5) {
            for cx in (ccx - 4)..(ccx + 5) {
                let ctx = Ctx::new(&seed, &mut cache, cx, cy);
                for j in 0..5 {
                    for i in 0..5 {
                        let px = (cx as f64) * CHUNK_F + 100.0 + (i as f64) * 200.0;
                        let py = (cy as f64) * CHUNK_F + 100.0 + (j as f64) * 200.0;
                        let hc = ctx.ground(px, py) + ctx.bed(px, py);
                        let w = if hc < chunk::WATER_Y { 1 } else { 0 };
                        let d = layer.height_at(px, py) - hc.max(chunk::WATER_Y);
                        st[w][0] = st[w][0].max(d);
                        st[w][1] = st[w][1].min(d);
                        st[w][2] += d;
                        st[w][3] += 1.0;
                    }
                }
            }
        }
    }
    for w in 0..2 {
        println!("far minus chunk within 120 m of {} lakes, {}: max {} m, min {} m, mean {} m, {} samples", lakes.len().min(80), if w == 0 { "land " } else { "water" }, fx(st[w][0] / GU, 1), fx(st[w][1] / GU, 1), fx(st[w][2] / st[w][3] / GU, 2), st[w][3] as u64);
    }
}

// reliefcheck snow SEED: how high the island's mountains stand, and how much of them is over a height
fn snow(name: &str) {
    let mut seed = seed_of(name, true);
    seed.island = worldgen::island::DEFAULT_RADIUS;
    seed.rivers = true;
    let n = 340i32;
    let step = 1000.0;
    let mut over = [0u32; 14];
    let mut all = 0u32;
    let mut white = 0u32;
    let mut tilt = [0u32; 8]; // of the ground above the line, its steepness in steps of 0.15
    let lies = snow_of(&seed);
    let mut peaks: Vec<[f64; 3]> = Vec::new();
    for j in -n..(n + 1) {
        for i in -n..(n + 1) {
            let (x, y) = ((i as f64) * step, (j as f64) * step);
            let m = relief::height(&seed, x, y);
            if m <= 0.0 {
                continue;
            }
            all += 1;
            let h = coarse(&seed, x, y);
            for k in 0..14 {
                if h > 4000.0 + (k as f64) * 1500.0 {
                    over[k] += 1;
                }
            }
            let sl = relief::slope(&seed, x, y);
            if snow_cover(&lies, h, sl, vnoise2(x / 800.0, y / 800.0, 41), 0.5) > 0.5 {
                white += 1;
            }
            if h > lies.line {
                tilt[((sl / 0.15) as usize).min(7)] += 1;
            }
            if h > 8000.0 {
                let mut near = false;
                for p in peaks.iter_mut() {
                    if (p[0] - x).abs().max((p[1] - y).abs()) < 20000.0 {
                        near = true;
                        if h > p[2] {
                            *p = [x, y, h];
                        }
                        break;
                    }
                }
                if !near {
                    peaks.push([x, y, h]);
                }
            }
        }
    }
    peaks.sort_by(|a, b| b[2].partial_cmp(&a[2]).unwrap());
    let mut line = format!("{}: {} km2 of mountain; over", name, fx((all as f64) * 0.0009, 1));
    for k in 0..14 {
        line.push_str(&format!(" {}:{}", 4000 + k * 1500, fx((over[k] as f64) * 0.0009, 2)));
    }
    println!("{}", line);
    println!("  white: {} km2; steepness above the line, by 0.15: {:?}", fx((white as f64) * 0.0009, 2), tilt);
    for p in peaks.iter().take(6) {
        println!("  peak {} m at ({}, {})", fx(p[2] / GU, 0), fx(p[0], 0), fx(p[1], 0));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        println!("usage: reliefcheck map|stats|ceiling SEED [...]");
        std::process::exit(2);
    }
    let name = args[2].clone();
    if args[1] == "map" {
        let out = if args.len() > 3 { args[3].clone() } else { String::from("relief.ppm") };
        let size = if args.len() > 4 { args[4].parse::<i32>().unwrap_or(1000) } else { 1000 };
        let cpp = if args.len() > 5 { args[5].parse::<i32>().unwrap_or(2) } else { 2 };
        let cx = if args.len() > 6 { args[6].parse::<i32>().unwrap_or(0) } else { 0 };
        let cy = if args.len() > 7 { args[7].parse::<i32>().unwrap_or(0) } else { 0 };
        map(&name, &out, size, cpp, cx, cy);
    } else if args[1] == "ray" {
        // reliefcheck ray SEED X Y DX DY [STEPS [STEP]]: the layer's height (m) and the settlement margin along a ray, in game units
        let x0 = args[3].parse::<f64>().unwrap_or(0.0);
        let y0 = args[4].parse::<f64>().unwrap_or(0.0);
        let dx = args[5].parse::<f64>().unwrap_or(1.0);
        let dy = args[6].parse::<f64>().unwrap_or(0.0);
        let steps = if args.len() > 7 { args[7].parse::<i32>().unwrap_or(40) } else { 40 };
        let step = if args.len() > 8 { args[8].parse::<f64>().unwrap_or(5000.0) } else { 5000.0 };
        let l = (dx * dx + dy * dy).sqrt();
        let seed = seed_of(&name, true);
        for k in 0..steps {
            let x = x0 + dx / l * step * (k as f64);
            let y = y0 + dy / l * step * (k as f64);
            let d = relief::shape_at(seed.sh, x, y);
            println!("{} ({}, {}) layer {} m, foot at least {} units away; phi {} rc {} q {} ridges {}", k, fx(x, 0), fx(y, 0), fx(d[0] / GU, 0), fx(worldgen::relief::range_dist_at(seed.sh, x, y), 0), fx(d[1], 0), fx(d[2], 0), fx(d[3], 3), fx(d[4], 3));
        }
    } else if args[1] == "peaks" {
        // reliefcheck peaks SEED CX CY R: the highest points of the layer within R units of (CX, CY), at least 30000 units apart
        let cx = args[3].parse::<f64>().unwrap_or(0.0);
        let cy = args[4].parse::<f64>().unwrap_or(0.0);
        let rr = args[5].parse::<f64>().unwrap_or(300000.0);
        let seed = seed_of(&name, true);
        let mut found: Vec<[f64; 3]> = Vec::new();
        let n = (rr / 3000.0) as i32;
        for j in -n..(n + 1) {
            for i in -n..(n + 1) {
                let x = cx + (i as f64) * 3000.0;
                let y = cy + (j as f64) * 3000.0;
                let h = relief::height(&seed, x, y);
                if h < 12000.0 {
                    continue;
                }
                let mut near = false;
                for k in 0..found.len() {
                    let d = ((found[k][0] - x) * (found[k][0] - x) + (found[k][1] - y) * (found[k][1] - y)).sqrt();
                    if d < 30000.0 {
                        near = true;
                        if h > found[k][2] {
                            found[k] = [x, y, h];
                        }
                        break;
                    }
                }
                if !near {
                    found.push([x, y, h]);
                }
            }
        }
        found.sort_by(|a, b| b[2].partial_cmp(&a[2]).unwrap());
        for k in 0..found.len().min(14) {
            println!("peak {} units ({} m) at ({}, {})", fx(found[k][2], 0), fx(found[k][2] / GU, 0), fx(found[k][0], 0), fx(found[k][1], 0));
        }
    } else if args[1] == "snow" {
        snow(&name);
    } else if args[1] == "spots" {
        let cx = args[3].parse::<f64>().unwrap_or(0.0);
        let cy = args[4].parse::<f64>().unwrap_or(0.0);
        let rr = args[5].parse::<f64>().unwrap_or(600000.0);
        spots(&name, cx, cy, rr);
    } else if args[1] == "far" {
        // reliefcheck far SEED X Y [R [ROWS]] (FANG_ISLAND=1: on the island): the far maps (cost, and the agreement with the chunks along the ring of chunks R from the camera)
        let x = args[3].parse::<f64>().unwrap_or(0.0);
        let y = args[4].parse::<f64>().unwrap_or(0.0);
        let ring = if args.len() > 5 { args[5].parse::<i32>().unwrap_or(48) } else { 48 };
        let rows = if args.len() > 6 { args[6].parse::<usize>().unwrap_or(2) } else { 2 };
        far_check(&name, x, y, ring, rows);
    } else if args[1] == "lakes" {
        let x = args[3].parse::<f64>().unwrap_or(0.0);
        let y = args[4].parse::<f64>().unwrap_or(0.0);
        let half = if args.len() > 5 { args[5].parse::<f64>().unwrap_or(6.0) } else { 6.0 };
        far_lakes(&name, x, y, half);
    } else if args[1] == "bench" {
        bench(&name);
    } else if args[1] == "ground" {
        // reliefcheck ground SEED X Y: the ground of the chunk's own context, with the layer on and off
        let x = args[3].parse::<f64>().unwrap_or(0.0);
        let y = args[4].parse::<f64>().unwrap_or(0.0);
        for pass in 0..2 {
            let seed = seed_of(&name, pass == 1);
            let mut cache = Cache::new();
            let c = Ctx::new(&seed, &mut cache, (x / CHUNK_F).floor() as i32, (y / CHUNK_F).floor() as i32);
            println!("relief {}: ground {} units ({} m), layer {} units", if pass == 1 { "on" } else { "off" }, fx(c.ground(x, y), 0), fx(c.ground(x, y) / GU, 1), fx(relief::height(&seed, x, y), 0));
        }
    } else if args[1] == "settle" {
        let half = if args.len() > 3 { args[3].parse::<f64>().unwrap_or(25.0) } else { 25.0 };
        let cx = if args.len() > 5 { args[4].parse::<f64>().unwrap_or(12.0) } else { 12.0 };
        let cy = if args.len() > 5 { args[5].parse::<f64>().unwrap_or(9.0) } else { 9.0 };
        settle(&name, half, [cx, cy]);
    } else if args[1] == "wet" {
        let half = if args.len() > 3 { args[3].parse::<f64>().unwrap_or(15.0) } else { 15.0 };
        let cx = if args.len() > 5 { args[4].parse::<f64>().unwrap_or(12.0) } else { 12.0 };
        let cy = if args.len() > 5 { args[5].parse::<f64>().unwrap_or(9.0) } else { 9.0 };
        wet(&name, half, [cx, cy]);
    } else if args[1] == "shape" {
        shape(&name);
    } else if args[1] == "layer" {
        layer_stats(&name);
    } else if args[1] == "stats" {
        layer_stats(&name);
        chunk_stats(&name);
    } else if args[1] == "ceiling" {
        ceiling(&name);
    } else {
        println!("usage: reliefcheck map|stats|ceiling SEED [...]");
        std::process::exit(2);
    }
}
