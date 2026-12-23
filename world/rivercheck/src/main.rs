// rivercheck: the check, the timings and the map of worldgen::rivers, the port of the game's river network.
//
//   rivercheck dump < cases.txt > out.txt     answers the commands of tools/golden/rivers.mjs, which compares every value with the
//                                             original JavaScript (tools/check-rivers.sh runs both)
//   rivercheck time [seed]                    the cost of a fresh network, of fresh regions, of cached queries and of single steps
//   rivercheck map seed out.png [half]        a map of the network round the spawn (half: half the side in world units, default 64000)
//   rivercheck fit [seed [island]]            how our ground, or the island's, stands against the water levels of the network

use std::io::{Read, Write};
use std::time::Instant;

use worldgen::hash::Seed;
use worldgen::rivers::{class_name, Rivers, BROOK, OMT, REGION, VALLEY_HALF, WIDTH};
use worldgen::rivers_levels::{lake_kind_name, EndLake, RiverLake};
use worldgen::rivers_query::{Hit, Line};
use worldgen::terrain::{ground_height, Cache};

// ---- dump: one block of lines per command ----

fn h(o: &mut String, v: f64) {
    o.push_str(&format!(" {:016x}", v.to_bits()));
}

fn d(o: &mut String, v: i64) {
    o.push_str(&format!(" {}", v));
}

fn b(o: &mut String, v: bool) {
    o.push_str(if v { " 1" } else { " 0" });
}

fn end_line(o: &mut String) {
    o.push('\n');
}

fn cell_list(o: &mut String, cells: &Vec<(i32, i32)>) {
    d(o, cells.len() as i64);
    for c in cells.iter() {
        o.push_str(&format!(" {},{}", c.0, c.1));
    }
}

fn opt_cell(o: &mut String, c: Option<(i32, i32)>) {
    match c {
        Some(c) => o.push_str(&format!(" {},{}", c.0, c.1)),
        None => o.push_str(" -"),
    }
}

fn hex_of(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).unwrap())
}

fn int_of(s: &str) -> i32 {
    s.parse::<i32>().unwrap()
}

fn level_rows(o: &mut String, rows: &Vec<[f64; 13]>) {
    d(o, rows.len() as i64);
    end_line(o);
    for r in rows.iter() {
        o.push('l');
        for q in 0..13 {
            h(o, r[q]);
        }
        end_line(o);
    }
}

fn end_lake_line(o: &mut String, l: &EndLake, level: f64) {
    o.push_str("end-lake");
    h(o, l.x);
    h(o, l.y);
    d(o, l.rx as i64);
    d(o, l.ry as i64);
    o.push_str(&format!(" {}", lake_kind_name(l.kind)));
    h(o, l.r);
    h(o, l.shore);
    d(o, l.chain as i64);
    o.push_str(&format!(" {}", lake_kind_name(l.wanted)));
    d(o, l.inflows as i64);
    h(o, l.node_x);
    h(o, l.node_y);
    h(o, level);
    end_line(o);
}

fn river_lake_line(o: &mut String, l: &RiverLake) {
    o.push_str("river-lake");
    h(o, l.x);
    h(o, l.y);
    h(o, l.r);
    h(o, l.shore);
    h(o, l.level);
    h(o, l.depth);
    o.push_str(&format!(" {} {},{}", class_name(l.cls), l.reach.0, l.reach.1));
    d(o, l.cell as i64);
    o.push_str(&format!(" {},{}", l.region.0, l.region.1));
    end_line(o);
}

fn lines_out(o: &mut String, lines: &Vec<Line>) {
    o.push_str("lines");
    d(o, lines.len() as i64);
    end_line(o);
    for l in lines.iter() {
        o.push_str("line");
        h(o, l.half_w);
        b(o, l.out);
        d(o, l.pts.len() as i64);
        for v in l.pts.iter() {
            h(o, *v);
        }
        end_line(o);
    }
}

fn hit_line(o: &mut String, net: &mut Rivers, hit: &Hit) {
    o.push_str("hit");
    h(o, hit.dist);
    o.push_str(&format!(" {}", class_name(hit.cls)));
    h(o, hit.half_width);
    b(o, hit.water);
    h(o, hit.dx);
    h(o, hit.dy);
    b(o, hit.road);
    h(o, hit.along);
    h(o, hit.side);
    let level = net.level_of(hit);
    h(o, level);
    let low = net.level_min_of(hit);
    h(o, low);
    let down = net.downstream_of(hit);
    h(o, down);
    end_line(o);
}

