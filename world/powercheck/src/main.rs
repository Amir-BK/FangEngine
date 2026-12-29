// powercheck: the power grid of an island (worldgen::power, docs/design/power.md), checked against the land, the roads, the houses and the
// airfields themselves, counted and drawn.
//
//   powercheck plan SEED out.png      the grid measured and drawn: FAIL lines for every rule it breaks, then PASS or FAIL
//   powercheck spots SEED             places worth a picture: NAME X Y ALT HEADING PITCH, for tools/shot.sh

use worldgen::airfield::Airfield;
use worldgen::basins::land;
use worldgen::hash::Seed;
use worldgen::island::{coast_dist, main_dist, DEFAULT_RADIUS};
use worldgen::isleroads::{towns_of, IsleRoads};
use worldgen::organic::{band_of, lot_pad, rpad_distance, OPiece};
use worldgen::outposts::{Site, NUCLEAR};
use worldgen::power::{self, Power, Span, Stand, ANGLE, DOWN, GANTRY, KIOSK, LEANS, POLE, PYLON, STRUT, YARD};
use worldgen::relief;
use worldgen::roads::{organic_radius, Town, HAMLET, OMT_F, TOWN};
use worldgen::terrain::{chunk_of, seg_dist, Cache, Ctx};
use worldgen::zones::{forest_chunk, Lobes};

