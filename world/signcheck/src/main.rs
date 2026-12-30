// signcheck: the road signs of the island (worldgen::signs), measured against the world itself.
//
//   signcheck check SEED                 every sign off every road, lot and water, none over another, every junction and gate with its sign
//                                        or a reason, and every arrow followed to the place it names
//   signcheck spots SEED                 places worth a picture (tools/shot-road.sh: kind X Y GROUND heading H)

use worldgen::hash::Seed;
use worldgen::island::DEFAULT_RADIUS;
use worldgen::isleroads::IsleRoads;
use worldgen::organic::{band_of, rect_seg, rects_overlap};
use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON};
use worldgen::signs::{footprint, Place, Sign, Signs, GATE, KILOMETRE, KM, POST, TO_TOWN, WARN};
use worldgen::terrain::{Cache, Ctx};

fn world(name: &str) -> (Seed, Cache) {
    let mut s = Seed::new(name);
    s.relief = true;
    s.civic = true;
    s.island = DEFAULT_RADIUS;
    s.rivers = true;
    s.roads = true;
    s.grown = true;
    let s = worldgen::roads::with_large(&s);
    let mut c = Cache::new();
    c.air.on = true;
    c.towns.organic = true;
    c.ready_isle(&s);
    (s, c)
}

const KINDS: [&str; 4] = ["town sign", "signpost", "warning", "km post"];
const WHY: [&str; 3] = ["no room", "no town or landmark along any road", "no road to it"];

// The roads by where their ends are: nothing of the list's own graph is used.
struct Ways {
    at: Vec<[f64; 2]>,
    arms: Vec<Vec<(usize, f64, usize)>>, // to, how far, road (usize::MAX: through a town)
}

impl Ways {
    fn node(&mut self, ids: &mut std::collections::HashMap<(i64, i64), usize>, p: [f64; 2]) -> usize {
        let n = self.at.len();
        let k = *ids.entry(((p[0] * 8.0).round() as i64, (p[1] * 8.0).round() as i64)).or_insert(n);
        if k == n {
            self.at.push(p);
            self.arms.push(Vec::new());
        }
        k
    }

    fn of(net: &IsleRoads) -> Ways {
        let mut w = Ways { at: Vec::new(), arms: Vec::new() };
        let mut ids = std::collections::HashMap::new();
        for (i, r) in net.roads.iter().enumerate() {
            let a = w.node(&mut ids, r.pts[0]);
            let b = w.node(&mut ids, r.pts[r.pts.len() - 1]);
            let l: f64 = (1..r.pts.len()).map(|k| (r.pts[k][0] - r.pts[k - 1][0]).hypot(r.pts[k][1] - r.pts[k - 1][1])).sum();
            w.arms[a].push((b, l, i));
            w.arms[b].push((a, l, i));
        }
        let mut gates: Vec<(i32, i32, usize)> = Vec::new();
        for e in net.entries.iter() {
            let k = w.node(&mut ids, [e.x, e.y]);
            gates.push((e.tx, e.ty, k));
        }
        for a in gates.iter() {
            for b in gates.iter() {
                if a.2 != b.2 && a.0 == b.0 && a.1 == b.1 {
                    let l = (w.at[a.2][0] - w.at[b.2][0]).hypot(w.at[a.2][1] - w.at[b.2][1]);
                    w.arms[a.2].push((b.2, l, usize::MAX));
                }
            }
        }
        w
    }

    // The nodes that are the place `p`.
    fn places(&self, net: &IsleRoads, p: &Place) -> Vec<usize> {
        let mut spots: Vec<[f64; 2]> = Vec::new();
        if p.to == TO_TOWN {
            spots.extend(net.entries.iter().filter(|e| e.tx == p.tx && e.ty == p.ty).map(|e| [e.x, e.y]));
        } else {
            for s in net.sites.iter().filter(|s| s.0 == p.tx && s.1 == p.ty && s.2.kind == p.to) {
                let g = worldgen::isleroads::site_goal(&s.2);
                spots.push([g.x - g.dx * g.inn, g.y - g.dy * g.inn]);
            }
            for f in net.fields.iter().filter(|f| f.ok && f.tx == p.tx && f.ty == p.ty && p.to == worldgen::signs::TO_AIRFIELD) {
                let g = worldgen::isleroads::field_goal(f);
                spots.push([g.x - g.dx * g.inn, g.y - g.dy * g.inn]);
            }
        }
        (0..self.at.len()).filter(|k| spots.iter().any(|s| (s[0] - self.at[*k][0]).abs() + (s[1] - self.at[*k][1]).abs() < 2.0)).collect()
    }