fn node_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    let n = net.node(rx, ry);
    o.push_str("node");
    d(o, n.i as i64);
    d(o, n.j as i64);
    h(o, n.x);
    h(o, n.y);
    h(o, n.p);
    h(o, n.ramp);
    b(o, n.sea);
    b(o, n.town);
    b(o, n.road);
    b(o, n.lost);
    b(o, n.moved);
    end_line(o);
    o.push_str("links");
    for l in net.links(rx, ry) {
        o.push_str(&format!(" {},{}", l.0, l.1));
    }
    end_line(o);
}

fn flow_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    match net.flow(rx, ry) {
        None => o.push_str("flow -\n"),
        Some(f) => {
            o.push_str("flow");
            o.push_str(&format!(" {},{}", f.rx, f.ry));
            d(o, net.paths[f.path].crossings as i64);
            cell_list(o, &net.paths[f.path].cells);
            end_line(o);
        }
    }
}

fn reach_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    let at = net.reach(rx, ry);
    let r = net.reaches[at].clone();
    if let Some(e) = r.end {
        o.push_str("tree-end");
        o.push_str(&format!(" {}", lake_kind_name(e.kind)));
        h(o, e.radius);
        d(o, e.inflows as i64);
        o.push_str(&format!(" {}", class_name(e.widest)));
        d(o, e.chain as i64);
        h(o, e.x);
        h(o, e.y);
        end_line(o);
        return;
    }
    if r.cells.len() == 0 {
        o.push_str("none\n");
        return;
    }
    o.push_str("reach");
    o.push_str(&format!(" {},{}", r.to.0, r.to.1));
    b(o, r.to_sea);
    opt_cell(o, r.after);
    d(o, r.join_at as i64);
    b(o, r.join_block);
    b(o, r.join_on_node);
    d(o, r.arrive as i64);
    d(o, r.crossings as i64);
    d(o, r.chain as i64);
    o.push_str(&format!(" {}", class_name(r.cls)));
    d(o, r.full_length as i64);
    cell_list(o, &r.cells);
    end_line(o);
    o.push_str("classes");
    for c in r.cls_at.iter() {
        o.push_str(&format!(" {}", class_name(*c)));
    }
    end_line(o);
    o.push_str("arrivals");
    for a in r.arrivals.iter() {
        if a.spawn {
            o.push_str(&format!(" spawn:{}:{}", a.at, a.chain));
        } else {
            o.push_str(&format!(" {},{}:{}:{}", a.rx, a.ry, a.at, a.chain));
        }
    }
    end_line(o);
}

fn profile_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    match net.profile(rx, ry) {
        None => o.push_str("profile -\n"),
        Some(p) => {
            o.push_str("profile");
            h(o, net.profiles[p].min);
            d(o, net.profiles[p].pts.len() as i64);
            end_line(o);
            for k in 0..net.profiles[p].pts.len() {
                o.push('p');
                for q in 0..26 {
                    h(o, net.profiles[p].pts[k][q]);
                }
                end_line(o);
                o.push('b');
                for q in 0..13 {
                    h(o, net.profiles[p].bares[k][q]);
                }
                end_line(o);
            }
        }
    }
}

fn level_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    o.push_str("level");
    let v = net.level(rx, ry);
    h(o, v);
    end_line(o);
    match net.reach_levels(rx, ry) {
        None => o.push_str("levels -\n"),
        Some(l) => {
            o.push_str("levels");
            let rows = net.levels[l].clone();
            level_rows(o, &rows);
        }
    }
}

fn lake_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    match net.lake_at(rx, ry) {
        Some(l) => {
            let level = net.level(rx, ry);
            end_lake_line(o, &l, level);
        }
        None => o.push_str("end-lake -\n"),
    }
    match net.river_lake_of(rx, ry) {
        Some(l) => river_lake_line(o, &l),
        None => o.push_str("river-lake -\n"),
    }
    match net.river_lakes_in(rx, ry) {
        Some(l) => river_lake_line(o, &l),
        None => o.push_str("river-lake -\n"),
    }
}

