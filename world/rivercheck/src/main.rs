// rivercheck: the check, the timings and the map of worldgen::rivers, the port of the game's river network.
//
//   rivercheck dump < cases.txt > out.txt     answers the commands of tools/golden/rivers.mjs, which compares every value with the
//                                             original JavaScript (tools/check-rivers.sh runs both)
//   rivercheck time [seed]                    the cost of a fresh network, of fresh regions, of cached queries and of single steps
//   rivercheck map seed out.png [half]        a map of the network round the spawn (half: half the side in world units, default 64000)
//   rivercheck fit [seed [island]]            how our ground, or the island's, stands against the water levels of the network
//   rivercheck isle seed out.png              a map of an island's own rivers (worldgen::islerivers) with their widths
//   rivercheck roll seed                      how flat the island's ground is and what flattens it, without and with the rolling land
//   rivercheck shores seed ...                 the lakes and rivers on the ground of the game: borders, roads, lots, shores
//   rivercheck slopes seed ...                how steep the rivers are, and the list of their falls (FANG_FLOW=0: without them)
//   rivercheck places seed                     where the lakes and rivers nearest to the start are
//   rivercheck bridges seed                    where roads cross the rivers
//   rivercheck over seed ...                  the ground of the game over the land the water is laid on; the airfield nearest the start
//   rivercheck land seed out [half]           shaded maps out-before.png and out-after.png: the land, its lakes and where the rivers go
//   rivercheck height seed x,y ...            the ground there in game units, without and with the rolling land
//   rivercheck islecheck [seed ...]           checks those rivers on six seeds, or the named ones (tools/check-islerivers.sh)

use std::io::{Read, Write};
use std::time::Instant;

use worldgen::basins::{self, Basins};
use worldgen::hash::Seed;
use worldgen::islerivers::{self, IsleRivers, Seg};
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

// The island of a seed as the game has it with rivers.
fn island_seed(seed: &str) -> Seed {
    let mut seed = Seed::new(seed);
    seed.island = worldgen::island::DEFAULT_RADIUS;
    seed.relief = true;
    seed.rivers = true;
    seed
}

// A picture of the island's rivers (worldgen::islerivers): the courses with their widths, the ground, the lakes and the dry ground.
fn isle(seed: &str, path: &str) {
    let seed = island_seed(seed);
    let t0 = Instant::now();
    let net = IsleRivers::build(&seed, false, true);
    let took = t0.elapsed().as_secs_f64();
    let size = 1600usize;
    let half = seed.island as f64 + 5000.0;
    let mut pic = Picture { w: size, h: size, px: vec![0u8; size * size * 3], x0: -half, y0: -half, scale: 2.0 * half / (size as f64) };
    for y in 0..size {
        for x in 0..size {
            let wx = pic.x0 + ((x as f64) + 0.5) * pic.scale;
            let wy = pic.y0 + ((y as f64) + 0.5) * pic.scale;
            let h = net.land(&seed, wx, wy);
            let mut dry = 0.0;
            for i in 0..net.dry.len() {
                if net.dry[i].distance(wx, wy) < 0.0 {
                    dry = 40.0;
                }
            }
            let c = if h < 0.0 || net.lake_at(wx, wy) != islerivers::NONE {
                [40u8, 72, 120]
            } else {
                let t = (h / 4500.0).min(1.0);
                [(120.0 + 110.0 * t + dry) as u8, (160.0 + 60.0 * t - dry) as u8, (100.0 + 100.0 * t) as u8]
            };
            pic.put(x as i64, y as i64, c);
        }
    }
    let colours: [[u8; 3]; 3] = [[60, 150, 225], [25, 95, 205], [10, 45, 140]];
    for k in 0..net.segs.len() {
        let s = net.segs[k];
        let c = colours[islerivers::class_of((s.ha + s.hb) * 0.5) as usize];
        pic.line(s.a[0], s.a[1], s.b[0], s.b[1], s.ha + s.hb, 2.0, c);
    }
    std::fs::write(path, png(&pic)).unwrap();
    println!("{}: {} x {} pixels, {:.0} units a pixel, {} segments, {:.2} s; dry ground is reddish, the start in the middle", path, size, size, pic.scale, net.segs.len(), took);
}

// ---- islecheck ----

struct Report {
    bad: u32,
}

impl Report {
    fn say(&mut self, ok: bool, what: &str, detail: String) {
        if !ok {
            self.bad += 1;
        }
        println!("{} {}: {}", if ok { "PASS" } else { "FAIL" }, what, detail);
    }
}

fn len2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt()
}

// The distance from p to the segment a..b.
fn off_line(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let l2 = vx * vx + vy * vy;
    let mut t = 0.0;
    if l2 != 0.0 {
        t = (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / l2).max(0.0).min(1.0);
    }
    len2(p, [a[0] + t * vx, a[1] + t * vy])
}

const STRAIGHT_OFF: f64 = 50.0; // a run is straight while no point of it is farther than this from its chord (1.5 m)
const STRAIGHT_MOST: f64 = 3000.0;

// The longest straight run of course downstream of a segment, outside lakes.
fn straight_from(segs: &Vec<Seg>, first: usize) -> f64 {
    let a = segs[first].a;
    let mut pts: Vec<[f64; 2]> = Vec::new();
    let mut run = 0.0;
    let mut longest = 0.0;
    let mut k = first;
    loop {
        let s = segs[k];
        if s.lake {
            break;
        }
        pts.push(s.b);
        run += len2(s.a, s.b);
        let mut straight = true;
        for i in 0..pts.len() {
            straight = straight && off_line(pts[i], a, s.b) <= STRAIGHT_OFF;
        }
        if !straight {
            break;
        }
        longest = run;
        if s.down == islerivers::NONE {
            break;
        }
        k = s.down as usize;
    }
    longest
}