const NONE: u32 = 0xffff_ffff; // IsleRivers::lake_at where there is no lake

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

    fn disc(&mut self, x: f64, y: f64, r: f64, c: [u8; 3]) {
        let cx = (x - self.x0) / self.scale;
        let cy = (y - self.y0) / self.scale;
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

    // A line at least `least` pixels wide.
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, least: f64, c: [u8; 3]) {
        let r = least / 2.0 * self.scale;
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

struct World {
    seed: Seed,
    cache: Cache,
    net: IsleRoads,
    towns: Vec<Town>,
    fields: Vec<Airfield>,
    sites: Vec<Site>, // as isleroads hands them to the grid: with the places' squares
}

fn world(name: &str) -> World {
    let mut s = Seed::new(name);
    s.relief = true;
    s.civic = true;
    s.island = DEFAULT_RADIUS;
    s.rivers = true;
    s.roads = true;
    s.grown = true;
    let mut c = Cache::new();
    c.air.on = true;
    c.towns.organic = true;
    c.ready_isle(&s);
    let net = c.laid(&s).unwrap().clone();
    let towns = towns_of(&s);
    let fields: Vec<Airfield> = net.fields.iter().filter(|f| f.ok).cloned().collect();
    let mut sites: Vec<Site> = net.sites.iter().map(|s| s.2).collect();
    sites.extend(net.places.squares());
    World { seed: s, cache: c, net: net, towns: towns, fields: fields, sites: sites }
}

fn grid(w: &World) -> Option<Power> {
    power::build(&w.seed, w.cache.network(&w.seed).unwrap(), &w.towns, &w.fields, &w.sites, &w.net)
}

// Every number of a grid, to the bit.
fn bits(p: &Power) -> Vec<u64> {
    let mut out = Vec::new();
    for s in p.stands.iter() {
        out.extend([s.kind as u64, s.fate as u64, s.nest as u64]);
        out.extend([s.x, s.y, s.z, s.ux, s.uy, s.tall, s.tip].map(|v| v.to_bits()));
    }
    for s in p.spans.iter() {
        out.extend([s.a as u64, s.b as u64, s.parted as u64, s.sag.to_bits()]);
    }
    for y in p.yards.iter() {
        out.extend([y.x, y.y, y.z, y.ux, y.uy, y.low].map(|v| v.to_bits()));
    }
    for l in p.left_out.iter() {
        out.extend([l[0].to_bits(), l[1].to_bits()]);
    }
    out
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

fn centre(t: &Town) -> [f64; 2] {
    [(t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F]
}

fn at(s: &Stand) -> [f64; 2] {
    [s.x, s.y]
}

fn long(p: &Power, s: &Span) -> f64 {
    dist(at(&p.stands[s.a as usize]), at(&p.stands[s.b as usize]))
}

const NAMES: [&str; 6] = ["pylon", "angle", "gantry", "pole", "strut", "kiosk"];

struct Report {
    fails: Vec<String>,
}

impl Report {
    fn fail(&mut self, text: String) {
        self.fails.push(text);
    }
}

// Is a point of a wire or a stand on a lot's pad?
fn on_lot(w: &World, x: f64, y: f64) -> bool {
    w.net.lots.iter().any(|l| (l.px - x).abs() < 2000.0 && (l.py - y).abs() < 2000.0 && rpad_distance(&lot_pad(l), x, y, 1.0) <= 0.0)
}

fn in_town(w: &World, x: f64, y: f64) -> bool {
    w.towns.iter().any(|t| dist(centre(t), [x, y]) < organic_radius(t))
}

fn under_approach(w: &World, x: f64, y: f64) -> bool {
    w.fields.iter().any(|f| f.headroom(x, y) < 1.0e6 || f.footprint_distance(x, y) <= 0.0)
}

fn on_road(near: &Vec<OPiece>, x: f64, y: f64) -> bool {
    near.iter().any(|p| seg_dist(x, y, p.x1, p.y1, p.x2, p.y2) <= p.hw + band_of(p.road))
}

// The terrain's ground, with the last few chunks' contexts kept.
struct Ground {
    kept: Vec<(i32, i32, Ctx)>,
}

impl Ground {
    fn at(&mut self, seed: &Seed, cache: &mut Cache, x: f64, y: f64) -> f64 {
        let (cx, cy) = (chunk_of(x), chunk_of(y));
        if let Some(k) = self.kept.iter().position(|c| c.0 == cx && c.1 == cy) {
            return self.kept[k].2.ground(x, y);
        }
        if self.kept.len() >= 12 {
            self.kept.remove(0);
        }
        self.kept.push((cx, cy, Ctx::new(seed, cache, cx, cy)));
        self.kept[self.kept.len() - 1].2.ground(x, y)
    }
}

fn check(w: &mut World, p: &Power) -> Report {
    let mut ground = Ground { kept: Vec::new() };
    let mut r = Report { fails: Vec::new() };
    let water = w.cache.network(&w.seed).unwrap().clone();
    let water = &water;
    for (k, s) in p.stands.iter().enumerate() {
        let what = format!("{} {} at {:.0} {:.0}", NAMES[s.kind as usize], k, s.x, s.y);
        if ![s.x, s.y, s.z, s.ux, s.uy, s.tall, s.tip].iter().all(|v| v.is_finite()) {
            r.fail(format!("{}: a number is not finite", what));
            continue;
        }
        if ((s.ux * s.ux + s.uy * s.uy).sqrt() - 1.0).abs() > 1.0e-6 {
            r.fail(format!("{}: its direction is no unit vector", what));
        }
        if main_dist(w.seed.sh, w.seed.island, s.x, s.y) <= 0.0 || water.edge(s.x, s.y) <= 0.0 || water.lake_at(s.x, s.y) != NONE {
            r.fail(format!("{}: in water", what));
        }
        let mut near = Vec::new();
        w.net.pieces_near(s.x, s.y, s.x, s.y, 100.0, &mut near);
        if on_road(&near, s.x, s.y) {
            r.fail(format!("{}: on a road", what));
        }
        if on_lot(w, s.x, s.y) {
            r.fail(format!("{}: on a lot", what));
        }
        if under_approach(w, s.x, s.y) {
            r.fail(format!("{}: under an approach", what));
        }
        if in_town(w, s.x, s.y) {
            r.fail(format!("{}: inside a town", what));
        }
        if s.tall > 300.0 {
            r.fail(format!("{}: raised by {:.0}", what, s.tall));
        }
    }
    for (k, s) in p.spans.iter().enumerate() {
        let (a, b) = (p.stands[s.a as usize], p.stands[s.b as usize]);
        let high = a.high_voltage();
        let l = long(p, s);
        let what = format!("span {} ({} kV) at {:.0} {:.0}", k, if high { 110 } else { 10 }, (a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
        if high != b.high_voltage() {
            r.fail(format!("{}: joins the two voltages", what));
        }
        if !(l <= 9000.0) || !s.sag.is_finite() {
            r.fail(format!("{}: {:.0} long, sag {}", what, l, s.sag));
            continue;
        }
        if l < if high { 900.0 } else { 150.0 } && a.kind != GANTRY && b.kind != GANTRY {
            r.fail(format!("{}: only {:.0} long", what, l));
        }
        if (a.fate == DOWN || b.fate == DOWN) && s.parted != (1u8 << p.wires(s)) - 1 {
            r.fail(format!("{}: a wire is held by a stand that is down", what));
        }
        let mut near = Vec::new();
        w.net.pieces_near(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y), 400.0, &mut near);
        let n = (l / 50.0).ceil().max(1.0) as i32;
        let (mut low, mut low_road) = (1.0e9f64, 1.0e9f64);
        let (mut town, mut lot, mut air) = (false, false, false);
        for wire in 0..p.wires(s) {
            for i in 0..n + 1 {
                let q = p.at(s, wire, (i as f64) / (n as f64));
                if !q.iter().all(|v| v.is_finite()) {
                    low = -1.0e9;
                    continue;
                }
                if i % 4 == 0 {
                    town = town || in_town(w, q[0], q[1]);
                    lot = lot || on_lot(w, q[0], q[1]);
                    air = air || under_approach(w, q[0], q[1]);
                }
                if s.parted & (1 << wire) != 0 {
                    continue;
                }
                // the ground under it: the land, or as the terrain makes it (by a river, and under a road, where a bridge stands high)
                let road = on_road(&near, q[0], q[1]);
                let mut h = q[2] - land(&w.seed, q[0], q[1]);
                if road || h < if high { 240.0 } else { 160.0 } {
                    h = q[2] - ground.at(&w.seed, &mut w.cache, q[0], q[1]);
                }
                low = low.min(h);
                if road {
                    low_road = low_road.min(h);
                }
            }
        }
        let least = if high { 233.0 } else { 150.0 };
        if low < least {
            r.fail(format!("{}: a wire {:.0} over the ground", what, low));
        }
        if !high && low_road < 180.0 {
            r.fail(format!("{}: a wire {:.0} over a road ({:.0} long, {} {:.0} {:.0} to {} {:.0} {:.0}, tips {} {})", what, low_road, l, NAMES[a.kind as usize], a.x, a.y, NAMES[b.kind as usize], b.x, b.y, a.tip, b.tip));
        }
        if town {
            r.fail(format!("{}: over a town", what));
        }
        if lot {
            r.fail(format!("{}: over a lot", what));
        }
        if air {
            r.fail(format!("{}: over an airfield or under its approach", what));
        }
    }
    // where a 10 kV wire passes under a 110 kV span, they must not meet
    for q in p.spans.iter() {
        let (c, d) = (p.stands[q.a as usize], p.stands[q.b as usize]);
        if c.high_voltage() {
            continue;
        }
        for s in p.spans.iter() {
            let (a, b) = (p.stands[s.a as usize], p.stands[s.b as usize]);
            if !a.high_voltage() || s.parted != 0 || q.parted != 0 {
                continue;
            }
            let den = (d.x - c.x) * (b.y - a.y) - (d.y - c.y) * (b.x - a.x);
            if den == 0.0 {
                continue;
            }
            let t = ((a.x - c.x) * (b.y - a.y) - (a.y - c.y) * (b.x - a.x)) / den;
            let u = ((a.x - c.x) * (d.y - c.y) - (a.y - c.y) * (d.x - c.x)) / den;
            if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 && p.at(s, 0, u)[2] - p.at(q, 2, t)[2] < 50.0 {
                r.fail(format!("10 kV and 110 kV wires meet at {:.0} {:.0}", c.x + (d.x - c.x) * t, c.y + (d.y - c.y) * t));
            }
        }
    }
    for (k, y) in p.yards.iter().enumerate() {
        let what = format!("yard {} at {:.0} {:.0}", k, y.x, y.y);
        let (mut low, mut high) = (1.0e9f64, -1.0e9f64);
        let mut taken = "";
        for j in 0..15 {
            for i in 0..19 {
                let (a, o) = (YARD.0 * ((i as f64) / 9.0 - 1.0), YARD.1 * ((j as f64) / 7.0 - 1.0));
                let (x, yy) = (y.x + y.ux * a - y.uy * o, y.y + y.uy * a + y.ux * o);
                let h = ground.at(&w.seed, &mut w.cache, x, yy);
                low = low.min(h);
                high = high.max(h);
                let mut near = Vec::new();
                w.net.pieces_near(x, yy, x, yy, 100.0, &mut near);
                if on_road(&near, x, yy) {
                    taken = "a road";
                }
                if on_lot(w, x, yy) {
                    taken = "a lot";
                }
                if water.edge(x, yy) <= 0.0 || water.lake_at(x, yy) != NONE {
                    taken = "water";
                }
                if in_town(w, x, yy) {
                    taken = "a town";
                }
            }
        }
        if high - low > 62.0 || (y.z - high).abs() > 12.0 || (y.low - low).abs() > 12.0 {
            r.fail(format!("{}: steep ground, {:.0} from {:.0} to {:.0} (says {:.0} to {:.0})", what, high - low, low, high, y.low, y.z));
        }
        if taken != "" {
            r.fail(format!("{}: on {}", what, taken));
        }
    }
    // the ground the stands go by is the ground the world makes
    for k in 0..p.stands.len() {
        let s = p.stands[k];
        let g = ground.at(&w.seed, &mut w.cache, s.x, s.y);
        if (g - s.z).abs() > 40.0 {
            r.fail(format!("{} at {:.0} {:.0}: stands at {:.0}, the ground is at {:.0}", NAMES[s.kind as usize], s.x, s.y, s.z, g));
        }
    }
    connected(w, p, &mut r);
    r
}

// Every line leads from the station: the 110 kV lines are one tree with its yard, and every 10 kV line begins at a yard, or in a town that a
// line comes to from another side (under the town).
fn connected(w: &World, p: &Power, r: &mut Report) {
    let n = p.stands.len();
    let mut part: Vec<usize> = (0..n).collect();
    fn root(part: &mut Vec<usize>, mut k: usize) -> usize {
        while part[k] != k {
            part[k] = part[part[k]];
            k = part[k];
        }
        k
    }
    for s in p.spans.iter() {
        let (a, b) = (root(&mut part, s.a as usize), root(&mut part, s.b as usize));
        part[a] = b;
    }
    let parts: Vec<usize> = (0..n).map(|k| root(&mut part, k)).collect();
    let station = match w.sites.iter().find(|s| s.kind == NUCLEAR) {
        Some(s) => *s,
        None => return r.fail("a grid and no station".to_string()),
    };
    if p.yards.is_empty() || dist([p.yards[0].x, p.yards[0].y], [station.x, station.y]) > station.half + 16_000.0 {
        r.fail("the first yard is not at the station".to_string());
        return;
    }
    let gantry = |y: usize| (0..n).find(|&k| p.stands[k].kind == GANTRY && dist(at(&p.stands[k]), [p.yards[y].x, p.yards[y].y]) < YARD.0);
    for y in 0..p.yards.len() {
        match (gantry(y), gantry(0)) {
            (Some(a), Some(b)) if parts[a] == parts[b] => {}
            _ => r.fail(format!("yard {} is not connected to the station", y)),
        }
    }
    if let Some(g) = gantry(0) {
        for k in 0..n {
            if p.stands[k].high_voltage() && parts[k] != parts[g] {
                r.fail(format!("110 kV stand {} at {:.0} {:.0} is not connected to the station", k, p.stands[k].x, p.stands[k].y));
                break;
            }
        }
    }
    let mut fed = vec![false; n];
    for k in 0..n {
        let s = &p.stands[k];
        if !s.high_voltage() && p.yards.iter().any(|y| dist(at(s), [y.x, y.y]) < 1500.0) {
            fed[parts[k]] = true;
        }
    }
    loop {
        let mut more = false;
        for t in w.towns.iter() {
            let near: Vec<usize> = (0..n).filter(|&k| !p.stands[k].high_voltage() && dist(at(&p.stands[k]), centre(t)) < organic_radius(t) + 4000.0).collect();
            // (a large town's yard feeds them underground too)
            let yard = t.class == TOWN && p.yards.iter().any(|y| dist([y.x, y.y], centre(t)) < organic_radius(t) + 6500.0);
            if yard || near.iter().any(|&k| fed[parts[k]]) {
                for &k in near.iter() {
                    if !fed[parts[k]] && p.stands[k].kind == STRUT {
                        fed[parts[k]] = true;
                        more = true;
                    }
                }
            }
        }
        if !more {
            break;
        }
    }
    let mut unfed = 0;
    for k in 0..n {
        if !p.stands[k].high_voltage() && !fed[parts[k]] {
            unfed += 1;
            if unfed == 1 {
                r.fail(format!("10 kV {} {} at {:.0} {:.0} is on a line that begins nowhere", NAMES[p.stands[k].kind as usize], k, p.stands[k].x, p.stands[k].y));
            }
        }
    }
}

// The villages and hamlets of the main island, and whether a transformer stands at their edge.
fn villages(w: &World, p: &Power) -> Vec<(Town, bool)> {
    let mut out = Vec::new();
    for t in w.towns.iter() {
        let c = centre(t);
        if t.class == TOWN || main_dist(w.seed.sh, w.seed.island, c[0], c[1]) <= 0.0 {
            continue;
        }
        let has = p.stands.iter().any(|s| s.kind == KIOSK && dist(at(s), c) < organic_radius(t) + 4000.0);
        out.push((*t, has));
    }
    out
}

fn draw(w: &World, p: Option<&Power>, out: &str) {
    let size = 1600;
    let half = (w.seed.island as f64) * 1.02;
    let mut pic = Picture { w: size, h: size, px: vec![0u8; size * size * 3], x0: -half, y0: -half, scale: 2.0 * half / (size as f64) };
    for j in 0..size {
        for i in 0..size {
            let x = pic.x0 + (i as f64 + 0.5) * pic.scale;
            let y = pic.y0 + (j as f64 + 0.5) * pic.scale;
            let c = if coast_dist(&w.seed, x, y) <= 0.0 {
                [120, 160, 190]
            } else {
                let k = (relief::height(&w.seed, x, y) / 5000.0).min(1.0);
                [(178.0 + 50.0 * k) as u8, (196.0 + 20.0 * k) as u8, (150.0 + 70.0 * k) as u8]
            };
            pic.put(i as i64, j as i64, c);
        }
    }
    let water = w.cache.network(&w.seed).unwrap();
    for l in water.pools.iter() {
        for b in 0..l.h {
            for a in 0..l.w {
                if l.wet[(b * l.w + a) as usize] != 0 {
                    pic.disc(((l.i0 + a) as f64) * 100.0, ((l.j0 + b) as f64) * 100.0, 60.0, [120, 160, 190]);
                }
            }
        }
    }
    for s in water.segs.iter() {
        pic.line(s.a[0], s.a[1], s.b[0], s.b[1], 1.0, [120, 160, 190]);
    }
    for e in w.net.pieces.iter() {
        pic.line(e.x1, e.y1, e.x2, e.y2, 1.0, [236, 232, 220]);
    }
    for f in w.fields.iter() {
        let (a, b) = (f.threshold_a(), f.threshold_b());
        pic.line(a.0, a.1, b.0, b.1, 5.0, [70, 70, 76]);
    }
    for t in w.towns.iter() {
        let c = centre(t);
        let n = 120;
        for k in 0..n {
            let a = (k as f64) * 6.283185307 / (n as f64);
            pic.disc(c[0] + organic_radius(t) * a.cos(), c[1] + organic_radius(t) * a.sin(), 300.0, if t.class == HAMLET { [150, 140, 130] } else { [100, 90, 80] });
        }
    }
    if let Some(p) = p {
        for s in p.spans.iter() {
            let (a, b) = (p.stands[s.a as usize], p.stands[s.b as usize]);
            if a.high_voltage() {
                pic.line(a.x, a.y, b.x, b.y, 3.0, if s.parted != 0 { [200, 60, 200] } else { [20, 20, 20] });
            } else {
                pic.line(a.x, a.y, b.x, b.y, 1.2, [30, 60, 200]);
            }
        }
        for s in p.stands.iter() {
            match s.kind {
                PYLON => pic.disc(s.x, s.y, 800.0, if s.fate == DOWN { [230, 30, 30] } else { [20, 20, 20] }),
                ANGLE => pic.disc(s.x, s.y, 1100.0, [20, 20, 20]),
                KIOSK => pic.disc(s.x, s.y, 1200.0, [250, 140, 0]),
                STRUT => pic.disc(s.x, s.y, 500.0, [30, 60, 200]),
                _ => {}
            }
        }
        for y in p.yards.iter() {
            pic.disc(y.x, y.y, 2000.0, [250, 220, 0]);
            pic.disc(y.x, y.y, 900.0, [20, 20, 20]);
        }
        for l in p.left_out.iter() {
            pic.disc(l[0], l[1], 4000.0, [230, 30, 30]);
        }
        for (t, has) in villages(w, p) {
            if !has {
                let c = centre(&t);
                pic.disc(c[0], c[1], 1800.0, [230, 30, 30]);
            }
        }
    }
    for s in w.sites.iter().filter(|s| s.kind == NUCLEAR) {
        pic.disc(s.x, s.y, 2500.0, [230, 60, 200]);
    }
    std::fs::write(out, png(&pic)).unwrap();
}

const M: f64 = 0.03; // metres in a unit

fn plan(name: &str, out: &str) -> bool {
    let mut w = world(name);
    let start = std::time::Instant::now();
    let again = grid(&w);
    let took = start.elapsed().as_secs_f64() * 1000.0;
    let p = w.net.power.clone();
    let mut report = Report { fails: Vec::new() };
    if let Some(p) = &p {
        report = check(&mut w, p);
    }
    if again.as_ref().map(bits) != p.as_ref().map(bits) {
        report.fail("two builds of one seed differ".to_string());
    }
    let station = w.sites.iter().find(|s| s.kind == NUCLEAR && main_dist(w.seed.sh, w.seed.island, s.x, s.y) > 0.0).is_some();
    let goals = w.towns.iter().filter(|t| t.class == TOWN && main_dist(w.seed.sh, w.seed.island, centre(t)[0], centre(t)[1]) > 0.0).count();
    match &p {
        None => {
            if station && goals > 0 {
                report.fail("a station and large towns, and no grid".to_string());
            }
            println!("{}: no grid (station: {}, large towns: {}); built in {:.0} ms", name, station, goals, took);
        }
        Some(p) => {
            let v = villages(&w, p);
            let reached = v.iter().filter(|v| v.1).count();
            println!("{}: built in {:.0} ms; {} of {} large towns, {} of {} villages and hamlets", name, took, goals - p.left_out.len(), goals, reached, v.len());
            let count = |k: u8| p.stands.iter().filter(|s| s.kind == k).count();
            let (mut km, mut aside) = ([0.0, 0.0], 0.0f64);
            for s in p.spans.iter() {
                km[if p.stands[s.a as usize].high_voltage() { 0 } else { 1 }] += long(p, s) * M / 1000.0;
            }
            let mut spans: Vec<f64> = p.spans.iter().filter(|s| p.stands[s.a as usize].kind <= ANGLE && p.stands[s.b as usize].kind <= ANGLE).map(|s| long(p, s)).collect();
            spans.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if !spans.is_empty() {
                aside = spans[spans.len() / 2];
            }
            println!("  110 kV: {:.1} km, {} pylons, {} at turns, {} yards; spans {:.0} to {:.0}, median {:.0}; {} short of 5000, {} over 8300; {} raised", km[0], count(PYLON), count(ANGLE), p.yards.len(), spans.first().unwrap_or(&0.0), spans.last().unwrap_or(&0.0), aside, spans.iter().filter(|l| **l < 5000.0).count(), spans.iter().filter(|l| **l > 8300.0).count(), p.stands.iter().filter(|s| s.tall > 0.0).count());
            println!("  10 kV: {:.1} km, {} poles, {} struts, {} kiosks; {} lean, {} broken off, {} nests", km[1], count(POLE), count(STRUT), count(KIOSK), p.stands.iter().filter(|s| s.fate == LEANS).count(), p.stands.iter().filter(|s| s.fate == DOWN && !s.high_voltage()).count(), p.stands.iter().filter(|s| s.nest).count());
            println!("  damage: {} of the 110 kV spans have a parted wire, {} pylons down", p.spans.iter().filter(|s| p.stands[s.a as usize].high_voltage() && s.parted != 0).count(), p.stands.iter().filter(|s| s.fate == DOWN && s.high_voltage()).count());
            for l in p.left_out.iter() {
                println!("  left out: the town at {:.0} {:.0}", l[0], l[1]);
            }
            for (t, has) in v.iter() {
                if !has {
                    let c = centre(t);
                    println!("  left out: the {} at {:.0} {:.0}, {} ways in", if t.class == HAMLET { "hamlet" } else { "village" }, c[0], c[1], w.net.entries.iter().filter(|e| e.tx == t.tx && e.ty == t.ty).count());
                }
            }
        }
    }
    draw(&w, p.as_ref(), out);
    for f in report.fails.iter().take(20) {
        println!("  FAIL {}", f);
    }
    if report.fails.len() > 20 {
        println!("  FAIL ... {} in all", report.fails.len());
    }
    println!("{} {}", if report.fails.is_empty() { "PASS" } else { "FAIL" }, name);
    report.fails.is_empty()
}

// A picture from `back` behind and `aside` of a point, looking at it: `up` over the ground there.
fn view(w: &World, name: &str, to: [f64; 2], along: [f64; 2], back: f64, aside: f64, up: f64, pitch: f64) {
    let c = [to[0] - along[0] * back - along[1] * aside, to[1] - along[1] * back + along[0] * aside];
    let (dx, dy) = (to[0] - c[0], to[1] - c[1]);
    let heading = (dx.atan2(-dy) * 57.29578 + 360.0) % 360.0;
    println!("{} {:.0} {:.0} {:.0} {:.0} {:.0}", name, c[0], c[1], land(&w.seed, c[0], c[1]).max(0.0) + up, heading, pitch);
}

fn spots(name: &str) {
    let w = world(name);
    let p = match &w.net.power {
        Some(p) => p.clone(),
        None => return println!("no grid"),
    };
    let way = |s: &Stand| [s.ux, s.uy];
    let whole = |s: &Span| s.parted == 0;
    // a pylon from near by
    if let Some(s) = p.stands.iter().find(|s| s.kind == PYLON && s.fate != DOWN) {
        view(&w, "pylon", at(s), way(s), 900.0, 700.0, 70.0, 20.0);
    }
    // a line through a forest: the middle of a span in a wooded chunk, and along it
    let mut lobes = Lobes::new();
    let mut woods: Option<(f64, [f64; 2], [f64; 2])> = None;
    for s in p.spans.iter() {
        let (a, b) = (p.stands[s.a as usize], p.stands[s.b as usize]);
        if a.kind > ANGLE || b.kind > ANGLE || !whole(s) {
            continue;
        }
        let mid = [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5];
        let mut n = 0;
        for j in -3i32..4 {
            for i in -3i32..4 {
                n += forest_chunk(&w.seed, &mut lobes, mid[0] + (i as f64) * 1000.0, mid[1] + (j as f64) * 1000.0) as i32;
            }
        }
        let score = (n as f64) - land(&w.seed, mid[0], mid[1]) / 500.0;
        let l = dist(at(&a), at(&b));
        if woods.map_or(true, |q| score > q.0) {
            woods = Some((score, mid, [(b.x - a.x) / l, (b.y - a.y) / l]));
        }
    }
    if let Some((_, mid, u)) = woods {
        view(&w, "forest", mid, u, 3500.0, 0.0, 1300.0, -14.0);
        view(&w, "forest-ground", mid, u, 1800.0, 100.0, 60.0, 9.0);
    }
    for (k, y) in p.yards.iter().enumerate().skip(1).take(2) {
        view(&w, if k == 1 { "yard" } else { "yard-2" }, [y.x, y.y], [y.ux, y.uy], 1100.0, 800.0, 420.0, -15.0);
    }
    if let Some(y) = p.yards.first() {
        view(&w, "station-yard", [y.x, y.y], [y.ux, y.uy], 1300.0, 900.0, 520.0, -16.0);
    }
    if let Some(s) = p.stands.iter().find(|s| s.kind == KIOSK) {
        view(&w, "kiosk", at(s), way(s), 500.0, 250.0, 130.0, 6.0);
    }
    // three poles in a row
    for s in p.spans.iter() {
        let (a, b) = (p.stands[s.a as usize], p.stands[s.b as usize]);
        if a.kind == POLE && b.kind == POLE && a.fate != DOWN && p.spans.iter().any(|q| q.a == s.b && p.stands[q.b as usize].kind == POLE) {
            view(&w, "poles", at(&b), way(&b), 1800.0, 260.0, 110.0, 3.0);
            break;
        }
    }
    if let Some(s) = p.spans.iter().find(|s| p.stands[s.a as usize].kind <= ANGLE && p.stands[s.b as usize].kind <= ANGLE && s.parted != 0 && p.stands[s.a as usize].fate != DOWN && p.stands[s.b as usize].fate != DOWN) {
        let (a, b) = (p.stands[s.a as usize], p.stands[s.b as usize]);
        let l = dist(at(&a), at(&b));
        view(&w, "parted", [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5], [(b.x - a.x) / l, (b.y - a.y) / l], 2600.0, 1400.0, 450.0, -6.0);
    }
    if let Some(s) = p.stands.iter().find(|s| s.fate == DOWN && s.kind == PYLON) {
        view(&w, "fallen", at(s), way(s), 700.0, 1500.0, 500.0, -13.0);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("plan") if args.len() == 4 => {
            if !plan(&args[2], &args[3]) {
                std::process::exit(1);
            }
        }
        Some("spots") if args.len() == 3 => spots(&args[2]),
        _ => eprintln!("usage: powercheck plan SEED out.png | powercheck spots SEED"),
    }
}