fn spawn_cmd(o: &mut String, net: &mut Rivers) {
    match net.spawn_stream() {
        None => o.push_str("stream -\n"),
        Some(s) => {
            o.push_str("stream");
            o.push_str(&format!(" {},{}", s.to.0, s.to.1));
            b(o, s.to_sea);
            opt_cell(o, s.after);
            d(o, s.at as i64);
            d(o, s.first as i64);
            h(o, s.x);
            h(o, s.y);
            h(o, s.gap);
            h(o, s.near);
            b(o, s.lake.is_some());
            cell_list(o, &s.cells);
            end_line(o);
        }
    }
    if net.spawn_levels() {
        o.push_str("stream-levels");
        let rows = net.spawn_levels_value.clone();
        level_rows(o, &rows);
    } else {
        o.push_str("stream-levels -\n");
    }
    if net.spawn_lake().is_some() {
        o.push_str("lake-level");
        let v = net.spawn_lake_level();
        h(o, v);
        end_line(o);
    } else {
        o.push_str("lake-level -\n");
    }
    match net.spawn_brook() {
        None => o.push_str("brook -\n"),
        Some(s) => {
            o.push_str("brook");
            b(o, s.lake.is_some());
            h(o, s.x);
            h(o, s.y);
            h(o, s.near);
            cell_list(o, &s.cells);
            end_line(o);
            if let Some(to) = s.to {
                o.push_str("brook-to");
                o.push_str(&format!(" {},{}", to.0, to.1));
                opt_cell(o, s.after);
                d(o, s.at as i64);
                h(o, s.floor);
                end_line(o);
            }
        }
    }
    if net.spawn_brook_levels() {
        o.push_str("brook-levels");
        let rows = net.brook_levels_value.clone();
        level_rows(o, &rows);
    } else {
        o.push_str("brook-levels -\n");
    }
}

fn data_cmd(o: &mut String, net: &mut Rivers, rx: i32, ry: i32) {
    let r = net.data(rx, ry);
    match net.regions[r].end {
        None => o.push_str("end -\n"),
        Some(e) => {
            o.push_str("end");
            o.push_str(&format!(" {}", lake_kind_name(e.kind)));
            h(o, e.radius);
            d(o, e.inflows as i64);
            end_line(o);
            match net.regions[r].lake {
                Some(l) => {
                    let level = net.regions[r].lake_level;
                    end_lake_line(o, &l, level);
                }
                None => o.push_str("end-lake -\n"),
            }
        }
    }
    o.push_str("mouths");
    for m in net.regions[r].mouths.iter() {
        h(o, m.0);
        h(o, m.1);
        o.push_str(&format!(" {}", class_name(m.2)));
    }
    end_line(o);
    o.push_str("crossings");
    for m in net.regions[r].crossings.iter() {
        o.push_str(&format!(" {},{},{}", m.0, m.1, class_name(m.2)));
    }
    end_line(o);
    match net.regions[r].river_lake {
        Some(l) => river_lake_line(o, &l),
        None => o.push_str("river-lake -\n"),
    }
    o.push_str("cells");
    d(o, net.regions[r].cells.len() as i64);
    end_line(o);
    for c in 0..net.regions[r].cells.len() {
        let pieces = net.regions[r].cells[c].pieces.len();
        o.push_str(&format!("cell {},{} {}\n", net.regions[r].cells[c].i, net.regions[r].cells[c].j, pieces));
        for n in 0..pieces {
            let p = net.regions[r].cells[c].pieces[n].clone();
            o.push_str("piece");
            opt_cell(o, p.prev);
            opt_cell(o, p.next);
            o.push_str(&format!(" {}", class_name(p.cls)));
            h(o, p.taper);
            b(o, p.road);
            d(o, p.shared as i64);
            b(o, p.sea_out);
            b(o, p.mouth);
            h(o, p.half_w);
            h(o, p.len);
            for a in p.passes.iter() {
                o.push_str(&format!(" {}:{},{},{}", a.kind, a.qx, a.qy, a.k));
            }
            match p.down_pass {
                Some(a) => o.push_str(&format!(" down={}:{},{},{}", a.kind, a.qx, a.qy, a.k)),
                None => o.push_str(" down=-"),
            }
            end_line(o);
            o.push('p');
            for v in p.pts.iter() {
                h(o, *v);
            }
            end_line(o);
            o.push('l');
            let levels = net.levels_of_piece(r, c, n);
            for v in levels.iter() {
                h(o, *v);
            }
            end_line(o);
        }
    }
}