// The network of one seed, checked. The text is the same from every compiler but for the lines that begin with "time".
fn islecheck_seed(name: &str, flow: bool, r: &mut Report) {
    let mut seed = island_seed(name);
    seed.flow = flow;
    let t0 = Instant::now();
    let net = IsleRivers::build(&seed, false, true);
    let took = t0.elapsed().as_secs_f64();
    let n = net.segs.len();
    println!("== {}{}: {} segments, {} lakes, {} pieces of dry ground", name, if flow { " with falls" } else { "" }, n, net.lakes.len(), net.dry.len());
    println!("time {}: {:.2} s", name, took);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut km = [0.0f64; 3];
    let mut mouths = 0;
    let mut fed = vec![false; n]; // something leads into it
    let (mut rises, mut ends, mut narrows, mut breaks) = (0, 0, 0, 0);
    let (mut shortest, mut longest) = (1.0e9f64, 0.0f64);
    let (mut rapids, mut steepest) = (0, 0.0f64);
    for k in 0..n {
        let s = net.segs[k];
        let v = [s.a[0], s.a[1], s.b[0], s.b[1], s.ha, s.hb, s.la, s.lb];
        for i in 0..8 {
            hash = (hash ^ v[i].to_bits()).wrapping_mul(0x100_0000_01b3);
        }
        hash = (hash ^ (s.down as u64)).wrapping_mul(0x100_0000_01b3);
        if s.lip > 0.0 {
            for v in [s.lip, s.lc, s.ld] {
                hash = (hash ^ v.to_bits()).wrapping_mul(0x100_0000_01b3);
            }
        }
        let l = len2(s.a, s.b);
        shortest = shortest.min(l);
        longest = longest.max(l);
        km[islerivers::class_of((s.ha + s.hb) * 0.5) as usize] += l * 0.03 / 1000.0;
        if s.lb > s.la {
            rises += 1;
        }
        if s.hb < s.ha {
            narrows += 1;
        }
        if s.la - s.lb > islerivers::STEEPEST * l + 1.0e-9 {
            rapids += 1;
        }
        steepest = steepest.max((s.la - s.lb) / l.max(1.0));
        if s.down == islerivers::NONE {
            if net.land(&seed, s.b[0], s.b[1]) < 0.0 {
                mouths += 1;
            } else if net.lake_at(s.b[0], s.b[1]) == islerivers::NONE {
                ends += 1;
            }
        } else {
            let d = net.segs[s.down as usize];
            fed[s.down as usize] = true;
            if d.a[0] != s.b[0] || d.a[1] != s.b[1] || d.la != s.lb || d.ha != s.hb {
                breaks += 1;
            }
        }
    }
    // the levels against the land: at the points of the course outside the lakes, across the whole width
    let mut cuts: Vec<f64> = Vec::new();
    let (mut deep, mut above, mut low) = (0, 0, 0);
    let mut highest = 0.0f64;
    for k in 0..n {
        let s = net.segs[k];
        let l = len2(s.a, s.b).max(1.0);
        let (nx, ny) = (-(s.b[1] - s.a[1]) / l, (s.b[0] - s.a[0]) / l);
        for e in 0..3 {
            let f = (e as f64) * 0.5;
            let p = [s.a[0] + (s.b[0] - s.a[0]) * f, s.a[1] + (s.b[1] - s.a[1]) * f];
            let level = s.level(f);
            let half = s.ha + (s.hb - s.ha) * f;
            for side in 0..3 {
                let off = ((side as f64) - 1.0) * half;
                let h = net.land(&seed, p[0] + nx * off, p[1] + ny * off);
                // in the sea there is no bank
                if h >= 0.0 && level > h + islerivers::LEVEE && level > islerivers::WATER && net.lake_at(p[0] + nx * off, p[1] + ny * off) == islerivers::NONE {
                    above += 1;
                    highest = highest.max(level - h);
                }
            }
        }
        // every point once: the start of each segment, and the end of one that ends at a lake
        for e in 0..2 {
            let p = if e == 0 { s.a } else { s.b };
            let h = net.land(&seed, p[0], p[1]);
            if (e == 1 && s.down != islerivers::NONE) || h < 0.0 || net.lake_at(p[0], p[1]) != islerivers::NONE {
                continue;
            }
            let level = if e == 0 { s.la } else { s.lb };
            cuts.push(h - level);
            if h - level > islerivers::DEEPEST + 1.0e-6 {
                deep += 1;
            }
            if level <= islerivers::WATER {
                low += 1;
            }
        }
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let m = cuts.len().max(1);
    let (p50, p98, max) = if cuts.len() > 0 { (cuts[m / 2], cuts[m * 49 / 50], cuts[m - 1]) } else { (0.0, 0.0, 0.0) };
    // the dry ground, every 50 units along both edges and the middle
    let mut wet = 0;
    let mut nearest = 1.0e9f64;
    for k in 0..n {
        let s = net.segs[k];
        let pieces = (len2(s.a, s.b) / 50.0).ceil().max(1.0) as usize;
        for q in 0..(pieces + 1) {
            let f = (q as f64) / (pieces as f64);
            let p = [s.a[0] + (s.b[0] - s.a[0]) * f, s.a[1] + (s.b[1] - s.a[1]) * f];
            for i in 0..net.dry.len() {
                let d = net.dry[i].distance(p[0], p[1]) - (s.ha + (s.hb - s.ha) * f);
                nearest = nearest.min(d);
                if d < 0.0 {
                    wet += 1;
                }
            }
        }
    }
    // crossings, every pair
    let mut crossed = 0;
    for k in 0..n {
        let s = net.segs[k];
        for j in (k + 1)..n {
            let o = net.segs[j];
            if (s.a[0] - o.a[0]).abs() < 2000.0 && (s.a[1] - o.a[1]).abs() < 2000.0 && islerivers::crosses(s.a, s.b, o.a, o.b) {
                crossed += 1;
            }
        }
    }
    let mut straight = 0.0f64;
    for k in 0..n {
        straight = straight.max(straight_from(&net.segs, k));
    }
    // `at` against a search of everything `near` gives, at points on and beside the courses, and chunks of the index against a full search
    let (mut differ, mut missed, mut jumps) = (0, 0, 0);
    let mut list = Vec::new();
    let mut k = 0;
    while k < n {
        let s = net.segs[k];
        for q in 0..5 {
            let off = [0.0, 90.0, -350.0, 900.0, -1700.0][q];
            let l = len2(s.a, s.b).max(1.0);
            let p = [s.a[0] - (s.b[1] - s.a[1]) / l * off, s.a[1] + (s.b[0] - s.a[0]) / l * off];
            let cx = (p[0] / islerivers::CELL).floor() as i32;
            let cy = (p[1] / islerivers::CELL).floor() as i32;
            net.near(cx, cy, islerivers::VALLEY, &mut list);
            let mut best = islerivers::VALLEY;
            let mut found = false;
            for i in 0..list.len() {
                let o = net.segs[list[i] as usize];
                let vx = o.b[0] - o.a[0];
                let vy = o.b[1] - o.a[1];
                let t = (((p[0] - o.a[0]) * vx + (p[1] - o.a[1]) * vy) / (vx * vx + vy * vy).max(1.0e-9)).max(0.0).min(1.0);
                let d = len2(p, [o.a[0] + t * vx, o.a[1] + t * vy]) - (o.ha + (o.hb - o.ha) * t);
                if d <= best {
                    best = d;
                    found = true;
                }
            }
            match net.at(p[0], p[1]) {
                Some(h) => {
                    if !found || (h.dist - h.half - best).abs() > 1.0e-6 {
                        differ += 1;
                    }
                }
                None => {
                    if found {
                        differ += 1;
                    }
                }
            }
        }
        // the level along the course and over the joint: no jumps on the centreline
        match net.at(s.b[0], s.b[1]) {
            Some(h) => {
                if (h.level - s.lb).abs() > 1.0 && h.dist < 1.0 && s.down != islerivers::NONE {
                    jumps += 1;
                }
            }
            None => jumps += 1,
        }
        // every segment within reach of its own chunk is in that chunk's list
        let cx = (s.a[0] / islerivers::CELL).floor() as i32 + (k % 3) as i32 - 1;
        let cy = (s.a[1] / islerivers::CELL).floor() as i32 + (k / 3 % 3) as i32 - 1;
        let reach = if k % 2 == 0 { islerivers::VALLEY } else { 2600.0 };
        net.near(cx, cy, reach, &mut list);
        let (x0, y0) = (cx as f64 * islerivers::CELL, cy as f64 * islerivers::CELL);
        for j in 0..n {
            let o = net.segs[j];
            let half = o.ha.min(o.hb);
            let mut inside = false;
            for q in 0..9 {
                let f = (q as f64) / 8.0;
                let p = [o.a[0] + (o.b[0] - o.a[0]) * f, o.a[1] + (o.b[1] - o.a[1]) * f];
                let dx = (x0 - p[0]).max(p[0] - x0 - islerivers::CELL).max(0.0);
                let dy = (y0 - p[1]).max(p[1] - y0 - islerivers::CELL).max(0.0);
                inside = inside || (dx * dx + dy * dy).sqrt() <= half + reach;
            }
            if inside && !list.contains(&(j as u32)) {
                missed += 1;
            }
        }
        k += 7;
    }
    let total = km[0] + km[1] + km[2];
    let mut sources = 0;
    for k in 0..n {
        if !fed[k] {
            sources += 1;
        }
    }
    println!("     km: streams {:.1}, rivers {:.1}, wide {:.1}, together {:.1}; {} sources, {} mouths; segment lengths {:.0} to {:.0}", km[0], km[1], km[2], total, sources, mouths, shortest, longest);
    println!("     cut under the land: median {:.0}, p98 {:.0}, highest {:.0}; {:.0} % at the height of the sea", p50, p98, max, 100.0 * (low as f64) / (m as f64));
    println!("     steeper than 0.35: {} segments, steepest {:.2}; nearest dry ground to water {:.0}; hash {:016x}", rapids, steepest, nearest, hash);
    r.say(rises == 0, "levels never rise downstream", format!("{} segments rise", rises));
    r.say(deep == 0, "cut at most DEEPEST outside lakes", format!("{} points deeper", deep));
    r.say(above == 0, "land at the banks not below the water by more than LEVEE", format!("{} places, the worst by {:.0}", above, highest));
    r.say(ends == 0, "ends only at sea, lake or junction", format!("{} ends on dry land", ends));
    r.say(breaks == 0, "segments join exactly", format!("{} joints differ", breaks));
    r.say(crossed == 0, "no crossings", format!("{} crossings", crossed));
    r.say(wet == 0, "off dry ground", format!("{} samples in it", wet));
    r.say(narrows == 0, "widths never shrink downstream", format!("{} segments narrow", narrows));
    r.say(differ == 0 && jumps == 0, "at agrees with near", format!("{} points differ, {} joints jump", differ, jumps));
    r.say(missed == 0, "near misses nothing", format!("{} segments missed", missed));
    r.say(straight <= STRAIGHT_MOST, "no long straight run", format!("longest {:.0} within {:.0} of its chord", straight, STRAIGHT_OFF));
    r.say(total >= 50.0 && total <= 200.0, "length 50 to 200 km", format!("{:.1} km", total));
    r.say(mouths >= 10, "at least 10 mouths", format!("{}", mouths));
    // generous: the Rattle dev build is several times slower, and other work runs on the machine
    r.say(took < 30.0, "time", "under 30 s".to_string());
}

fn islecheck(seeds: &[String]) {
    let mut r = Report { bad: 0 };
    let usual = ["dead-signal", "ashfall", "mirelands", "hollow-creek", "northwind", "salt-and-iron"];
    if seeds.len() == 0 {
        for i in 0..usual.len() {
            islecheck_seed(usual[i], false, &mut r);
            islecheck_seed(usual[i], true, &mut r);
        }
    } else {
        for i in 0..seeds.len() {
            islecheck_seed(seeds[i].as_str(), false, &mut r);
            islecheck_seed(seeds[i].as_str(), true, &mut r);
        }
    }
    if r.bad == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", r.bad);
        std::process::exit(1);
    }
}

