// roadcheck: the roads of the island, drawn and measured.
//
//   roadcheck now SEED out.png                 the roads as the lattice makes them: how many networks, what they reach, a map
//   roadcheck plan SEED out.png                the island's own network (worldgen::isleroads), measured and drawn
//   roadcheck spots SEED                       places on it worth a picture (tools/shot.sh)

use worldgen::hash::Seed;
use worldgen::island::{coast_dist, islet, main_dist, DEFAULT_RADIUS, ISLETS, ISLET_AIR};
use worldgen::isleroads::{towns_of, IsleRoads};
use worldgen::organic_streets::{COUNTRY, HIGHWAY, RURAL};
use worldgen::outposts;
use worldgen::relief;
use worldgen::roads::{build_town, connector, hub, iabs, town_at, OMT_F, TOWN_REGION, VILLAGE};
use worldgen::terrain::Cache;
use worldgen::zones::REGION;

const N: i32 = 1100; // the lattice cells of the map, each way
const SEEDS: [&str; 6] = ["dead-signal", "ashfall", "mirelands", "hollow-creek", "northwind", "salt-and-iron"];

struct Picture {
    w: usize,
    h: usize,
    px: Vec<u8>,
    x0: f64,
    y0: f64,
    scale: f64,
}

impl Picture {
    fn put(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return;
        }
        let k = (y as usize * self.w + x as usize) * 3;
        self.px[k] = c[0];
        self.px[k + 1] = c[1];
        self.px[k + 2] = c[2];
    }

    fn sx(&self, x: f64) -> f64 {
        (x - self.x0) / self.scale
    }
    fn sy(&self, y: f64) -> f64 {
        (y - self.y0) / self.scale
    }

    fn disc(&mut self, x: f64, y: f64, r: f64, c: [u8; 3]) {
        let cx = self.sx(x);
        let cy = self.sy(y);
        let pr = r / self.scale;
        let n = pr.ceil() as i64 + 1;
        for j in -n..(n + 1) {
            for i in -n..(n + 1) {
                let px = (cx + i as f64).floor();
                let py = (cy + j as f64).floor();
                let dx = px + 0.5 - cx;
                let dy = py + 0.5 - cy;
                if dx * dx + dy * dy <= pr * pr {
                    self.put(px as i64, py as i64, c);
                }
            }
        }
    }

    // A line `width` world units wide, at least `least` pixels.
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, width: f64, least: f64, c: [u8; 3]) {
        let r = if width / 2.0 > least / 2.0 * self.scale { width / 2.0 } else { least / 2.0 * self.scale };
        let dx = x2 - x1;
        let dy = y2 - y1;
        let n = ((dx * dx + dy * dy).sqrt() / (self.scale * 0.5)).ceil() as i64 + 1;
        for k in 0..(n + 1) {
            let t = (k as f64) / (n as f64);
            self.disc(x1 + dx * t, y1 + dy * t, r, c);
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for i in 0..data.len() {
        c ^= data[i] as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    c ^ 0xffff_ffff
}

fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let from = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let c = crc32(&out[from..]);
    out.extend_from_slice(&c.to_be_bytes());
}

// A PNG with stored (uncompressed) deflate blocks.
fn png(pic: &Picture) -> Vec<u8> {
    let mut raw: Vec<u8> = Vec::new();
    for y in 0..pic.h {
        raw.push(0);
        raw.extend_from_slice(&pic.px[y * pic.w * 3..(y + 1) * pic.w * 3]);
    }
    let mut z: Vec<u8> = vec![0x78, 0x01];
    let mut at = 0;
    while at < raw.len() {
        let n = if raw.len() - at > 65535 { 65535 } else { raw.len() - at };
        z.push(if at + n == raw.len() { 1 } else { 0 });
        z.extend_from_slice(&(n as u16).to_le_bytes());
        z.extend_from_slice(&(!(n as u16)).to_le_bytes());
        z.extend_from_slice(&raw[at..at + n]);
        at += n;
    }
    let mut a = 1u32;
    let mut bb = 0u32;
    for i in 0..raw.len() {
        a = (a + raw[i] as u32) % 65521;
        bb = (bb + a) % 65521;
    }
    z.extend_from_slice(&(bb * 65536 + a).to_be_bytes());
    let mut head: Vec<u8> = Vec::new();
    head.extend_from_slice(&(pic.w as u32).to_be_bytes());
    head.extend_from_slice(&(pic.h as u32).to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out: Vec<u8> = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

const KINDS: [(u8, &str); 7] = [(outposts::NUCLEAR, "nuclear"), (outposts::LAB, "lab"), (outposts::PRISON, "prison"), (outposts::BASE, "base"), (outposts::WATCH, "lookout"), (outposts::WATER, "water tower"), (outposts::MEMORIAL, "memorial")];

fn world(name: &str, laid: bool) -> (Seed, Cache) {
    let mut s = Seed::new(name);
    s.relief = true;
    s.civic = true;
    s.island = DEFAULT_RADIUS;
    s.rivers = std::env::var("FANG_RIVERS").map(|v| v != "0").unwrap_or(true);
    s.roads = laid;
    s.grown = laid;
    let mut c = Cache::new();
    c.air.on = true;
    c.towns.organic = laid;
    c.ready_isle(&s);
    (s, c)
}

// The land in shades, with its lakes and rivers.
fn land(seed: &Seed, cache: &Cache, half: f64, size: usize) -> Picture {
    let mut pic = Picture { w: size, h: size, px: vec![0u8; size * size * 3], x0: -half, y0: -half, scale: 2.0 * half / (size as f64) };
    for j in 0..size {
        for i in 0..size {
            let x = pic.x0 + (i as f64 + 0.5) * pic.scale;
            let y = pic.y0 + (j as f64 + 0.5) * pic.scale;
            let c = if coast_dist(seed, x, y) <= 0.0 {
                [66, 104, 140]
            } else {
                let m = relief::height(seed, x, y);
                let k = (m / 3000.0).min(1.0);
                [(122.0 + 60.0 * k) as u8, (146.0 + 10.0 * k) as u8, (96.0 + 60.0 * k) as u8]
            };
            pic.put(i as i64, j as i64, c);
        }
    }
    if let Some(net) = cache.network(seed) {
        for k in 0..net.pools.len() {
            let p = &net.pools[k];
            for b in 0..p.h {
                for a in 0..p.w {
                    if p.wet[(b * p.w + a) as usize] != 0 {
                        pic.disc(((p.i0 + a) as f64) * 100.0, ((p.j0 + b) as f64) * 100.0, 60.0, [66, 104, 140]);
                    }
                }
            }
        }
        for k in 0..net.segs.len() {
            let s = &net.segs[k];
            pic.line(s.a[0], s.a[1], s.b[0], s.b[1], s.ha + s.hb, 1.0, [66, 104, 140]);
        }
    }
    pic
}

struct Marks {
    towns: Vec<(f64, f64, i32)>,
    air: Vec<worldgen::airfield::Airfield>,
    sites: Vec<outposts::Site>,
}

fn marks(seed: &Seed, cache: &mut Cache) -> Marks {
    let mut m = Marks { towns: Vec::new(), air: Vec::new(), sites: Vec::new() };
    let t = ((seed.island as f64) / ((TOWN_REGION as f64) * OMT_F)).ceil() as i32 + 1;
    for ty in -t..t + 1 {
        for tx in -t..t + 1 {
            let town = town_at(seed, tx, ty);
            if !town.ok {
                continue;
            }
            m.towns.push(((town.cx as f64) * OMT_F, (town.cy as f64) * OMT_F, town.class));
            if town.class >= VILLAGE {
                let af = cache.air.get(seed, &mut cache.towns, &mut cache.lakes, &town);
                if af.ok {
                    m.air.push(af);
                }
            }
        }
    }
    let q = ((seed.island as f64) / REGION).ceil() as i32 + 1;
    for ty in -q..q {
        for tx in -q..q {
            if let Some(s) = outposts::site(seed, cache, tx, ty) {
                m.sites.push(s);
            }
        }
    }
    m
}

fn draw_marks(pic: &mut Picture, m: &Marks) {
    for a in m.air.iter() {
        let p = a.threshold_a();
        let q = a.threshold_b();
        pic.line(p.0, p.1, q.0, q.1, 1330.0, 4.0, [40, 40, 44]);
    }
    for s in m.sites.iter() {
        let c = match s.kind {
            outposts::NUCLEAR => [230, 60, 200],
            outposts::MEMORIAL => [255, 230, 60],
            outposts::WATCH | outposts::WATER => [90, 60, 40],
            _ => [210, 50, 40],
        };
        pic.disc(s.x, s.y, if s.kind == outposts::WATCH || s.kind == outposts::WATER { 1100.0 } else { 2200.0 }, c);
    }
}

fn median(v: &mut Vec<f64>) -> f64 {
    if v.len() == 0 {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

const M: f64 = 0.03; // metres in a unit

// Today's lattice: the grid towns' streets and the connectors, as cells.
fn now(name: &str, out: &str) {
    let (seed, mut cache) = world(name, false);
    let mut cell = vec![0u8; (N * N) as usize];
    let at = |x: i32, y: i32| ((y + N / 2) * N + x + N / 2) as usize;
    let t = ((seed.island as f64) / ((TOWN_REGION as f64) * OMT_F)).ceil() as i32 + 1;
    let mut dropped = 0;
    let mut kept = 0;
    for ty in -t..t + 1 {
        for tx in -t..t + 1 {
            let town = town_at(&seed, tx, ty);
            if town.ok {
                let g = build_town(&seed, &town);
                for y in town.cy - 24..town.cy + 25 {
                    for x in town.cx - 24..town.cx + 25 {
                        if g.has(x, y) {
                            cell[at(x, y)] = 1;
                        }
                    }
                }
            }
            let a = hub(&seed, tx, ty);
            for way in 0..2 {
                let b = if way == 0 { hub(&seed, tx + 1, ty) } else { hub(&seed, tx, ty + 1) };
                if worldgen::roads::connector_raw(&seed, a.0, a.1, b.0, b.1, way == 0).n == 0 {
                    continue;
                }
                let r = connector(&seed, a.0, a.1, b.0, b.1, way == 0);
                if r.n == 0 {
                    dropped += 1;
                    continue;
                }
                kept += 1;
                for q in 0..r.n {
                    let e = r.r[q];
                    let n = iabs(e[2] - e[0]).max(iabs(e[3] - e[1])).max(1);
                    for k in 0..n + 1 {
                        let x = e[0] + (e[2] - e[0]) / n * k;
                        let y = e[1] + (e[3] - e[1]) / n * k;
                        if cell[at(x, y)] == 0 {
                            cell[at(x, y)] = 2;
                        }
                    }
                }
            }
        }
    }
    // the separate networks
    let mut net = vec![0usize; cell.len()];
    let mut sizes: Vec<usize> = vec![0];
    for s in 0..cell.len() {
        if cell[s] == 0 || net[s] != 0 {
            continue;
        }
        let id = sizes.len();
        sizes.push(0);
        let mut todo = vec![s];
        net[s] = id;
        while let Some(k) = todo.pop() {
            sizes[id] += 1;
            for d in [1usize, N as usize] {
                for k2 in [k + d, k - d] {
                    if cell[k2] != 0 && net[k2] == 0 {
                        net[k2] = id;
                        todo.push(k2);
                    }
                }
            }
        }
    }
    let m = marks(&seed, &mut cache);
    let mut towns_in = vec![0usize; sizes.len()];
    for w in m.towns.iter() {
        towns_in[net[at((w.0 / OMT_F).round() as i32, (w.1 / OMT_F).round() as i32)]] += 1;
    }
    let mut ends = 0;
    for k in 0..cell.len() {
        if cell[k] == 2 && [k + 1, k - 1, k + N as usize, k - N as usize].iter().filter(|q| cell[**q] != 0).count() == 1 {
            ends += 1;
        }
    }
    let nearest = |x: f64, y: f64| -> f64 {
        let mut best = 1.0e12f64;
        for j in -40i32..41 {
            for i in -40i32..41 {
                let cx = (x / OMT_F).round() as i32 + i;
                let cy = (y / OMT_F).round() as i32 + j;
                if cx.abs() < N / 2 && cy.abs() < N / 2 && cell[at(cx, cy)] != 0 {
                    let (dx, dy) = ((cx as f64) * OMT_F - x, (cy as f64) * OMT_F - y);
                    best = best.min((dx * dx + dy * dy).sqrt());
                }
            }
        }
        best
    };
    let mut order: Vec<usize> = (1..sizes.len()).collect();
    order.sort_by(|a, b| sizes[*b].cmp(&sizes[*a]));
    println!("{}: {} separate networks for {} towns; the largest has {} towns; {} country roads end in nothing; {} connectors, {} dropped", name, order.len(), m.towns.len(), towns_in[order[0]], ends, kept, dropped);
    let with_track = m.air.iter().filter(|a| a.has_track[0]).count();
    println!("  {} airfields for {} towns, {} with a track", m.air.len(), m.towns.len(), with_track);
    for (kind, label) in KINDS {
        let mut d: Vec<f64> = m.sites.iter().filter(|s| s.kind == kind).map(|s| (nearest(s.x, s.y) - s.half).max(0.0) * M).collect();
        let n = d.len();
        println!("  {} {}: {:.0} m from a road in the median", n, label, median(&mut d));
    }
    let half = (seed.island as f64) * 1.02;
    let mut pic = land(&seed, &cache, half, 1400);
    let tint = [[250, 245, 225], [240, 170, 60], [230, 90, 70], [150, 90, 210], [70, 200, 200], [240, 130, 190], [130, 220, 90]];
    let mut rank = vec![0usize; sizes.len()];
    for i in 0..order.len() {
        rank[order[i]] = i;
    }
    for y in -N / 2 + 1..N / 2 - 1 {
        for x in -N / 2 + 1..N / 2 - 1 {
            let k = at(x, y);
            if cell[k] == 0 {
                continue;
            }
            let c = tint[rank[net[k]] % tint.len()];
            for (dx, dy) in [(1, 0), (0, 1)] {
                if cell[at(x + dx, y + dy)] != 0 {
                    pic.line((x as f64) * OMT_F, (y as f64) * OMT_F, ((x + dx) as f64) * OMT_F, ((y + dy) as f64) * OMT_F, 260.0, 2.0, c);
                }
            }
        }
    }
    draw_marks(&mut pic, &m);
    std::fs::write(out, png(&pic)).unwrap();
}

fn cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let s = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    s(a, b, c) * s(a, b, d) < 0.0 && s(c, d, a) * s(c, d, b) < 0.0
}

// The piece of land a place is on, of those that have roads: 0 the main island, more a small one with villages.
fn isle_of(seed: &Seed, x: f64, y: f64) -> Option<usize> {
    if main_dist(seed.sh, seed.island, x, y) > 0.0 {
        return Some(0);
    }
    for i in 0..ISLETS {
        let e = islet(seed.sh, seed.island, i);
        if e.kind == ISLET_AIR && (e.x - x) * (e.x - x) + (e.y - y) * (e.y - y) < e.r * e.r {
            return Some(i + 1);
        }
    }
    None
}

// How many of those there are with a town on them: each has one network.
fn isles(seed: &Seed, towns: &Vec<worldgen::roads::Town>) -> usize {
    let mut on: Vec<usize> = towns.iter().filter_map(|w| isle_of(seed, (w.cx as f64) * OMT_F, (w.cy as f64) * OMT_F)).collect();
    on.sort();
    on.dedup();
    on.len()
}

// Read off the drawn roads alone: how many separate networks the towns are in, how many gates of airfields and sites no road
// comes to, how many corners (over 40 degrees) a road makes where it goes on as another, and how many turns (over 60) at a junction of three.
fn joined(seed: &Seed, net: &IsleRoads, towns: &Vec<worldgen::roads::Town>) -> (usize, usize, usize, usize) {
    let key = |p: [f64; 2]| ((p[0] * 8.0).round() as i64, (p[1] * 8.0).round() as i64);
    let mut id: std::collections::HashMap<(i64, i64), usize> = std::collections::HashMap::new();
    let mut set: Vec<usize> = Vec::new();
    fn root(set: &mut Vec<usize>, mut i: usize) -> usize {
        while set[i] != i {
            set[i] = set[set[i]];
            i = set[i];
        }
        i
    }
    let mut node = |set: &mut Vec<usize>, p: [f64; 2]| -> usize {
        let n = set.len();
        let k = *id.entry(key(p)).or_insert(n);
        if k == n {
            set.push(n);
        }
        k
    };
    let mut arms: std::collections::BTreeMap<usize, Vec<([f64; 2], [f64; 2], u8)>> = std::collections::BTreeMap::new();
    for r in net.roads.iter() {
        let n = r.pts.len();
        let (a, b) = (node(&mut set, r.pts[0]), node(&mut set, r.pts[n - 1]));
        arms.entry(a).or_default().push((r.pts[0], r.pts[1], worldgen::isleroads::surface(r.cls)));
        arms.entry(b).or_default().push((r.pts[n - 1], r.pts[n - 2], worldgen::isleroads::surface(r.cls)));
        let (a, b) = (root(&mut set, a), root(&mut set, b));
        set[a] = b;
    }
    let mut roots: Vec<usize> = Vec::new();
    let mut alone = 0;
    for w in towns.iter() {
        if isle_of(seed, (w.cx as f64) * OMT_F, (w.cy as f64) * OMT_F).is_none() {
            continue;
        }
        let gates: Vec<usize> = net.entries.iter().filter(|e| e.tx == w.tx && e.ty == w.ty).map(|e| node(&mut set, [e.x, e.y])).collect();
        for g in 1..gates.len() {
            let (a, b) = (root(&mut set, gates[0]), root(&mut set, gates[g])); // (its streets join its gates)
            set[a] = b;
        }
        match gates.first() {
            Some(g) => roots.push(*g),
            None => alone += 1,
        }
    }
    let mut seen: Vec<usize> = roots.iter().map(|g| root(&mut set, *g)).collect();
    seen.sort();
    seen.dedup();
    let mut unmet = 0;
    let mut goals: Vec<worldgen::isleroads::Goal> = Vec::new();
    for f in net.fields.iter().filter(|f| f.ok && isle_of(seed, f.cx, f.cy).is_some()) {
        goals.push(worldgen::isleroads::field_goal(f));
    }
    for (_, _, s) in net.sites.iter() {
        if isle_of(seed, s.x, s.y).is_some() && s.kind != outposts::WATCH {
            goals.push(net.places.gate_of(s));
        }
    }
    goals.extend(net.places.goals());
    for g in goals.iter() {
        let end = [g.x - g.dx * g.inn, g.y - g.dy * g.inn];
        if !net.roads.iter().any(|r| (r.pts[0][0] - end[0]).abs() + (r.pts[0][1] - end[1]).abs() < 2.0) {
            unmet += 1;
            println!("  no road to the gate at {:.0} {:.0}", g.x, g.y);
        }
    }
    let mut corners = 0;
    let mut turns = 0;
    for (_, a) in arms.iter() {
        let top = a.iter().map(|w| w.2).min().unwrap();
        let great: Vec<_> = a.iter().filter(|w| w.2 == top).collect();
        if great.len() < 2 {
            continue;
        }
        let mut turn = 180.0f64;
        for i in 0..great.len() {
            for j in 0..i {
                let (p, q) = (great[i], great[j]);
                let (u, v) = ([p.1[0] - p.0[0], p.1[1] - p.0[1]], [q.1[0] - q.0[0], q.1[1] - q.0[1]]);
                let c = (u[0] * v[0] + u[1] * v[1]) / ((u[0] * u[0] + u[1] * u[1]) * (v[0] * v[0] + v[1] * v[1])).sqrt();
                turn = turn.min(180.0 - c.max(-1.0).min(1.0).acos() * 57.29578);
            }
        }
        if a.len() > 2 {
            if turn > 60.0 {
                turns += 1; // it bends off where another road comes in
            }
        } else if turn > 40.0 {
            corners += 1;
            if corners <= 8 {
                println!("  a corner of {:.0} degrees at {:.0} {:.0}, surface {}", turn, great[0].0[0], great[0].0[1], top);
            }
        }
    }
    (seen.len() + alone, unmet, corners, turns)
}

// How many houses a town of each class has, on the lattice and grown (the second is what an island with its own roads has).
fn houses(name: &str) {
    let (seed, mut cache) = world(name, true);
    let mut old = seed;
    old.roads = false;
    old.grown = false;
    let mut sum = [[0usize; 4]; 4]; // class: towns, houses on the lattice, grown, their public buildings
    let mut all = 0;
    let (mut took, mut longest) = (0.0f64, 0.0f64);
    for t in towns_of(&seed) {
        if main_dist(seed.sh, seed.island, (t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F) <= 0.0 {
            continue;
        }
        let c = (t.class as usize).min(3);
        sum[c][0] += 1;
        let reach = t.size + 3;
        let mut plain = worldgen::roads::TownCache::new();
        for y in t.cy - reach..t.cy + reach + 1 {
            for x in t.cx - reach..t.cx + reach + 1 {
                let lat = worldgen::roads::lattice_of(&old, &mut plain, false, x - 7, y - 7);
                let l = worldgen::roads::lot_at(&old, &lat, x, y);
                if l.ok && l.town {
                    sum[c][1] += 1;
                }
            }
        }
        let from = std::time::Instant::now();
        let i = cache.org.slot(&seed, &mut cache.lakes, &t);
        took += from.elapsed().as_secs_f64();
        longest = longest.max(from.elapsed().as_secs_f64());
        let plan = &cache.org.slots[i];
        sum[c][2] += plan.lots.iter().filter(|l| l.civic == 0).count();
        sum[c][3] += plan.lots.iter().filter(|l| l.civic != 0).count();
        all += plan.lots.len();
    }
    println!("{}: {} lots in grown towns; plans made in {:.0} ms, the longest {:.1}", name, all, took * 1000.0, longest * 1000.0);
    for c in 0..4 {
        if sum[c][0] > 0 {
            let n = sum[c][0] as f64;
            println!("  class {}: {} towns; houses a town: lattice {:.1}, grown {:.1}, public buildings {:.1}", c, sum[c][0], sum[c][1] as f64 / n, sum[c][2] as f64 / n, sum[c][3] as f64 / n);
        }
    }
}

// Whether the network passes.
fn plan(name: &str, out: &str) -> bool {
    let (seed, mut cache) = world(name, true);
    let m = marks(&seed, &mut cache);
    let all = cache.isle.as_ref().unwrap().fields.iter().filter(|f| f.ok).count();
    let towns = towns_of(&seed);
    let from = std::time::Instant::now();
    let net = IsleRoads::lay(&seed, cache.isle.as_ref().unwrap());
    let took = from.elapsed().as_secs_f64();
    let mut km = [0.0f64; 4];
    let mut steep: Vec<f64> = Vec::new();
    let mut lean: Vec<f64> = Vec::new();
    let mut bent = 0;
    let mut wet = 0;
    let mut on_foot = 0;
    let rivers = cache.isle.as_ref().unwrap();
    let mut all_segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for r in net.roads.iter() {
        let c = if r.cls == HIGHWAY { 0 } else if r.cls == COUNTRY { 1 } else if r.cls == RURAL { 2 } else { 3 };
        for i in 1..r.pts.len() {
            let (a, b) = (r.pts[i - 1], r.pts[i]);
            let l = ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
            km[c] += l * M / 1000.0;
            let up = (worldgen::basins::land(&seed, b[0], b[1]) - worldgen::basins::land(&seed, a[0], a[1])).abs() / l.max(1.0);
            steep.push(up);
            // how much it leans to a side, from edge to edge
            let w = worldgen::organic::half_of(worldgen::isleroads::surface(r.cls));
            let (nx, ny) = (-(b[1] - a[1]) / l.max(1.0) * w, (b[0] - a[0]) / l.max(1.0) * w);
            let (mx, my) = ((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
            lean.push((worldgen::basins::land(&seed, mx + nx, my + ny) - worldgen::basins::land(&seed, mx - nx, my - ny)).abs() / (2.0 * w));
            if i + 1 < r.pts.len() {
                let d = r.pts[i + 1];
                let k = ((b[0] - a[0]) * (d[0] - b[0]) + (b[1] - a[1]) * (d[1] - b[1])) / (l * ((d[0] - b[0]) * (d[0] - b[0]) + (d[1] - b[1]) * (d[1] - b[1])).sqrt()).max(1.0);
                if k < if r.cls == worldgen::organic_streets::DIRT { 0.5 } else { 0.8 } {
                    bent += 1;
                    if bent <= 8 {
                        println!("  a sharp bend, {:.0} degrees at {:.0} {:.0}, point {} of {}, class {}", k.acos() * 57.29578, b[0], b[1], i, r.pts.len(), r.cls);
                    }
                }
            }
            let (x, y) = ((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
            if rivers.lake_at(x, y) != 0xffff_ffff {
                wet += 1;
            }
            for f in m.air.iter() {
                if f.footprint_distance(x, y) < 200.0 {
                    on_foot += 1;
                }
            }
            for f in m.sites.iter() {
                if (f.x - x).abs().max((f.y - y).abs()) < f.half - 1.0 {
                    on_foot += 1;
                }
            }
            all_segs.push((a, b));
        }
    }
    for c in net.cut_off.iter() {
        println!("  cut off: {:.0} {:.0}", c[0], c[1]);
        let r = worldgen::roads::organic_radius(&towns.iter().find(|w| (w.cx as f64) * OMT_F == c[0] && (w.cy as f64) * OMT_F == c[1]).unwrap()) + 420.0;
        for i in 0..24 {
            let (x, y) = (c[0] + r * ((i as f64) * 0.2618).cos(), c[1] + r * ((i as f64) * 0.2618).sin());
            print!(" {:.0}/{}", main_dist(seed.sh, seed.island, x, y), rivers.lake_at(x, y) as i32);
        }
        println!();
    }
    let mut crossings = 0;
    for i in 0..all_segs.len() {
        for j in 0..i {
            let (a, b) = all_segs[i];
            let (c, d) = all_segs[j];
            if (a[0] - c[0]).abs() < 900.0 && (a[1] - c[1]).abs() < 900.0 && cross(a, b, c, d) {
                crossings += 1;
                println!("  two roads cross at {:.0} {:.0}: {:.0} {:.0} to {:.0} {:.0}, {:.0} {:.0} to {:.0} {:.0}", a[0], a[1], a[0], a[1], b[0], b[1], c[0], c[1], d[0], d[1]);
            }
        }
    }
    let mut bridges = 0;
    for s in rivers.segs.iter() {
        for (a, b) in all_segs.iter() {
            if (a[0] - s.a[0]).abs() < 900.0 && (a[1] - s.a[1]).abs() < 900.0 && cross(*a, *b, s.a, s.b) {
                bridges += 1;
            }
        }
    }
    // the towns' plans: does a street begin at every end of a road, and how do the lots lie?
    let mut loose = 0;
    let mut in_water = 0;
    for w in towns.iter() {
        let i = cache.org.slot(&seed, &mut cache.lakes, w);
        let plan = &cache.org.slots[i];
        for e in net.entries.iter().filter(|e| e.tx == w.tx && e.ty == w.ty) {
            if !plan.pieces.iter().any(|p| (p.x1 - e.x).abs() + (p.y1 - e.y).abs() < 1.0 || (p.x2 - e.x).abs() + (p.y2 - e.y).abs() < 1.0) {
                loose += 1;
                println!("  no street at {:.0} {:.0} (town {} {}, class {}, {} streets, {} gates, way in {:.2} {:.2})", e.x, e.y, w.tx, w.ty, w.class, plan.pieces.len(), net.entries.iter().filter(|q| q.tx == w.tx && q.ty == w.ty).count(), e.dx, e.dy);
                for q in net.entries.iter().filter(|q| q.tx == w.tx && q.ty == w.ty) {
                    println!("    gate {:.0} {:.0} class {}: angle to it {:.0}", q.x, q.y, q.cls, (q.dx * e.dx + q.dy * e.dy).min(1.0).acos() * 57.3);
                }
            }
        }
        for l in plan.lots.iter() {
            if rivers.lake_at(l.px, l.py) != 0xffff_ffff || rivers.edge(l.px, l.py) < 300.0 {
                in_water += 1;
            }
        }
    }
    println!("{}: {} pieces, {} joints, {} houses along the roads; {} road ends with no street, {} town houses in or at water", name, net.pieces.len(), net.nodes.len(), net.lots.len(), loose, in_water);
    let mainland = towns.iter().filter(|w| main_dist(seed.sh, seed.island, (w.cx as f64) * OMT_F, (w.cy as f64) * OMT_F) > 0.0).count();
    println!("{}: {} towns on the main island, {} cut off, {} roads only to join; {} gates; {:.2} s", name, mainland, net.cut_off.len(), net.joined, net.entries.len(), took);
    println!("  km: highway {:.0}, country {:.0}, gravel {:.0}, dirt {:.0}; {} bridges; {} of {} airfields", km[0], km[1], km[2], km[3], bridges, m.air.len(), all);
    let n = steep.len();
    let over = steep.iter().filter(|s| **s > 0.12).count();
    println!("  slope: median {:.3}; {} of {} pieces over 12 %; {} sharp bends, {} crossings with no junction, {} pieces in a lake, {} on an airfield or site", median(&mut steep), over, n, bent, crossings, wet, on_foot);
    if let Ok(v) = std::env::var("ROADS_AT") {
        let q: Vec<f64> = v.split(',').map(|n| n.parse().unwrap()).collect();
        for r in net.roads.iter() {
            if r.pts.iter().any(|p| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) < 1500.0) {
                let near: Vec<String> = r.pts.iter().filter(|p| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) < 1500.0).map(|p| format!("{:.0},{:.0}", p[0], p[1])).collect();
                println!("  road class {} ends {} {}: {}", r.cls, r.a as i32, r.b as i32, near.join(" "));
            }
        }
    }
    println!("  lean to a side: median {:.3}; {} of {} pieces over 10 %, {} over 18 %", median(&mut lean), lean.iter().filter(|s| **s > 0.10).count(), n, lean.iter().filter(|s| **s > 0.18).count());
    let (parts, unmet, corners, turns) = joined(&seed, &net, &towns);
    println!("  read off the drawn roads: {} network(s) on {} island(s) with towns, {} gates with no road, {} corners, {} turns at junctions", parts, isles(&seed, &towns), unmet, corners, turns);
    // (an island's few airfields are to be flown from: no hill in the climb-out)
    let rise = net.fields.iter().filter(|f| f.ok).map(|f| f.rise(&seed)).fold(-1.0e9, f64::max);
    println!("  the ground stays {:.0} under every airfield's climb-out", -rise);
    // the places there is one of (places.rs)
    let p = &net.places;
    let there = p.tower.is_some() && p.park.is_some() && p.quays.len() == 4;
    println!("  places: {} tower, {} park, {} of 4 quays; {:.0} m from landing to landing", p.tower.iter().count(), p.park.iter().count(), p.quays.len(), p.crossing * M);
    // (`on_foot`: the last pieces go in at the gate, and up to the memorial's plaza)
    let good = there && parts == isles(&seed, &towns) && unmet == 0 && corners <= CORNERS && net.cut_off.len() == 0 && crossings == 0 && wet == 0 && loose == 0 && in_water == 0 && bent <= BENT && on_foot <= 2 * m.air.len() + 2 && rise <= 0.0;
    println!("{} {}", if good { "PASS" } else { "FAIL" }, name);
    let half = (seed.island as f64) * 1.02;
    let mut pic = land(&seed, &cache, half, 1400);
    draw_marks(&mut pic, &m);
    for w in towns.iter() {
        let r = worldgen::roads::organic_radius(w);
        pic.disc((w.cx as f64) * OMT_F, (w.cy as f64) * OMT_F, r, [150, 140, 128]);
    }
    for l in net.lots.iter() {
        pic.disc(l.px, l.py, 300.0, [200, 60, 50]);
    }
    let dirt_first = |c: i32| if c == HIGHWAY { 3 } else if c == COUNTRY { 2 } else if c == RURAL { 1 } else { 0 };
    for pass in 0..4 {
        for r in net.roads.iter() {
            if dirt_first(r.cls) != pass {
                continue;
            }
            let (c, w) = [([120, 82, 44], 1.6), ([222, 196, 140], 2.0), ([250, 245, 225], 2.6), ([245, 170, 60], 3.6)][pass];
            for i in 1..r.pts.len() {
                pic.line(r.pts[i - 1][0], r.pts[i - 1][1], r.pts[i][0], r.pts[i][1], 200.0, w, c);
            }
        }
    }
    std::fs::write(out, png(&pic)).unwrap();
    good
}

// Places worth a look: name, x, y, the ground's height and the way the road runs (compass degrees), for tools/shot.sh.
fn spots(name: &str) {
    let (seed, cache) = world(name, true);
    let net = IsleRoads::lay(&seed, cache.isle.as_ref().unwrap());
    let say = |label: &str, x: f64, y: f64, dx: f64, dy: f64| {
        let h = worldgen::basins::land(&seed, x, y);
        println!("{} {:.0} {:.0} {:.0} heading {:.0}", label, x, y, h, (dx.atan2(-dy) * 57.29578 + 360.0) % 360.0);
    };
    for road in 1..5u8 {
        let mut n = 0;
        for j in net.nodes.iter().filter(|j| j.kind == 2 && j.road == road) {
            if n < 3 {
                let p = net.pieces.iter().find(|p| (p.x1 - j.x).abs() + (p.y1 - j.y).abs() < 1.0);
                let (dx, dy) = p.map(|p| (p.x2 - p.x1, p.y2 - p.y1)).unwrap_or((0.0, 1.0));
                say(["", "junction-highway", "junction-country", "junction-gravel", "junction-dirt"][road as usize], j.x, j.y, dx, dy);
            }
            n += 1;
        }
    }
    let rivers = cache.isle.as_ref().unwrap();
    for s in rivers.segs.iter() {
        for p in net.pieces.iter() {
            if (p.x1 - s.a[0]).abs() < 900.0 && (p.y1 - s.a[1]).abs() < 900.0 && cross([p.x1, p.y1], [p.x2, p.y2], s.a, s.b) {
                say(["", "bridge-highway", "bridge-country", "bridge-gravel", "bridge-dirt"][p.road as usize], p.x1, p.y1, p.x2 - p.x1, p.y2 - p.y1);
            }
        }
    }
    for f in net.fields.iter().filter(|f| f.ok) {
        let g = worldgen::isleroads::field_goal(f);
        say("airfield-gate", g.x, g.y, -g.dx, -g.dy);
    }
    for (_, _, s) in net.sites.iter() {
        if s.kind != outposts::WATCH && s.kind != outposts::WATER {
            let g = worldgen::isleroads::site_goal(s);
            say(KINDS.iter().find(|k| k.0 == s.kind).unwrap().1, g.x, g.y, -g.dx, -g.dy);
        }
    }
    for l in net.lots.iter().take(3) {
        say("farm", l.px, l.py, -l.fx, -l.fy);
    }
    for class in 0..3 {
        for t in towns_of(&seed).iter().filter(|t| t.class == class).take(2) {
            say(["hamlet", "village", "town"][class as usize], (t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F, 0.0, -1.0);
        }
    }
    for e in net.entries.iter().take(6) {
        say("town-gate", e.x, e.y, e.dx, e.dy);
    }
}

const CORNERS: usize = 6; // the most a network may have and pass: at a junction, along a road
const BENT: i32 = 6;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("now") if args.len() == 4 => now(&args[2], &args[3]),
        Some("plan") if args.len() == 4 => {
            if !plan(&args[2], &args[3]) {
                std::process::exit(1);
            }
        }
        Some("spots") if args.len() == 3 => spots(&args[2]),
        Some("houses") if args.len() == 3 => houses(&args[2]),
        Some("now") => {
            for s in SEEDS {
                now(s, "/dev/null");
            }
        }
        _ => eprintln!("usage: roadcheck now [SEED out.png]"),
    }
}
