// reliefcheck - looks at the mountain layer (worldgen::relief) without drawing a frame.
//   reliefcheck map SEED OUT.ppm [PIXELS [CHUNKS_PER_PIXEL [CX CY]]]   a top-down height map (grey = height with a hill shade; blue lakes,
//                                                                      red roads, yellow towns, magenta airfields); default 1000 pixels, 2 chunks
//                                                                      a pixel (60 km square) round chunk (0, 0)
//   reliefcheck stats SEED                                            numbers over 2000 x 2000 chunks (the layer, the ground of sampled
//                                                                      chunks, road grades, pad heights) with the layer on and off
//   reliefcheck ceiling SEED                                          how high a mountain could go if it had to stay a gentle slope away from
//                                                                      every lake and road (the reason the layer keeps settlements out)
// Every number is printed as an integer or a fixed-point text built by hand.

use std::time::Instant;

use worldgen::airfield::Airfield;
use worldlib::flight::Flight;
use worldgen::colour::Look;
use worldlib::chunk;
use worldlib::farmap;
use worldlib::gfx::Pal;
use worldgen::hash::Seed;
use worldgen::relief;
use worldgen::roads::{connector, hub, town_at, OMT_F, TOWN_REGION};
use worldgen::terrain::{altitude_raw, spawn_mask, Cache, Ctx};
use worldgen::zones::{lake_for_region, CHUNK_F};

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
    let base = altitude_raw(seed.sh, x, y) * spawn_mask(x, y);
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
            let shade = (-(hx + hy) * 0.0016).max(-40.0).min(40.0);
            let g = (40.0 + 190.0 * (h / 9000.0).min(1.0) + shade).max(0.0).min(255.0) as u8;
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
            let mut best_d = 1.0e9;
            let mut best_a = 0.0;
            for k in 0..24 {
                let a = 6.283185307179586 * (k as f64) / 24.0;
                let mut d = 4000.0;
                while d <= 60000.0 {
                    if relief::height(&seed, x + d * a.cos(), y + d * a.sin()) > 2000.0 {
                        if d < best_d {
                            best_d = d;
                            best_a = a;
                        }
                        break;
                    }
                    d += 2000.0;
                }
            }
            if best_d > 60000.0 {
                continue;
            }
            let mut line = format!("town class {} at ({}, {}): high ground {} units away towards {} deg (0 east, 90 south)", t.class, fx(x, 0), fx(y, 0), fx(best_d, 0), fx(best_a.to_degrees(), 0));
            if t.class >= 1 {
                let af = cache.air.get(&seed, &mut cache.towns, &mut cache.lakes, &t);
                if af.ok {
                    line.push_str(&format!("; airfield at ({}, {}) axis ({}, {}) alt {}, standing view yaw {} rad, looking at {} deg heading", fx(af.cx, 0), fx(af.cy, 0), fx(af.dx, 2), fx(af.dy, 2), fx(af.alt, 0), fx(Flight::arrival_at(&af).2 as f64, 3), fx(-(Flight::arrival_at(&af).2 as f64).to_degrees(), 0)));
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
    let spots: [[i32; 2]; 2] = [[492, -138], [-20, 40]];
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
    let seed = seed_of(name, true);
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
    }
    let ccx = (x / CHUNK_F).floor() as i32;
    let ccy = (y / CHUNK_F).floor() as i32;
    let look = Look::new();
    let mut cache = Cache::new();
    cache.air.on = true;
    let layer = &baker.front;
    let mut hmax = -1.0e9f64;
    let mut hmin = 1.0e9f64;
    let mut hsum = 0.0f64;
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
                hsum += d;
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
                let c = chunk::ground_colour(&ctx, &look, &pal, px, py, h, ctx.slope(px, py), w);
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
    println!("ring {} (camera chunk {}, {}): height far minus chunk: max {} min {} mean {} units ({} m / {} m / {} m), {} samples", ring, ccx, ccy, fx(hmax, 1), fx(hmin, 1), fx(hsum / (hn as f64), 1), fx(hmax / GU, 1), fx(hmin / GU, 1), fx(hsum / (hn as f64) / GU, 1), hn);
    println!("largest excess at ({}, {}): chunk {} far {}; largest deficit at ({}, {}): chunk {} far {}", fx(hmax_at.0, 0), fx(hmax_at.1, 0), fx(hmax_at.2, 1), fx(hmax_at.3, 1), fx(hmin_at.0, 0), fx(hmin_at.1, 0), fx(hmin_at.2, 1), fx(hmin_at.3, 1));
    println!("colour difference (8-bit) over {} chunks ({} by lakes left out): signed mean (far minus chunk) r {} g {} b {}; largest r {} g {} b {}, mean r {} g {} b {}; the worst chunk {}, {}: {}", cn, wet_n, fx(csgn[0] / (cn as f64), 1), fx(csgn[1] / (cn as f64), 1), fx(csgn[2] / (cn as f64), 1), fx(cmax[0], 0), fx(cmax[1], 0), fx(cmax[2], 0), fx(csum[0] / (cn as f64), 1), fx(csum[1] / (cn as f64), 1), fx(csum[2] / (cn as f64), 1), worst_c.0, worst_c.1, worst_info);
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
            println!("{} ({}, {}) layer {} m, foot at least {} units away", k, fx(x, 0), fx(y, 0), fx(relief::height(&seed, x, y) / GU, 0), fx(worldgen::relief::range_dist_at(seed.sh, x, y), 0));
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
                if h < 4200.0 {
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
    } else if args[1] == "spots" {
        let cx = args[3].parse::<f64>().unwrap_or(0.0);
        let cy = args[4].parse::<f64>().unwrap_or(0.0);
        let rr = args[5].parse::<f64>().unwrap_or(600000.0);
        spots(&name, cx, cy, rr);
    } else if args[1] == "far" {
        // reliefcheck far SEED X Y [R [ROWS]]: the far maps (cost, and the agreement with the chunks along the ring of chunks R from the camera)
        let x = args[3].parse::<f64>().unwrap_or(0.0);
        let y = args[4].parse::<f64>().unwrap_or(0.0);
        let ring = if args.len() > 5 { args[5].parse::<i32>().unwrap_or(48) } else { 48 };
        let rows = if args.len() > 6 { args[6].parse::<usize>().unwrap_or(2) } else { 2 };
        far_check(&name, x, y, ring, rows);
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