// ---- roll: how flat the ground is ----

fn quantiles(name: &str, v: &mut Vec<f64>, k: f64, unit: &str) {
    if v.len() == 0 {
        println!("{:<44} none", name);
        return;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |f: f64| v[((v.len() - 1) as f64 * f) as usize] * k;
    println!("{:<44} 10% {:6.1}  25% {:6.1}  50% {:6.1}  75% {:6.1}  90% {:6.1}  99% {:6.1} {}", name, q(0.1), q(0.25), q(0.5), q(0.75), q(0.9), q(0.99), unit);
}

// The land with the rivers' lakes, or as it is without them, with the lakes `lakes`.
fn land_of(seed: &Seed, lakes: &Vec<[f64; 3]>, x: f64, y: f64) -> f64 {
    if seed.rivers {
        basins::land(seed, x, y)
    } else {
        islerivers::height_at(seed, x, y, islerivers::lake_distance(lakes, x, y))
    }
}

fn old_lakes(seed: &Seed) -> Vec<[f64; 3]> {
    if seed.rivers {
        return Vec::new();
    }
    let mut cache = Cache::new();
    cache.towns.organic = true;
    islerivers::island_lakes(seed, &mut cache)
}

// The highest less the lowest ground in the square of half side w, on 7 x 7 points: what one sees standing in the middle.
fn relief_round(seed: &Seed, lakes: &Vec<[f64; 3]>, x: f64, y: f64, w: f64) -> f64 {
    let (mut lo, mut hi) = (1.0e9f64, -1.0e9f64);
    for j in -3..4 {
        for i in -3..4 {
            let h = land_of(seed, lakes, x + (i as f64) * w / 3.0, y + (j as f64) * w / 3.0).max(0.0);
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    hi - lo
}

// One shaded map of the island, or of the square of half side `half` round the start.
fn shaded(seed: &Seed, path: &str, half: f64) {
    let net = if seed.rivers { Some(IsleRivers::build(seed, true, true)) } else { None };
    let lakes = old_lakes(seed);
    let b = Basins::build(seed, true, true); // for the roads
    let size = 1500usize;
    let mut pic = Picture { w: size, h: size, px: vec![0u8; size * size * 3], x0: -half, y0: -half, scale: 2.0 * half / (size as f64) };
    let at = |x: f64, y: f64| land_of(seed, &lakes, x, y);
    let mut row: Vec<f64> = (0..size + 1).map(|i| at(pic.x0 + (i as f64) * pic.scale, pic.y0)).collect();
    for y in 0..size {
        let next: Vec<f64> = (0..size + 1).map(|i| at(pic.x0 + (i as f64) * pic.scale, pic.y0 + ((y + 1) as f64) * pic.scale)).collect();
        for x in 0..size {
            let (wx, wy) = (pic.x0 + (x as f64) * pic.scale, pic.y0 + (y as f64) * pic.scale);
            let h = row[x];
            let wet = match &net {
                Some(n) => n.lake_at(wx, wy) != islerivers::NONE,
                None => islerivers::in_lake(&lakes, wx, wy),
            };
            let c = if h < 0.0 {
                [38u8, 66, 108]
            } else if wet {
                [48, 110, 190]
            } else {
                // the light from the north west, the heights 4 times as tall
                let gx = 4.0 * (row[x + 1] - h) / pic.scale;
                let gy = 4.0 * (next[x] - h) / pic.scale;
                let s = ((0.62 + 0.55 * gx + 0.55 * gy) / (1.0 + gx * gx + gy * gy).sqrt()).max(0.12).min(1.0) * 1.45;
                let t = (h / 4500.0).min(1.0);
                let p = |v: f64| (v * s).min(255.0) as u8;
                [p(112.0 + 75.0 * t), p(142.0 + 20.0 * t), p(88.0 + 60.0 * t)]
            };
            pic.put(x as i64, y as i64, c);
        }
        row = next;
    }
    for k in 0..b.road.len() {
        if b.road[k] {
            let p = b.g.at(k);
            pic.disc(p.0, p.1, (0.8 * pic.scale).max(130.0), [205, 190, 160]);
        }
    }
    if let Some(n) = &net {
        let mut km = 0.0;
        for k in 0..n.segs.len() {
            let g = n.segs[k];
            km += len2(g.a, g.b) * 0.00003;
            pic.line(g.a[0], g.a[1], g.b[0], g.b[1], g.ha + g.hb, 1.6, [48, 110, 190]);
        }
        println!("{}: {} lakes, {:.0} km of rivers", path, n.lakes.len(), km);
    } else {
        println!("{}: {} lakes", path, lakes.len());
    }
    pic.disc(0.0, 0.0, (4.0 * pic.scale).max(300.0), [235, 60, 60]);
    std::fs::write(path, png(&pic)).unwrap();
}

fn roll(name: &str, on: bool) {
    let mut seed = island_seed(name);
    seed.rivers = on;
    println!("==== {} {}", name, if on { "AFTER" } else { "BEFORE" });
    let lakes = old_lakes(&seed);
    let mut cache = Cache::new();
    cache.towns.organic = true;
    cache.air.on = true;
    let half = seed.island as f64;
    let step = 9000.0; // every 270 m
    let n = (half / step) as i32;
    let mut lots = 0;
    let (mut land, mut mountain, mut floor, mut crushed, mut shut) = (0, 0, 0, 0, 0);
    let (mut slope, mut slope_near, mut r250, mut r500, mut lake_d, mut alt, mut free) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for j in -n..(n + 1) {
        for i in -n..(n + 1) {
            let (x, y) = ((i as f64) * step + 350.0, (j as f64) * step + 450.0);
            if !worldgen::island::on_land(&seed, x, y, worldgen::island::BEACH) || worldgen::island::main_dist(seed.sh, seed.island, x, y) < 0.0 {
                continue;
            }
            land += 1;
            if worldgen::relief::height(&seed, x, y) > 0.0 {
                mountain += 1;
                continue;
            }
            let c = worldgen::terrain::Ctx::new(&seed, &mut cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
            lots += c.nlots;
            let wd = c.water_dist(x, y);
            // the walked ground: the mean slope over 10 m, four ways
            let g = c.free(x, y);
            let s = ((c.free(x + 330.0, y) - g).abs() + (c.free(x, y + 330.0) - g).abs()) / 660.0;
            slope.push(s);
            if x * x + y * y < 40000.0 * 40000.0 {
                slope_near.push(s);
            }
            r250.push(relief_round(&seed, &lakes, x, y, 250.0 / 0.03 / 2.0));
            r500.push(relief_round(&seed, &lakes, x, y, 500.0 / 0.03 / 2.0));
            alt.push(g);
            free.push(worldgen::terrain::altitude_raw(seed.sh, x, y));
            lake_d.push(wd);
            if wd < worldgen::terrain::ALTITUDE_REACH {
                crushed += 1;
            }
            if worldgen::upland::height(&seed, x, y) <= 0.0 {
                floor += 1;
            }
            if c.road_reach(x, y) < 3000.0 {
                shut += 1;
            }
        }
    }
    let open = (land - mountain).max(1) as f64;
    let pc = |v: i32| 100.0 * (v as f64) / open;
    println!("== {}: {} points on the main island, {:.0} % of them mountain; of the rest:", name, land, 100.0 * (mountain as f64) / (land.max(1) as f64));
    println!("on the flat floor of the uplands {:.0} %, pressed down by water within 240 m {:.0} %, by a road within 90 m {:.0} %; {} lakes", pc(floor), pc(crushed), pc(shut), lakes.len());
    quantiles("slope of the ground over 10 m", &mut slope, 100.0, "%");
    quantiles("  within 1.2 km of the start", &mut slope_near, 100.0, "%");
    quantiles("highest less lowest in 250 m", &mut r250, 0.03, "m");
    quantiles("highest less lowest in 500 m", &mut r500, 0.03, "m");
    quantiles("height of the ground", &mut alt, 0.03, "m");
    quantiles("  its long wave without water or start", &mut free, 0.03, "m");
    quantiles("distance to water", &mut lake_d, 0.03, "m");
    let span = (worldgen::roads::TOWN_REGION as f64) * worldgen::roads::OMT_F;
    let t = (half / span).ceil() as i32 + 1;
    let (mut towns, mut fields) = (0, 0);
    for ty in -t..(t + 1) {
        for tx in -t..(t + 1) {
            let town = worldgen::roads::town_at(&seed, tx, ty);
            if town.ok {
                towns += 1;
                if town.class >= worldgen::roads::VILLAGE && cache.air.get(&seed, &mut cache.towns, &mut cache.lakes, &town).ok {
                    fields += 1;
                }
            }
        }
    }
    println!("{} towns, {} airfields, {} lots in the sampled chunks", towns, fields, lots);
    if on {
        let t0 = Instant::now();
        let b = Basins::build(&seed, true, true);
        let took = t0.elapsed().as_secs_f64();
        let mut size: Vec<f64> = b.list.iter().map(|l| (l.cells as f64 * 900.0 / 3.14159).sqrt()).collect();
        let mut deep: Vec<f64> = b.list.iter().map(|l| l.deep).collect();
        let mut level: Vec<f64> = b.list.iter().map(|l| l.level).collect();
        println!("{} hollows, {} lakes in them, {} of those lowered for something dry; {:.2} s", b.hollows, b.list.len(), b.list.iter().filter(|l| l.lowered).count(), took);
        quantiles("radius of a disc as large as the lake", &mut size, 1.0, "m");
        quantiles("depth of a lake", &mut deep, 0.03, "m");
        quantiles("level of a lake", &mut level, 0.03, "m");
    } else {
        let mut radii: Vec<f64> = lakes.iter().map(|l| l[2]).collect();
        quantiles("radius of a lake", &mut radii, 0.03, "m");
    }
}

// What the lakes and rivers do not know: how far the ground of the game (with the hill layer of `relief_node`, roads and pads) stands over the
// land they are laid on, off the mountains. And the airfield nearest to the start, before and after.
fn over(name: &str) {
    let mut seed = island_seed(name);
    for on in 0..2 {
        seed.rivers = on == 1;
        let mut cache = Cache::new();
        cache.air.on = true;
        let near = cache.air.nearest(&seed, &mut cache.towns, &mut cache.lakes, 0.0, 0.0, 40000.0);
        match near {
            Some(a) => println!("{} {}: airfield nearest the start at {:.0} {:.0}, {:.2} km away", name, if on == 1 { "after" } else { "before" }, a.cx, a.cy, (a.cx * a.cx + a.cy * a.cy).sqrt() * 0.00003),
            None => println!("{} {}: no airfield near the start", name, if on == 1 { "after" } else { "before" }),
        }
    }
    let mut cache = Cache::new();
    cache.air.on = true;
    let mut d: Vec<f64> = Vec::new();
    let r = seed.island as f64;
    let n = 60;
    for j in -n..(n + 1) {
        for i in -n..(n + 1) {
            let x = (i as f64) * r / (n as f64) + 37.0;
            let y = (j as f64) * r / (n as f64) + 59.0;
            let land = worldgen::basins::land(&seed, x, y);
            if land <= 0.0 || worldgen::relief::height(&seed, x, y) > 0.0 {
                continue;
            }
            d.push(ground_height(&seed, &mut cache, x, y) - land);
        }
    }
    quantiles("ground of the game over the land the water is laid on", &mut d, 0.03, "m");
}

// The water on the ground of the game: contexts of the chunks round every `skip`th lake and river piece, and what their nodes say.
// With "+organic" after the seed: with organic towns.
// Creases across the banks: along the pieces of river that come down, 40 and 110 from the water's edge, how much the lowest height the bank may
// have (islerivers::shape) changes in 10 units. Falls, with a piece on either side, are left out: a step is what they are. The creases, the most, where, and the places looked at.
fn creases(net: &IsleRivers) -> (i32, f64, [f64; 2], i32) {
    let (mut count, mut most, mut at, mut places) = (0, 0.0f64, [0.0f64; 2], 0);
    let mut near: Vec<u32> = Vec::new();
    for k in 0..net.segs.len() {
        let g = net.segs[k];
        if g.lake || g.la - g.lb < 5.0 {
            continue;
        }
        net.near((g.a[0] / 1000.0).floor() as i32, (g.a[1] / 1000.0).floor() as i32, 1500.0, &mut near);
        let segs: Vec<Seg> = near.iter().map(|n| net.segs[*n as usize]).collect();
        let l = len2(g.a, g.b).max(1.0);
        let (dx, dy) = ((g.b[0] - g.a[0]) / l, (g.b[1] - g.a[1]) / l);
        for side in [-110.0, -40.0, 40.0, 110.0] {
            let mut last: Option<f64> = None;
            let n = (l / 10.0) as i32;
            for i in 0..n {
                let s = (i as f64) * 10.0;
                let half = (g.ha + (g.hb - g.ha) * s / l).max(islerivers::NARROWEST);
                let off = if side < 0.0 { side - half } else { side + half };
                let p = [g.a[0] + dx * s - dy * off, g.a[1] + dy * s + dx * off];
                let by_fall = segs.iter().any(|o| {
                    let (b, _) = o.brink();
                    o.lip > 0.0 && len2(b, p) < o.brink_half() + 400.0
                });
                let (low, _, edge) = islerivers::shape(&segs, p[0], p[1], -1.0e9, false, net.flow);
                if by_fall || edge <= 5.0 || edge > 140.0 || low < -1.0e8 {
                    last = None;
                    continue;
                }
                if let Some(z) = last {
                    places += 1;
                    let d = (low - z).abs();
                    count += (d > 14.0) as i32;
                    if d > most {
                        most = d;
                        at = p;
                    }
                }
                last = Some(low);
            }
        }
    }
    (count, most, at, places)
}

fn shores(name: &str, skip: usize) -> bool {
    let mut seed = island_seed(name.trim_end_matches("+organic"));
    seed.grown = name.ends_with("+organic"); // as the game has them
    seed.flow = std::env::var("FANG_FLOW").map(|v| v != "0").unwrap_or(true);
    let mut cache = Cache::new();
    cache.towns.organic = name.ends_with("+organic");
    cache.air.on = true;
    cache.ready_isle(&seed);
    let mut want: Vec<(i32, i32)> = Vec::new();
    if let Some(net) = cache.network(&seed) {
        for q in 0..net.pools.len() {
            if q % skip != 0 {
                continue;
            }
            let p = &net.pools[q];
            for j in (p.j0.div_euclid(10))..((p.j0 + p.h).div_euclid(10) + 1) {
                for i in (p.i0.div_euclid(10))..((p.i0 + p.w).div_euclid(10) + 1) {
                    want.push((i, j));
                }
            }
        }
        for k in 0..net.segs.len() {
            if (k / 8) % (2 * skip) == 0 {
                let g = net.segs[k];
                want.push(((g.a[0] / 1000.0).floor() as i32, (g.a[1] / 1000.0).floor() as i32));
            }
        }
    }
    want.sort();
    want.dedup();
    let mut seen: std::collections::HashMap<(i32, i32), (f64, f64)> = std::collections::HashMap::new();
    let mut runs: std::collections::HashMap<(i32, i32), islerivers::Flow> = std::collections::HashMap::new();
    let (mut moving, mut parted, mut uphill, mut still) = (0, 0, 0, 0);
    let (mut nodes, mut dry, mut held, mut differ, mut road, mut pad, mut steep) = (0, 0, 0, 0, 0, 0, 0);
    let mut worst = (0.0f64, 0.0, 0.0);
    let mut apart = (0.0f64, 0.0, 0.0);
    let mut hang = (0.0f64, 0.0, 0.0);
    for q in 0..want.len() {
        let (cx, cy) = want[q];
        let ctx = worldgen::terrain::Ctx::new(&seed, &mut cache, cx, cy);
        let mut hn = [0.0f64; 121];
        let mut wn = [0.0f64; 121];
        for k in 0..121 {
            let (i, j) = (cx * 10 + (k % 11) as i32, cy * 10 + (k / 11) as i32);
            let (x, y) = (i as f64 * 100.0, j as f64 * 100.0);
            hn[k] = ctx.ground(x, y) + ctx.bed(x, y);
            wn[k] = ctx.water_node(k, hn[k]);
            match seen.get(&(i, j)) {
                Some(o) => {
                    let d = (o.0 - hn[k]).abs().max((o.1 - wn[k]).abs());
                    if d > 1.0e-6 {
                        differ += 1;
                        if d > apart.0 {
                            apart = (d, x, y);
                        }
                    }
                }
                None => {
                    seen.insert((i, j), (hn[k], wn[k]));
                }
            }
            // the water's way: the same from every chunk, down the river, and none in the middle of a lake
            let f = ctx.fresh.flow(x, y);
            if let Some(o) = runs.insert((i, j), f) {
                parted += (o.x != f.x || o.y != f.y || o.white != f.white) as i32;
            }
            if let Some(h) = cache.network(&seed).and_then(|n| n.at(x, y).map(|h| (h, n.segs[h.seg as usize]))) {
                if h.0.dist < 0.5 * h.0.half && !h.1.lake {
                    moving += 1;
                    uphill += (f.x * (h.1.b[0] - h.1.a[0]) + f.y * (h.1.b[1] - h.1.a[1]) <= 0.0) as i32;
                } else if h.0.dist > 1.3 * h.0.half.max(75.0) + 300.0 {
                    still += (f.x != 0.0 || f.y != 0.0) as i32;
                }
            }
            if ctx.fresh.level[k] <= worldgen::terrain::NO_WATER {
                continue;
            }
            nodes += 1;
            if ctx.fresh.under[k] && hn[k] >= ctx.fresh.level[k] {
                dry += 1;
            }
            if !ctx.fresh.under[k] && hn[k] < ctx.fresh.level[k] {
                held += 1;
                let d = ctx.fresh.level[k] - hn[k];
                if d > worst.0 {
                    worst = (d, x, y);
                }
            }
            if hn[k] < wn[k] {
                if ctx.road_reach(x, y) < 130.0 && hn[k] + ctx.fresh.deck[k] < wn[k] + 0.9 * worldgen::terrain::DECK {
                    road += 1;
                }
                if ctx.on_pad(x, y) {
                    pad += 1;
                }
            }
        }
        for j in 0..10 {
            for i in 0..10 {
                let k = j * 11 + i;
                let four = [k, k + 1, k + 11, k + 12];
                let (mut lo, mut hi, mut wet) = (1.0e9f64, -1.0e9f64, false);
                for a in four {
                    lo = lo.min(wn[a]);
                    hi = hi.max(wn[a]);
                    wet = wet || hn[a] < wn[a];
                }
                if wet && hi - lo > 60.0 {
                    steep += 1;
                    if hi - lo > hang.0 {
                        hang = (hi - lo, (cx * 10 + i as i32) as f64 * 100.0, (cy * 10 + j as i32) as f64 * 100.0);
                    }
                }
            }
        }
    }
    println!("== {}: {} chunks, {} nodes with water at or beside them", name, want.len(), nodes);
    println!("     {} meant to be wet are dry; {} dry ones lie under the level beside them, by {:.0} at most (at {:.0} {:.0}); {} cells of water steeper than 60 in 100, the most {:.0} (at {:.0} {:.0})", dry, held, worst.0, worst.1, worst.2, steep, hang.0, hang.1, hang.2);
    let (folds, fold, at, places) = match cache.network(&seed) {
        Some(net) => creases(net),
        None => (0, 0.0, [0.0; 2], 0),
    };
    // (without Seed::flow the banks are as they were, creases and all)
    let even = !seed.flow || folds * 1000 < places;
    println!("{} the banks of falling rivers have no creases: {} of {} places more than 14 in 10, {:.0} at most (at {:.0} {:.0})", if even { "PASS" } else { "FAIL" }, folds, places, fold, at[0], at[1]);
    let ok = even && differ == 0 && road == 0 && pad == 0 && parted == 0 && uphill * 1000 < moving && still == 0;
    println!("{} the water runs down its river: {} nodes in midstream, {} against it (where two meet), {} beside it that run, {} that differ between chunks", if parted == 0 && uphill * 1000 < moving && still == 0 { "PASS" } else { "FAIL" }, moving, uphill, still, parted);
    println!("{} chunks agree at their borders: {} nodes differ, by {:.1} at most (at {:.0} {:.0})", if differ == 0 { "PASS" } else { "FAIL" }, differ, apart.0, apart.1, apart.2);
    println!("{} no road or lot under water: {} nodes of roads, {} of lots", if road == 0 && pad == 0 { "PASS" } else { "FAIL" }, road, pad);
    ok
}

// Where the lattice's roads cross the rivers, the nearest to the start first, and how squarely.
fn bridges(name: &str) {
    let mut seed = island_seed(name.trim_end_matches("+organic"));
    seed.grown = name.ends_with("+organic"); // as the game has them
    let mut cache = Cache::new();
    cache.towns.organic = name.ends_with("+organic");
    cache.air.on = true;
    cache.ready_isle(&seed);
    let mut segs: Vec<Seg> = Vec::new();
    if let Some(net) = cache.network(&seed) {
        for k in 0..net.segs.len() {
            if !net.segs[k].lake {
                segs.push(net.segs[k]);
            }
        }
    }
    segs.sort_by(|p, q| (p.a[0] * p.a[0] + p.a[1] * p.a[1]).total_cmp(&(q.a[0] * q.a[0] + q.a[1] * q.a[1])));
    let o = worldgen::roads::OMT_F;
    let mut found: Vec<[f64; 2]> = Vec::new();
    let mut angles = [0usize; 3];
    let mut ends = 0;
    for k in 0..segs.len() {
        let g = segs[k];
        let lat = worldgen::roads::build_lattice(&seed, &mut cache.towns, ((g.a[0] / o).floor() as i32) - 6, ((g.a[1] / o).floor() as i32) - 6);
        for q in 0..lat.nseg {
            let s = lat.seg[q];
            let flat = s[1] == s[3];
            let (x0, y0) = ((s[0] as f64) * o, (s[1] as f64) * o);
            let (u, v) = if flat { (g.a[1] - y0, g.b[1] - y0) } else { (g.a[0] - x0, g.b[0] - x0) };
            if (u < 0.0) == (v < 0.0) {
                continue;
            }
            let f = u / (u - v);
            let (x, y) = (g.a[0] + (g.b[0] - g.a[0]) * f, g.a[1] + (g.b[1] - g.a[1]) * f);
            let t = if flat { x - x0 } else { y - y0 };
            if t < 0.0 || t > o || found.iter().any(|c| (c[0] - x).abs() + (c[1] - y).abs() < 600.0) {
                continue;
            }
            let c = (if flat { g.b[1] - g.a[1] } else { g.b[0] - g.a[0] }).abs() / len2(g.a, g.b).max(1.0);
            angles[if c > 0.85 { 0 } else if c > 0.5 { 1 } else { 2 }] += 1;
            // a road that ends right behind the river
            for e in 0..2 {
                let (ex, ey) = (s[2 * e], s[2 * e + 1]);
                let mut n = 0;
                for r in 0..lat.nseg {
                    let r = lat.seg[r];
                    n += ((r[0] == ex && r[1] == ey) || (r[2] == ex && r[3] == ey)) as i32;
                }
                if n < 2 {
                    ends += 1;
                    println!("{} at {:.0} {:.0}: the road ends behind it at {:.0} {:.0}", name, x, y, (ex as f64) * o, (ey as f64) * o);
                }
            }
            found.push([x, y]);
            if found.len() <= 14 {
                println!("{} at {:.0} {:.0}: half {:.0}, level {:.0}, land {:.0}, road along {}, squareness {:.2}", name, x, y, g.ha, g.la, basins::land(&seed, x, y), if flat { "x" } else { "y" }, c);
            }
        }
    }
    println!("== {}: {} bridges; {} within 32 degrees of square, {} within 60, {} flatter; {} to a road's dead end", name, found.len(), angles[0], angles[1], angles[2], ends);
}

// Places to look at: the lakes nearest to the start, and river pieces of each class.
fn places(name: &str) {
    let mut seed = island_seed(name);
    seed.grown = true; // as the game has the towns
    let net = IsleRivers::build(&seed, false, true);
    let mut l: Vec<(i64, usize)> = (0..net.lakes.len()).map(|q| ((net.lakes[q].x * net.lakes[q].x + net.lakes[q].y * net.lakes[q].y).sqrt() as i64, q)).collect();
    l.sort();
    for q in 0..l.len().min(14) {
        let b = net.lakes[l[q].1];
        println!("lake at {:.0} {:.0}: level {:.0}, {:.0} deep, {} cells, {} from the start", b.x, b.y, b.level, b.deep, b.cells, l[q].0);
    }
    let mut s: Vec<(i64, usize)> = (0..net.segs.len()).filter(|k| k % 25 == 0 && !net.segs[*k].lake).map(|k| ((net.segs[k].a[0] * net.segs[k].a[0] + net.segs[k].a[1] * net.segs[k].a[1]).sqrt() as i64, k)).collect();
    s.sort();
    let mut n = [0; 3];
    for q in 0..s.len() {
        let g = net.segs[s[q].1];
        let c = islerivers::class_of(g.ha) as usize;
        n[c] += 1;
        if n[c] <= 5 {
            println!("class {} at {:.0} {:.0} to {:.0} {:.0}: half {:.0}, level {:.0} to {:.0}, land {:.0}", c, g.a[0], g.a[1], g.b[0], g.b[1], g.ha, g.la, g.lb, net.land(&seed, g.a[0], g.a[1]));
        }
    }
}

// How steep the rivers run: the share of their length by slope, and the steepest pieces, to look at.
fn slopes(name: &str) {
    let mut seed = island_seed(name);
    seed.grown = true; // as the game has the towns
    seed.flow = std::env::var("FANG_FLOW").map(|v| v != "0").unwrap_or(true);
    let net = IsleRivers::build(&seed, true, true);
    let to = [0.001, 0.02, 0.05, 0.1, 0.2, 0.35, 1.0e9];
    let mut km = [0.0f64; 7];
    let mut v: Vec<(i64, usize)> = Vec::new();
    let mut all = 0.0;
    for k in 0..net.segs.len() {
        let g = net.segs[k];
        if g.lake {
            continue;
        }
        let l = len2(g.a, g.b).max(1.0);
        let s = (g.la - g.lb) / l;
        all += l;
        for i in 0..7 {
            if s < to[i] {
                km[i] += l;
                break;
            }
        }
        v.push((-((g.la - g.lb) * 10.0) as i64, k));
    }
    v.sort();
    print!("== {}: {:.1} km; in 100 by slope:", name, all * 0.00003);
    for i in 0..7 {
        print!(" {}{:.1}", if i < 6 { format!("under {}: ", to[i]) } else { "more: ".to_string() }, km[i] / all * 100.0);
    }
    println!();
    let mut falls: Vec<(i64, usize)> = (0..net.segs.len()).filter(|k| net.segs[*k].lip > 0.0).map(|k| (-(net.segs[k].lc - net.segs[k].ld) as i64, k)).collect();
    falls.sort();
    println!("   {} falls", falls.len());
    for q in 0..falls.len().min(12) {
        let g = net.segs[falls[q].1];
        let (p, d) = g.brink();
        println!("   fall at {:.0} {:.0} towards {:.2} {:.2}: from {:.0} to {:.0}, half {:.0}", p[0], p[1], d[0], d[1], g.lc, g.ld, g.brink_half());
    }
    v.retain(|e| net.segs[e.1].lip <= 0.0);
    for q in 0..v.len().min(8) {
        let g = net.segs[v[q].1];
        println!("   rapid from {:.0} {:.0} to {:.0} {:.0}: {:.0} long, falls {:.0} from {:.0}, half {:.0}", g.a[0], g.a[1], g.b[0], g.b[1], len2(g.a, g.b), g.la - g.lb, g.la, g.ha);
    }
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
    } else if mode == "islecheck" {
        islecheck(&args[2..]);
    } else if mode == "roll" {
        for i in 2..args.len() {
            roll(args[i].as_str(), false);
            roll(args[i].as_str(), true);
        }
    } else if mode == "height" && args.len() > 3 {
        for i in 3..args.len() {
            let p: Vec<f64> = args[i].split(',').map(|v| v.parse::<f64>().unwrap()).collect();
            let mut seed = island_seed(args[2].as_str());
            let mut out = [0.0f64; 2];
            for on in 0..2 {
                seed.rivers = on == 1;
                let mut cache = Cache::new();
                cache.air.on = true;
                out[on] = ground_height(&seed, &mut cache, p[0], p[1]);
            }
            println!("{} {:.0} {:.0}", args[i], out[0], out[1]);
        }
    } else if mode == "shores" && args.len() > 2 {
        let mut ok = true;
        for i in 2..args.len() {
            ok = shores(args[i].as_str(), 4) && ok;
        }
        println!("{}", if ok { "ALL PASS" } else { "FAILED" });
        if !ok {
            std::process::exit(1);
        }
    } else if mode == "slopes" && args.len() > 2 {
        for i in 2..args.len() {
            slopes(args[i].as_str());
        }
    } else if mode == "bridges" && args.len() > 2 {
        bridges(args[2].as_str());
    } else if mode == "places" && args.len() > 2 {
        places(args[2].as_str());
    } else if mode == "over" && args.len() > 2 {
        for i in 2..args.len() {
            over(args[i].as_str());
        }
    } else if mode == "land" && args.len() > 3 {
        let mut seed = island_seed(args[2].as_str());
        let half = if args.len() > 4 { args[4].parse::<f64>().unwrap() } else { seed.island as f64 + 5000.0 };
        shaded(&seed, &format!("{}-after.png", args[3]), half);
        seed.rivers = false;
        shaded(&seed, &format!("{}-before.png", args[3]), half);
    } else if mode == "isle" && args.len() > 3 {
        isle(args[2].as_str(), args[3].as_str());
    } else if mode == "map" && args.len() > 3 {
        map(args[2].as_str(), args[3].as_str(), if args.len() > 4 { args[4].parse::<f64>().unwrap() } else { 64000.0 });
    } else {
        eprintln!("usage: rivercheck dump | time [seed] | fit [seed [island]] | map seed out.png [half] | isle seed out.png | roll seed ... | land seed out [half] | height seed x,y ... | over seed ... | shores seed[+organic] ... | places seed | slopes seed ... | bridges seed[+organic] | islecheck [seed ...]");
        std::process::exit(2);
    }
}