    // How far every node is from the places given, never through `blocked`.
    fn to(&self, goals: &[usize], blocked: usize) -> Vec<f64> {
        let mut d = vec![f64::MAX; self.at.len()];
        let mut heap = std::collections::BinaryHeap::new();
        for g in goals {
            d[*g] = 0.0;
            heap.push((std::cmp::Reverse(0u64), *g));
        }
        while let Some((far, k)) = heap.pop() {
            if far.0 > d[k] as u64 {
                continue;
            }
            for a in self.arms[k].iter() {
                let more = d[k] + a.1;
                if a.0 != blocked && more < d[a.0] {
                    d[a.0] = more;
                    heap.push((std::cmp::Reverse(more as u64), a.0));
                }
            }
        }
        d
    }
}

// The arm of node `k` that a plate points along.
fn arm_of(w: &Ways, net: &IsleRoads, k: usize, dx: f64, dy: f64) -> Option<(usize, f64, usize)> {
    let mut best: Option<((usize, f64, usize), f64)> = None;
    for a in w.arms[k].iter() {
        if a.2 == usize::MAX || a.0 == k {
            continue;
        }
        let r = &net.roads[a.2];
        let from_end = (r.pts[0][0] - w.at[k][0]).abs() + (r.pts[0][1] - w.at[k][1]).abs() > 2.0;
        let mut left = a.1.min(400.0);
        let n = r.pts.len();
        let mut q = w.at[k];
        for i in 1..n {
            let (p0, p1) = if from_end { (r.pts[n - i], r.pts[n - 1 - i]) } else { (r.pts[i - 1], r.pts[i]) };
            let l = (p1[0] - p0[0]).hypot(p1[1] - p0[1]).max(1.0e-9);
            let t = (left / l).min(1.0);
            q = [p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t];
            left -= l;
            if left <= 0.0 {
                break;
            }
        }
        let (ux, uy) = (q[0] - w.at[k][0], q[1] - w.at[k][1]);
        let c = (ux * dx + uy * dy) / ux.hypot(uy).max(1.0e-9);
        if best.map(|b| c > b.1).unwrap_or(true) {
            best = Some((*a, c));
        }
    }
    best.filter(|b| b.1 > 0.999).map(|b| b.0)
}

struct Followed {
    walked: f64,
    lost: bool, // some junction on the way did not name the place
}

// Drives from the junction at node `j` along `first`, never back through it, taking at every signpost the arrow that names the place at the distance
// still to go, and where none does, the shortest way.
fn follow(w: &Ways, net: &IsleRoads, posts: &std::collections::HashMap<usize, Sign>, j: usize, first: (usize, f64, usize), p: &Place) -> Option<Followed> {
    let goals = w.places(net, p);
    let d = w.to(&goals, j);
    let (mut from, mut k, mut walked, mut road) = (j, first.0, first.1, first.2);
    let mut lost = false;
    for _ in 0..600 {
        if goals.contains(&k) {
            return Some(Followed { walked: walked, lost: lost });
        }
        let mut next: Option<(usize, f64, usize)> = None;
        if let Some(s) = posts.get(&k) {
            let mut best = f64::MAX;
            for i in 0..s.n {
                let q = &s.plates[i];
                for (line, place) in [(true, q.first), (q.more, q.second)] {
                    if line && place.to == p.to && place.tx == p.tx && place.ty == p.ty && place.dist < best && place.dist < p.dist - walked + 1500.0 {
                        if let Some(a) = arm_of(w, net, k, q.dx, q.dy) {
                            if a.2 != road && a.0 != j {
                                best = place.dist;
                                next = Some(a);
                            }
                        }
                    }
                }
            }
            lost = lost || next.is_none();
        }
        if next.is_none() {
            let mut best = f64::MAX;
            for a in w.arms[k].iter() {
                if a.0 != from && a.0 != j && d[a.0] < f64::MAX && a.1 + d[a.0] < best && (a.2 == usize::MAX || a.2 != road) {
                    best = a.1 + d[a.0];
                    next = Some(*a);
                }
            }
        }
        let a = match next {
            Some(a) => a,
            None => {
                if std::env::var("SIGNTRACE").is_ok() {
                    println!("    stuck at node {} {:?} arms {:?} from {} road {} to go {}", k, w.at[k], w.arms[k], from, road, d[k]);
                }
                return None;
            }
        };
        if std::env::var("SIGNTRACE").is_ok() {
            println!("    {:?} -> {:?} road {} len {:.0} togo {:.0} post {}", w.at[k], w.at[a.0], a.2 as i64, a.1, d[a.0], posts.contains_key(&k));
        }
        from = k;
        k = a.0;
        walked += a.1;
        road = a.2;
    }
    None
}