// What the network reads of the world over the 40 x 40 lattice cells of a town region: per cell, 1 road + 2 footprint + 4 civic.
fn ground_cmd(o: &mut String, net: &mut Rivers, tx: i32, ty: i32) {
    for j in 0..40 {
        o.push('g');
        o.push(' ');
        for i in 0..40 {
            let x = tx * 40 - 20 + i;
            let y = ty * 40 - 20 + j;
            let road = if net.ground.is_road(x, y) { 1 } else { 0 };
            let foot = if net.ground.in_footprint(x, y) { 2 } else { 0 };
            let civic = if net.ground.is_civic(x, y) { 4 } else { 0 };
            o.push((48u8 + road + foot + civic) as char);
        }
        end_line(o);
    }
}

fn answer(o: &mut String, net: &mut Rivers, w: &Vec<&str>) {
    let op = w[1];
    if op == "N" {
        let x = hex_of(w[2]);
        let y = hex_of(w[3]);
        o.push_str("fields");
        h(o, net.coast.distance(x, y));
        h(o, net.drain(x, y));
        h(o, net.waves(x, y));
        h(o, net.cost_noise.noise(x, y));
        let parts = net.bare_parts(x, y);
        for q in 0..3 {
            h(o, parts[q]);
        }
        h(o, net.bare(x, y));
        end_line(o);
    } else if op == "F" {
        ground_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "L" {
        match net.spawn_lake() {
            Some(l) => {
                o.push_str("spawn-lake");
                d(o, l.rx as i64);
                d(o, l.ry as i64);
                h(o, l.x);
                h(o, l.y);
                h(o, l.r);
                end_line(o);
            }
            None => o.push_str("spawn-lake -\n"),
        }
    } else if op == "n" {
        node_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "f" {
        flow_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "r" {
        reach_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "p" {
        profile_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "v" {
        level_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "k" {
        lake_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "s" {
        spawn_cmd(o, net);
    } else if op == "d" {
        data_cmd(o, net, int_of(w[2]), int_of(w[3]));
    } else if op == "i" {
        let into = net.inflow_lines(int_of(w[2]), int_of(w[3]));
        lines_out(o, &into);
        let through = net.river_lake_lines(int_of(w[2]), int_of(w[3]));
        lines_out(o, &through);
    } else if op == "sl" {
        let lines = net.spawn_lake_lines();
        lines_out(o, &lines);
    } else if op == "q" {
        match net.river_near(hex_of(w[2]), hex_of(w[3]), hex_of(w[4])) {
            Some(hit) => hit_line(o, net, &hit),
            None => o.push_str("hit -\n"),
        }
    } else if op == "a" {
        let hits = net.river_all(hex_of(w[2]), hex_of(w[3]), hex_of(w[4]));
        o.push_str("hits");
        d(o, hits.len() as i64);
        end_line(o);
        for hit in hits.iter() {
            hit_line(o, net, hit);
        }
    } else {
        o.push_str("unknown command\n");
    }
}

// Each line of the input is "S seed name" (a new network) or "index op arguments".
fn dump() {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    let mut net: Option<Rivers> = None;
    let mut out = std::io::stdout();
    for line in text.lines() {
        if line.starts_with("S ") {
            net = Some(Rivers::new(&Seed::new(&line[2..])));
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() < 2 {
            continue;
        }
        let mut o = format!("# {}\n", w[0]);
        if let Some(n) = net.as_mut() {
            answer(&mut o, n, &w);
        }
        out.write_all(o.as_bytes()).unwrap();
    }
}

// ---- time ----

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn summary(name: &str, mut v: Vec<f64>) {
    if v.len() == 0 {
        println!("{:34} none", name);
        return;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut sum = 0.0;
    for x in v.iter() {
        sum += *x;
    }
    println!("{:34} {:6} x  mean {:8.3} ms  median {:8.3}  95% {:8.3}  worst {:8.3}", name, v.len(), sum / (v.len() as f64), v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1]);
}

fn time(seed: &str) {
    let seed = Seed::new(seed);
    // a fresh network, its first query
    let mut first = Vec::new();
    for k in 0..5 {
        let mut net = Rivers::new(&seed);
        let t = Instant::now();
        let hit = net.river_near((k as f64) * 16000.0 + 100.0, 100.0, 0.0);
        std::hint::black_box(&hit);
        first.push(ms(t));
    }
    summary("first query of a new network", first);

    // fresh regions of a warm network, walking east: what a new column of regions costs
    let mut net = Rivers::new(&seed);
    let t = Instant::now();
    for ry in -1..2 {
        for rx in -1..2 {
            net.data(rx, ry);
        }
    }
    println!("the 3 x 3 regions round the spawn  {:8.1} ms in all", ms(t));
    let mut cold = Vec::new();
    for rx in 2..14 {
        for ry in -1..2 {
            let t = Instant::now();
            net.data(rx, ry);
            cold.push(ms(t));
        }
    }
    summary("a fresh region next to warm ones", cold);

    // cached queries, over the warm 3 x 3
    let mut near = 0;
    let mut state: u32 = 2463534242;
    let mut points: Vec<(f64, f64)> = Vec::new();
    for _ in 0..200000 {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let x = ((state % 24000) as f64) - 8000.0;
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        points.push((x, ((state % 24000) as f64) - 8000.0));
    }
    let t = Instant::now();
    for p in points.iter() {
        if net.river_at(p.0, p.1).is_some() {
            near += 1;
        }
    }
    println!("cached river_at                    {:8.3} us each ({} points, {} in a valley)", ms(t) * 1000.0 / (points.len() as f64), points.len(), near);

    let mut net = Rivers::new(&seed);
    for ry in -4..4 {
        for rx in -4..4 {
            net.data(rx, ry);
        }
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if line.starts_with("VmRSS") {
                println!("memory with 8 x 8 regions warm ({} trees, {} reaches): {}", net.trees.len(), net.reaches.len(), line[6..].trim());
            }
        }
    }

    // the single steps of a warm-up cut into pieces: everything a step reads is made first (by the steps before it, over a wider window),
    // so the worst time of a kind is the largest piece a frame would have to take whole
    let mut net = Rivers::new(&seed);
    let t = Instant::now();
    let lake = net.spawn_lake();
    println!("step: the spawn lake               {:8.3} ms (once per seed)", ms(t));
    std::hint::black_box(&lake);
    let t = Instant::now();
    let s = net.spawn_stream();
    println!("step: the spawn stream             {:8.3} ms (once per seed, cold)", ms(t));
    std::hint::black_box(&s);
    let t = Instant::now();
    let s = net.spawn_brook();
    println!("step: the spawn brook              {:8.3} ms (once per seed)", ms(t));
    std::hint::black_box(&s);
    // what the network reads of the world, per town region of 38,400 units: the road cells, then the civic plan of its town
    let mut fresh = Rivers::new(&seed);
    let mut roads = Vec::new();
    let mut civic = Vec::new();
    for ty in -5..5 {
        for tx in -5..5 {
            let t = Instant::now();
            std::hint::black_box(&fresh.ground.is_road(tx * 40, ty * 40));
            roads.push(ms(t));
            if fresh.ground.town(tx, ty).ok {
                let t = Instant::now();
                std::hint::black_box(&fresh.ground.civic_of(tx, ty).lots.len());
                civic.push(ms(t));
            }
        }
    }
    summary("step: the roads of a town region", roads);
    summary("step: the civic plan of a town", civic);
    // the coast distance keeps a grid of tiles; near the shore the first ask of a tile is dear
    let mut coast = Vec::new();
    for k in 0..200 {
        let x = -115000.0 + (((k % 10) as f64) - 2.0) * 3000.0;
        let y = ((k / 10) as f64) * 3000.0;
        let t = Instant::now();
        std::hint::black_box(&fresh.coast.distance(x, y));
        coast.push(ms(t));
    }
    summary("step: the coast near the shore", coast);
    // the regions whose pieces are asked for: core x core; each ring of steps below reaches further
    let core = (4, 8);
    let around = |out: i32| -> Vec<(i32, i32)> {
        let mut v = Vec::new();
        for ry in (core.0 - out)..(core.1 + out) {
            for rx in (core.0 - out)..(core.1 + out) {
                v.push((rx, ry));
            }
        }
        v
    };
    let mut v = Vec::new();
    for r in around(25) {
        let t = Instant::now();
        net.node(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: a node", v);
    // a flow's conflict rule asks for paths up to 3 regions from its node, so the searches reach that much further than the flows
    let mut v = Vec::new();
    for r in around(24) {
        let n = net.node(r.0, r.1);
        if !n.lost && !n.sea {
            let t = Instant::now();
            net.tree(n.i, n.j, r.0, r.1, None);
            v.push(ms(t));
        }
    }
    summary("step: a node's path search", v);
    let mut v = Vec::new();
    for r in around(21) {
        let t = Instant::now();
        net.flow(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: flow of a node", v);
    let mut v = Vec::new();
    for depth in 0..9 {
        for r in around(20 - depth) {
            let t = Instant::now();
            net.chain(r.0, r.1, depth);
            v.push(ms(t));
        }
    }
    summary("step: a node's chain, one depth", v);
    let mut v = Vec::new();
    for r in around(12) {
        let t = Instant::now();
        net.reach(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: reach of a region", v);
    let mut v = Vec::new();
    for r in around(11) {
        let t = Instant::now();
        net.profile(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: profile of a reach", v);
    let mut v = Vec::new();
    for depth in 0..9 {
        for r in around(11 - depth) {
            let t = Instant::now();
            net.level_to(r.0, r.1, depth);
            v.push(ms(t));
        }
    }
    summary("step: a node's level, one depth", v);
    let mut v = Vec::new();
    for r in around(3) {
        let t = Instant::now();
        net.reach_levels(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: levels along a reach", v);
    let mut v = Vec::new();
    for r in around(3) {
        let t = Instant::now();
        net.river_lake_of(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: the lake a reach would hold", v);
    let mut v = Vec::new();
    for r in around(0) {
        let t = Instant::now();
        net.data(r.0, r.1);
        v.push(ms(t));
    }
    summary("step: pieces of a region", v);
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if line.starts_with("VmRSS") {
                println!("memory held after all this ({} trees, {} reaches): {}", net.trees.len(), net.reaches.len(), line[6..].trim());
            }
        }
    }
}

// ---- fit ----

fn shares(name: &str, mut v: Vec<f64>) {
    if v.len() == 0 {
        println!("{:28} no samples", name);
        return;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    let below = v.iter().filter(|d| **d < -5.0).count();
    let deep = v.iter().filter(|d| **d > 100.0).count();
    println!("{:28} {:6} points: land less water level p5 {:6.0}  median {:6.0}  p95 {:6.0};  land under the water {:4.1} %, more than 100 above it {:4.1} %", name, n, v[n / 20], v[n / 2], v[n * 19 / 20], 100.0 * (below as f64) / (n as f64), 100.0 * (deep as f64) / (n as f64));
}

// How our ground (terrain.rs, as the chunks have it) stands against the network's water levels, at points of the centrelines. What a world
// with rivers would have to move.
fn fit(seed: &str, isle: bool) {
    let mut seed = Seed::new(seed);
    if isle {
        seed.island = worldgen::island::DEFAULT_RADIUS;
        seed.relief = true;
    }
    let mut net = Rivers::new(&seed);
    let mut cache = Cache::new();
    let mut all = Vec::new();
    let mut near = Vec::new();
    let mut levels = Vec::new();
    let far = if isle { 14 } else { 5 };
    for ry in -far..far {
        for rx in -far..far {
            let r = net.data(rx, ry);
            for c in 0..net.regions[r].cells.len() {
                for n in 0..net.regions[r].cells[c].pieces.len() {
                    if net.regions[r].cells[c].pieces[n].cls < BROOK || net.regions[r].cells[c].pieces[n].pts.len() < 14 {
                        continue;
                    }
                    let x = net.regions[r].cells[c].pieces[n].pts[12];
                    let y = net.regions[r].cells[c].pieces[n].pts[13];
                    if isle && !worldgen::island::on_land(&seed, x, y, 0.0) {
                        continue;
                    }
                    let level = net.levels_of_piece(r, c, n)[6];
                    let ground = ground_height(&seed, &mut cache, x, y);
                    all.push(ground - level);
                    levels.push(level);
                    if (x * x + y * y).sqrt() < 9000.0 {
                        near.push(ground - level);
                    }
                }
            }
        }
    }
    shares("all water, 80 km square", all);
    shares("within 9,000 of the spawn", near);
    levels.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if levels.len() > 0 {
        println!("water levels: lowest {:.0}, median {:.0}, highest {:.0} game units", levels[0], levels[levels.len() / 2], levels[levels.len() - 1]);
    }
}

// ---- map ----

struct Picture {
    w: usize,
    h: usize,
    px: Vec<u8>, // RGB
    x0: f64,
    y0: f64,
    scale: f64, // world units per pixel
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

fn map(seed: &str, path: &str, half: f64) {
    let size = 1600usize;
    let mut net = Rivers::new(&Seed::new(seed));
    let mut pic = Picture { w: size, h: size, px: vec![0u8; size * size * 3], x0: -half, y0: -half, scale: 2.0 * half / (size as f64) };
    // the ground: green, and blue in the sea
    for y in 0..size {
        for x in 0..size {
            let wx = pic.x0 + ((x as f64) + 0.5) * pic.scale;
            let wy = pic.y0 + ((y as f64) + 0.5) * pic.scale;
            let coast = net.coast.distance(wx, wy);
            let c = if coast < 0.0 {
                [40u8, 72, 120]
            } else {
                let h = net.bare(wx, wy);
                let t = if h > 600.0 { 1.0 } else { h / 600.0 };
                [(150.0 + 70.0 * t) as u8, (170.0 + 45.0 * t) as u8, (130.0 + 55.0 * t) as u8]
            };
            pic.put(x as i64, y as i64, c);
        }
    }
    let lo = ((-half) / REGION).floor() as i32;
    let hi = (half / REGION).floor() as i32;
    let i0 = (-half / OMT).floor() as i32;
    let i1 = (half / OMT).ceil() as i32;
    // towns and roads
    for j in i0..i1 {
        for i in i0..i1 {
            if net.ground.in_footprint(i, j) {
                let tx = worldgen::roads::region_of(i);
                let ty = worldgen::roads::region_of(j);
                let c = if net.river_town(tx, ty) { [214u8, 190, 170] } else { [196u8, 160, 150] };
                pic.line(((i as f64) - 0.45) * OMT, (j as f64) * OMT, ((i as f64) + 0.45) * OMT, (j as f64) * OMT, OMT, 1.0, c);
            }
        }
    }
    for j in i0..i1 {
        for i in i0..i1 {
            if !net.ground.is_road(i, j) {
                continue;
            }
            let x = (i as f64) * OMT;
            let y = (j as f64) * OMT;
            if net.ground.is_road(i + 1, j) {
                pic.line(x, y, x + OMT, y, 240.0, 1.0, [90, 90, 90]);
            }
            if net.ground.is_road(i, j + 1) {
                pic.line(x, y, x, y + OMT, 240.0, 1.0, [90, 90, 90]);
            }
        }
    }
    // the network: dry valleys, then water, the smaller classes first
    let colours: [[u8; 3]; 5] = [[176, 148, 110], [120, 190, 235], [60, 150, 225], [25, 95, 205], [10, 45, 140]];
    let least: [f64; 5] = [1.0, 1.0, 2.0, 3.5, 5.0];
    let mut length = [0.0f64; 5];
    let mut lakes = [0; 2];
    let mut crossings = 0;
    for pass in 0..5u8 {
        for ry in lo..(hi + 1) {
            for rx in lo..(hi + 1) {
                let r = net.data(rx, ry);
                for c in 0..net.regions[r].cells.len() {
                    for n in 0..net.regions[r].cells[c].pieces.len() {
                        let p = &net.regions[r].cells[c].pieces[n];
                        if p.cls != pass {
                            continue;
                        }
                        let mut q = 2;
                        while q < p.pts.len() {
                            pic.line(p.pts[q - 2], p.pts[q - 1], p.pts[q], p.pts[q + 1], WIDTH[p.cls as usize], least[p.cls as usize], colours[p.cls as usize]);
                            q += 2;
                        }
                        length[p.cls as usize] += p.len;
                    }
                }
                if pass == 0 {
                    crossings += net.regions[r].crossings.len();
                }
            }
        }
    }
    // lakes: the water reaches about the shore radius
    for ry in lo..(hi + 1) {
        for rx in lo..(hi + 1) {
            let r = net.data(rx, ry);
            if let Some(l) = net.regions[r].lake {
                pic.disc(l.x, l.y, l.shore, [30, 110, 190]);
                lakes[0] += 1;
            }
            if let Some(l) = net.regions[r].river_lake {
                pic.disc(l.x, l.y, l.shore, [45, 135, 205]);
                lakes[1] += 1;
            }
        }
    }
    if let Some(l) = net.spawn_lake() {
        pic.disc(l.x, l.y, l.r * 0.8, [30, 110, 190]);
    }
    // the spawn, and a scale bar of 10,000 units
    pic.disc(0.0, 0.0, 5.0 * pic.scale, [220, 40, 40]);
    let y = half - 30.0 * pic.scale;
    pic.line(-half + 2000.0, y, -half + 12000.0, y, 4.0 * pic.scale, 4.0, [0, 0, 0]);
    std::fs::write(path, png(&pic)).unwrap();
    println!("{}: {} x {} pixels, {:.0} world units a pixel, x and y from {:.0} to {:.0}; north is up (y grows down)", path, size, size, pic.scale, -half, half);
    for c in 0..5 {
        println!("  {:7} {:8.0} units of centreline, valley half width {:.0}", class_name(c as u8), length[c], VALLEY_HALF[c]);
    }
    println!("  {} tree-end lakes, {} lakes on rivers, {} road crossings, regions {}..{}", lakes[0], lakes[1], crossings, lo, hi);
}

// The rivers of the island of a seed, from its own ground (worldgen::islerivers).
fn isle(seed: &str, path: &str) {
    let mut seed = Seed::new(seed);
    seed.island = worldgen::island::DEFAULT_RADIUS;
    seed.relief = true;
    seed.civic = true;
    let mut cache = Cache::new();
    let t0 = Instant::now();
    let g = worldgen::islerivers::drain(&seed, &mut cache);
    let took = t0.elapsed().as_secs_f64();
    let mut pic = Picture { w: 2 * g.n, h: 2 * g.n, px: vec![0u8; g.n * g.n * 12], x0: 0.0, y0: 0.0, scale: 0.5 };
    for k in 0..(g.n * g.n) {
        let c = if g.h[k] < 0.0 || g.flag[k] & 4 != 0 {
            [40u8, 72, 120]
        } else {
            let t = (g.h[k] as f64 / 4500.0).min(1.0);
            let dry = if g.flag[k] & 1 != 0 { 40.0 } else { 0.0 };
            [(120.0 + 110.0 * t + dry) as u8, (160.0 + 60.0 * t - dry) as u8, (100.0 + 100.0 * t) as u8]
        };
        for q in 0..4 {
            pic.put((2 * (k % g.n) + q % 2) as i64, (2 * (k / g.n) + q / 2) as i64, c);
        }
    }
    let lev = worldgen::islerivers::levels(&g);
    let mut cuts: Vec<f64> = Vec::new();
    let mut mouths = 0;
    let mut low = 0;
    let mut length = [0.0f64; 3];
    for q in 0..g.order.len() {
        let k = g.order[q] as usize;
        let d = g.down[k] as usize;
        let km2 = (g.rain[k] as f64) * 0.0009;
        if lev[k] > 1.0e8 {
            continue;
        }
        let c = if km2 < 6.0 { 0 } else if km2 < 15.0 { 1 } else { 2 };
        let a = ((k % g.n) as f64 + 0.5, (k / g.n) as f64 + 0.5);
        let b = ((d % g.n) as f64 + 0.5, (d / g.n) as f64 + 0.5);
        pic.line(a.0, a.1, b.0, b.1, 0.0, [2.0, 3.0, 5.0][c], [[60, 150, 225], [25, 95, 205], [10, 45, 140]][c]);
        length[c] += ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt() * 0.03;
        if g.flag[k] & 4 == 0 {
            cuts.push((g.h[k] - lev[k]) as f64);
            if lev[k] <= -1.5 {
                low += 1;
            }
        }
        if g.h[d] < 0.0 {
            mouths += 1;
        }
    }
    std::fs::write(path, png(&pic)).unwrap();
    println!("{} x {} cells, {} land, {:.2} s; {} mouths; km: streams {:.1}, rivers {:.1}, wide {:.1}", g.n, g.n, g.order.len(), took, mouths, length[0], length[1], length[2]);
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let m = cuts.len();
    println!("land less water level: p5 {:.0}, median {:.0}, p75 {:.0}, p90 {:.0}, p98 {:.0}, highest {:.0}; {:.0} % at the height of the sea", cuts[m / 20], cuts[m / 2], cuts[m * 3 / 4], cuts[m * 9 / 10], cuts[m * 49 / 50], cuts[m - 1], 100.0 * (low as f64) / (m as f64));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = if args.len() > 1 { args[1].as_str() } else { "" };
    if mode == "dump" {
        dump();
    } else if mode == "time" {
        time(if args.len() > 2 { args[2].as_str() } else { "dead-signal" });
    } else if mode == "fit" {
        fit(if args.len() > 2 { args[2].as_str() } else { "dead-signal" }, args.len() > 3 && args[3] == "island");
    } else if mode == "isle" && args.len() > 3 {
        isle(args[2].as_str(), args[3].as_str());
    } else if mode == "map" && args.len() > 3 {
        map(args[2].as_str(), args[3].as_str(), if args.len() > 4 { args[4].parse::<f64>().unwrap() } else { 64000.0 });
    } else {
        eprintln!("usage: rivercheck dump | time [seed] | fit [seed [island]] | map seed out.png [half]");
        std::process::exit(2);
    }
}