fn check(name: &str) -> bool {
    let started = std::time::Instant::now();
    let (seed, mut cache) = world(name);
    let signs: Signs = cache.signs.take().expect("signs");
    let again = Signs::lay(&seed, cache.roads.as_ref().expect("roads"), cache.isle.as_ref().unwrap());
    let took = std::time::Instant::now();
    let _ = Signs::lay(&seed, cache.roads.as_ref().expect("roads"), cache.isle.as_ref().unwrap());
    println!("  listed in {:.0} ms", took.elapsed().as_secs_f64() * 1000.0);
    let same = again.list.len() == signs.list.len() && again.list.iter().zip(signs.list.iter()).all(|(a, b)| a.x == b.x && a.y == b.y && a.kind == b.kind);
    cache.signs = Some(again);
    let mut bad = 0;
    if !same {
        println!("  laid again, the list is another");
        bad += 1;
    }
    let mut rects: Vec<Vec<([f64; 6], bool)>> = Vec::new();
    let mut ctxs: std::collections::HashMap<(i32, i32), Ctx> = std::collections::HashMap::new();
    let mut count = [0usize; 4];
    let mut close = 1.0e9f64;
    let mut past = 0;
    for s in signs.list.iter() {
        count[s.kind as usize] += 1;
        let mut f = Vec::new();
        footprint(s, &mut f);
        let cx = (s.x / 1000.0).floor() as i32;
        let cy = (s.y / 1000.0).floor() as i32;
        let ctx = ctxs.entry((cx, cy)).or_insert_with(|| Ctx::new(&seed, &mut cache, cx, cy));
        let mut fault = |what: &str| {
            println!("  {} at {:.0} {:.0}: {}", KINDS[s.kind as usize], s.x, s.y, what);
            bad += 1;
        };
        if !ctx.signs.iter().any(|q| q.x == s.x && q.y == s.y) {
            fault("its chunk does not have it");
        }
        // a sign before a gate stands on the right of who drives in, beside the road that ends there (200 to 400 units before the gate), or for a
        // town beside one that goes on from it (to 770)
        if s.kind == GATE || s.kind == WARN {
            let net = cache.roads.as_ref().unwrap();
            let far = if s.kind == WARN { 410.0 } else { 770.0 };
            let mut beside = false;
            for r in net.roads.iter() {
                if (r.pts[0][0] - s.jx).abs() + (r.pts[0][1] - s.jy).abs() > 2.0 {
                    continue;
                }
                let end = r.pts[r.pts.len() - 1];
                let mut ways: Vec<Vec<[f64; 2]>> = vec![r.pts.clone()];
                for q in net.roads.iter() {
                    let same = |p: [f64; 2]| (p[0] - end[0]).abs() + (p[1] - end[1]).abs() < 2.0;
                    let mut on: Vec<[f64; 2]> = r.pts.clone();
                    if same(q.pts[0]) {
                        on.extend(q.pts.iter().skip(1));
                        ways.push(on);
                    } else if same(q.pts[q.pts.len() - 1]) {
                        on.extend(q.pts.iter().rev().skip(1));
                        ways.push(on);
                    }
                }
                for w in ways.iter() {
                    let mut run = 0.0;
                    for k in 1..w.len() {
                        let (a, b) = (w[k - 1], w[k]);
                        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.0e-9);
                        let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
                        let t = (s.x - a[0]) * ux + (s.y - a[1]) * uy;
                        let off = (s.x - a[0]) * -uy + (s.y - a[1]) * ux;
                        // (the way runs out from the gate: the right of who drives in is its left)
                        beside = beside || (t >= -1.0 && t <= l + 1.0 && run + t >= 190.0 && run + t <= far && off < 0.0 && off > -650.0);
                        run += l;
                    }
                }
            }
            if !beside {
                fault("not beside its road before the gate");
            }
            if (s.x - s.jx).hypot(s.y - s.jy) > 560.0 {
                past += 1;
            }
        }
        for (r, ground) in f.iter() {
            for p in ctx.opieces.iter() {
                let keep = p.hw + if *ground { band_of(p.road) } else { 0.0 };
                let d = rect_seg(r[0], r[1], r[2], r[3], r[4], r[5], p.x1, p.y1, p.x2, p.y2) - keep;
                close = close.min(d);
                if d < 0.0 {
                    if std::env::var("SIGNTRACE").is_ok() {
                        println!("    piece {:.0} {:.0} - {:.0} {:.0} hw {} road {} by {:.1} sign {:.0} {:.0} {:.2} {:.2} gate {:.0} {:.0}", p.x1, p.y1, p.x2, p.y2, p.hw, p.road, d, s.x, s.y, s.dx, s.dy, s.jx, s.jy);
                    }
                    fault("on a road");
                    break;
                }
            }
            if *ground {
                if (0..3).any(|k| {
                    let t = (k as f64 - 1.0) * r[4];
                    ctx.depth(r[0] + r[2] * t, r[1] + r[3] * t) > -20.0
                }) {
                    fault("in water");
                }
                if ctx.olots.iter().any(|l| rects_overlap(r, &[l.px, l.py, -l.fy, l.fx, l.phw, l.phd])) {
                    fault("on a lot");
                }
            }
        }
        rects.push(f);
    }
    for i in 0..rects.len() {
        for j in 0..i {
            let (a, b) = (&signs.list[i], &signs.list[j]);
            if (a.x - b.x).abs() < 600.0 && (a.y - b.y).abs() < 600.0 && rects[i].iter().any(|p| rects[j].iter().any(|q| rects_overlap(&p.0, &q.0))) {
                println!("  {} and {} over one another at {:.0} {:.0}", KINDS[a.kind as usize], KINDS[b.kind as usize], a.x, a.y);
                bad += 1;
            }
        }
    }
    let net = cache.roads.as_ref().unwrap();
    let w = Ways::of(net);
    // every junction of three or more roads
    let mut posts: std::collections::HashMap<usize, Sign> = std::collections::HashMap::new();
    let node_of = |x: f64, y: f64| (0..w.at.len()).find(|k| (w.at[*k][0] - x).abs() + (w.at[*k][1] - y).abs() < 2.0);
    for s in signs.list.iter().filter(|s| s.kind == POST) {
        match node_of(s.jx, s.jy) {
            Some(k) => {
                posts.insert(k, *s);
            }
            None => {
                println!("  a signpost of no junction at {:.0} {:.0}", s.x, s.y);
                bad += 1;
            }
        }
    }
    let mut junctions = 0;
    for k in 0..w.at.len() {
        // (a town's gate is where its streets begin: the hops between gates are not roads)
        if w.arms[k].iter().filter(|a| a.2 != usize::MAX).count() < 3 {
            continue;
        }
        junctions += 1;
        if !posts.contains_key(&k) {
            match signs.skipped.iter().find(|q| q.kind == POST && (q.x - w.at[k][0]).abs() + (q.y - w.at[k][1]).abs() < 2.0) {
                Some(q) => {
                    println!("  no signpost at {:.0} {:.0}: {}", q.x, q.y, WHY[q.why as usize]);
                    if q.why == worldgen::signs::NO_ROOM {
                        bad += 1;
                    }
                }
                None => {
                    println!("  no signpost and no reason at {:.0} {:.0}", w.at[k][0], w.at[k][1]);
                    bad += 1;
                }
            }
        }
    }
    // every gate of a town and of a compound
    let mut wanted: Vec<(u8, f64, f64)> = net.entries.iter().map(|e| (GATE, e.x, e.y)).collect();
    for s in net.sites.iter() {
        let k = s.2.kind;
        if k == NUCLEAR || k == LAB || k == PRISON || k == BASE {
            let g = worldgen::isleroads::site_goal(&s.2);
            wanted.push((WARN, g.x, g.y));
        }
    }
    for (kind, x, y) in wanted.iter() {
        if signs.list.iter().any(|s| s.kind == *kind && (s.jx - x).abs() + (s.jy - y).abs() < 2.0) {
            continue;
        }
        match signs.skipped.iter().find(|q| q.kind == *kind && (q.x - x).abs() + (q.y - y).abs() < 2.0) {
            Some(q) => {
                // (a gate with no room on its right-hand shoulder, or with no road, is a reason)
                println!("  no {} for the gate at {:.0} {:.0}: {}", KINDS[*kind as usize], x, y, WHY[q.why as usize]);
            }
            None => {
                println!("  no {} and no reason for the gate at {:.0} {:.0}", KINDS[*kind as usize], x, y);
                bad += 1;
            }
        }
    }
    // the arrows
    let (mut lines, mut lost, mut worst) = ([0, 0], [0, 0], 0.0f64);
    for s in signs.list.iter().filter(|s| s.kind == POST) {
        let k = match node_of(s.jx, s.jy) {
            Some(k) => k,
            None => continue,
        };
        for i in 0..s.n {
            let q = &s.plates[i];
            let a = match arm_of(&w, net, k, q.dx, q.dy) {
                Some(a) => a,
                None => {
                    println!("  an arrow along no road at {:.0} {:.0}", s.x, s.y);
                    bad += 1;
                    continue;
                }
            };
            for (line, p) in [(true, q.first), (q.more, q.second)] {
                if !line {
                    continue;
                }
                let which = if line && p.to == q.first.to && p.tx == q.first.tx && p.ty == q.first.ty && p.dist == q.first.dist { 0 } else { 1 };
                lines[which] += 1;
                // as it is printed
                let tenths = (p.dist / KILOMETRE * 10.0).round().max(1.0);
                let said = if tenths < 10.0 { tenths / 10.0 } else { (p.dist / KILOMETRE).round() };
                let room = if tenths < 10.0 { 0.1 } else { 0.6 };
                match follow(&w, net, &posts, k, a, &p) {
                    Some(f) => {
                        lost[which] += if f.lost { 1 } else { 0 };
                        let off = (f.walked / KILOMETRE - said).abs();
                        worst = worst.max(off);
                        if off > room {
                            println!("  from {:.0} {:.0}: printed {:.1} km, driven {:.2} km", s.x, s.y, said, f.walked / KILOMETRE);
                            bad += 1;
                        }
                    }
                    None => {
                        println!("  from {:.0} {:.0}: an arrow that does not get there ({:.1} km)", s.x, s.y, said);
                        bad += 1;
                    }
                }
            }
        }
    }
    println!("  {} signs before a gate stand past the junction that lies before it", past);
    println!(
        "  {} town signs, {} signposts for {} junctions, {} warnings, {} km posts; nearest to a road's edge {:.0} units; {} first and {} second lines followed, {} and {} of them by a way where some signpost did not name the place, off by {:.2} km at the most; {:.1} s",
        count[GATE as usize], count[POST as usize], junctions, count[WARN as usize], count[KM as usize], close, lines[0], lines[1], lost[0], lost[1], worst, started.elapsed().as_secs_f64()
    );
    bad == 0
}

fn spots(name: &str) {
    let (seed, mut cache) = world(name);
    for s in cache.roads.as_ref().expect("roads").sites.iter() {
        let c = s.2;
        if c.kind == worldgen::outposts::WATER {
            println!("water-tower {:.0} {:.0} {:.0} (its middle)", c.x, c.y, c.z);
        }
    }
    let signs = cache.signs.take().expect("signs");
    let mut shown = [0usize; 5];
    for s in signs.list.iter() {
        // signposts: those of highways (a second line) apart from those with a landmark
        let highway = s.plates[..s.n].iter().any(|p| p.more);
        let dull = s.kind == POST && (s.n < 3 || !(highway || s.plates[..s.n].iter().any(|p| p.first.to != TO_TOWN)));
        let k = if highway { 4 } else { s.kind as usize };
        if shown[k] >= 3 || dull {
            continue;
        }
        shown[k] += 1;
        let (cx, cy) = ((s.x / 1000.0).floor() as i32, (s.y / 1000.0).floor() as i32);
        let ground = Ctx::new(&seed, &mut cache, cx, cy).altitude(s.x, s.y);
        // towards what one reads: along the way of who drives, at a signpost towards it from the junction
        let (dx, dy) = if s.kind == POST {
            let (x, y) = (s.x - s.jx, s.y - s.jy);
            let l = x.hypot(y);
            (x / l, y / l)
        } else {
            (s.dx, s.dy)
        };
        let heading = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
        println!("{} {:.0} {:.0} {:.0} heading {:.0} num {}", KINDS[s.kind as usize].replace(' ', "-"), s.x, s.y, ground, heading, s.num);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "spots" {
        spots(&args[2]);
    } else if args.len() == 3 && args[1] == "check" {
        if !check(&args[2]) {
            std::process::exit(1);
        }
    } else {
        println!("signcheck check SEED | signcheck spots SEED");
        std::process::exit(2);
    }
}
