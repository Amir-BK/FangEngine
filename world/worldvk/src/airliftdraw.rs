// airliftdraw - Airlift on the screen (worldlib's airlift.rs): the line, the crate and the sirens in the world, the way to the job, the tank, the jobs one may take, how the colonies
// are, where the hook hangs, and how the run ended. Colours and sizes from ink.rs (docs/design/interface.md).

use fang::batch::Batch;
use fang::camera::Camera;
use fang::color::Color;
use fang::math::{tan, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex};
use survival::airlift::{self as rules, Colony, Job, Kind};
use worldlib::airlift::{Airlift, Goal, Place};
use worldlib::flight::GU;
use worldlib::game::Game;
use worldlib::shapes::{pt, quad_out};

use crate::ink::{self, DIM, GREY, PLATE, RED, SOFT, WHITE};
use crate::screen::{banner, keys_at, prompt, size};

const EDGE: f32 = 24.0;
const WOOD: Color = Color { r: 142, g: 108, b: 70 };
const SLAT: Color = Color { r: 104, g: 77, b: 49 };
const LINE: Color = Color { r: 38, g: 38, b: 40 };
const STEEL: Color = Color { r: 92, g: 96, b: 100 };
const LURE: Color = Color { r: 176, g: 44, b: 34 };
const CLOTH: Color = Color { r: 214, g: 208, b: 190 };
const GUIDE: f64 = 45.0; // metres from the crate at which the hook's little plan is shown

fn metres(m: f64) -> String {
    if m < 1000.0 { format!("{:.0} m", (m / 10.0).round() * 10.0) } else { format!("{:.1} km", m / 1000.0) }
}

// ---- in the world

fn lump(b: &mut Batch, lo: [f64; 3], hi: [f64; 3], c: Color) {
    let q = |i: usize| pt(if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[2] } else { hi[2] }, if i & 4 == 0 { lo[1] } else { hi[1] });
    let inside = pt((lo[0] + hi[0]) * 0.5, (lo[2] + hi[2]) * 0.5, (lo[1] + hi[1]) * 0.5);
    let first = b.positions.len() as u32;
    for i in 0..8 {
        b.positions.push(q(i));
    }
    for f in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
        quad_out(b, first + f[0], first + f[1], first + f[2], first + f[3], inside, c);
    }
}

// A line from a to b (game units), as thick as is seen from there.
fn cord(b: &mut Batch, p: [f64; 3], q: [f64; 3], thick: f64, c: Color) {
    let t = thick * 0.5;
    let inside = pt((p[0] + q[0]) * 0.5, (p[2] + q[2]) * 0.5, (p[1] + q[1]) * 0.5);
    let first = b.positions.len() as u32;
    for e in [p, q] {
        for (dx, dy) in [(-t, -t), (t, -t), (t, t), (-t, t)] {
            b.positions.push(pt(e[0] + dx, e[2], e[1] + dy));
        }
    }
    for k in 0..4 {
        let n = (k + 1) % 4;
        quad_out(b, first + k, first + n, first + 4 + n, first + 4 + k, inside, c);
    }
}

pub fn world(gpu: &mut Gpu, game: &Game, camera: &Camera, verts: &mut Vec<Vertex>) {
    let (a, f) = match (game.airlift.as_ref(), game.flight.as_ref()) {
        (Some(a), Some(f)) => (a, f),
        _ => return,
    };
    let mut b = Batch::new();
    let here = |p: [f64; 3]| [p[0] * GU - game.ox, p[1] * GU - game.oy, p[2] * GU];
    if a.hook.out() && !f.plane.crashed() {
        let (x, y, z) = f.pos_game();
        let top = [x - game.ox, y - game.oy, z - 30.0];
        let end = here(a.hook.at);
        // (thicker from afar, or it would be gone)
        let from = Vec3::new((end[0] * 0.01) as f32, (end[2] * 0.01) as f32, (end[1] * 0.01) as f32) - camera.position;
        cord(&mut b, top, end, (from.length() as f64 * 100.0 * 0.0022).max(1.6), LINE);
        lump(&mut b, [end[0] - 4.0, end[1] - 4.0, end[2] - 2.0], [end[0] + 4.0, end[1] + 4.0, end[2] + 9.0], STEEL);
    }
    if let Some(c) = &a.load {
        let p = here(c.at);
        let (h, t) = (20.0, 33.0);
        lump(&mut b, [p[0] - h, p[1] - h, p[2] + 2.0], [p[0] + h, p[1] + h, p[2] + t], WOOD);
        for (z0, z1) in [(0.0, 5.0), (15.0, 19.0), (t - 3.0, t + 1.0)] {
            lump(&mut b, [p[0] - h - 1.2, p[1] - h - 1.2, p[2] + z0], [p[0] + h + 1.2, p[1] + h + 1.2, p[2] + z1], SLAT);
        }
        // the slings, up to its ring
        let ring = [p[0], p[1], p[2] + 1.1 * GU];
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            cord(&mut b, [p[0] + dx * h, p[1] + dy * h, p[2] + t], ring, 1.6, LINE);
        }
    }
    for l in a.lures.iter() {
        let p = [l.x - game.ox, l.y - game.oy, l.z];
        lump(&mut b, [p[0] - 9.0, p[1] - 9.0, p[2]], [p[0] + 9.0, p[1] + 9.0, p[2] + 24.0], LURE);
        lump(&mut b, [p[0] - 13.0, p[1] - 13.0, p[2] + 24.0], [p[0] + 13.0, p[1] + 13.0, p[2] + 32.0], STEEL);
        if l.z > game.world.footing(l.x, l.y) + 5.0 {
            let up = 95.0;
            lump(&mut b, [p[0] - 34.0, p[1] - 34.0, p[2] + up], [p[0] + 34.0, p[1] + 34.0, p[2] + up + 9.0], CLOTH);
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                cord(&mut b, [p[0], p[1], p[2] + 32.0], [p[0] + 34.0 * dx, p[1] + 34.0 * dy, p[2] + up], 1.4, LINE);
            }
        }
    }
    if !b.indices.is_empty() {
        verts.clear();
        push_batch(&b, verts);
        gpu.draw_dynamic(verts);
    }
}

// ---- over it

fn bar(gpu: &mut Gpu, x: i32, y: i32, w: i32, h: i32, part: f64, c: Color) {
    gpu.hud_panel(x, y, w, h, PLATE, 0.7);
    gpu.hud_panel(x, y, ((w as f64) * part.max(0.0).min(1.0)) as i32, h, c, 1.0);
}

fn ends(gpu: &mut Gpu, right: i32, y: i32, text: i32, c: Color, words: &str) {
    gpu.hud_words(right - gpu.hud_words_width(text, words), y, text, c, 1.0, words);
}

fn middle(gpu: &mut Gpu, x: i32, y: i32, text: i32, c: Color, words: &str) {
    gpu.hud_words(x - gpu.hud_words_width(text, words) / 2, y, text, c, 1.0, words);
}

fn told(a: &Airlift, j: &Job) -> String {
    let goods = ink::capital(rules::NAMES[j.goods]);
    match j.kind {
        Kind::Deliver => format!("{} to {}", goods, a.colonies[j.to].name),
        Kind::Fetch => format!("{} from {}, back here", goods, a.towns[j.town].name),
        Kind::Relieve => format!("Lead the dead away from {}", a.colonies[j.to].name),
    }
}

fn low(c: &Colony) -> bool {
    c.stores < 0.25 || c.siege
}

// Where on the screen something of its own stands, x0, y0, x1, y1: the marks' words keep out of it (`draw` and dash.rs place these).
fn taken(gpu: &Gpu, a: &Airlift, u: f32) -> Vec<[i32; 4]> {
    let (w, h) = (gpu.width(), gpu.height());
    let text = size(14.0 * u);
    let px = |v: f32| (v * u) as i32;
    let (edge, step) = ((EDGE * u) as i32, 13 * text);
    let wide = a.colonies.iter().map(|c| gpu.hud_words_width(text, &c.name)).max().unwrap_or(0);
    let words = a.job.as_ref().map_or(0, |j| gpu.hud_words_width(text, &told(a, j))).max(gpu.hud_words_width(text, "2 spare helicopters"));
    let rows = a.colonies.iter().filter(|c| !c.home).count() as i32;
    let mut all = vec![
        [w - edge - px(64.0) - 5 * text - wide - gpu.hud_words_width(text, ", walls"), 0, w, px(16.0) + rows * step],
        [0, 0, edge + words, px(16.0) + 4 * step],
        [w / 2 - px(125.0), 0, w / 2 + px(125.0), px(21.0) + 10 * text],
        // the instruments: three to the left, three to the right, and the lamps over the levers; the keys below
        [0, h - px(195.0), px(460.0), h],
        [w - px(500.0), h - px(195.0), w, h],
        [w - px(108.0), h - px(242.0), w, h],
        [0, h - px(22.0), w, h],
    ];
    if a.said_for > 0.0 {
        all.push([w / 5, (0.23 * h as f32) as i32, w - w / 5, (0.24 * h as f32) as i32 + px(26.0)]);
    }
    if a.here.is_some() && a.job.is_none() {
        all.push([w / 4, (0.28 * h as f32) as i32, w - w / 4, (0.29 * h as f32) as i32 + 17 * text * (a.offers.len() as i32 + 1) + 20 * text]);
    }
    all
}

fn over_any(all: &Vec<[i32; 4]>, r: [i32; 4]) -> Option<usize> {
    all.iter().position(|t| t[0] < r[2] && r[0] < t[2] && t[1] < r[3] && r[1] < t[3])
}

// The marks over the colonies and over what the job is about; before all other words.
pub fn marks(gpu: &mut Gpu, game: &Game, camera: &Camera) {
    let (a, f) = match (game.airlift.as_ref(), game.flight.as_ref()) {
        (Some(a), Some(f)) => (a, f),
        _ => return,
    };
    if a.over || f.plane.crashed() {
        return;
    }
    let (w, h) = (gpu.width() as f32, gpu.height() as f32);
    let u = (h / 720.0).max(0.7);
    let text = size(12.0 * u);
    let focal = 0.5 * h / tan(0.5 * camera.fov_y);
    let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
    let (px, py, pz) = f.pos_game();
    // the place on the screen, whether it is in sight, and how far it is, metres
    let see = |p: &Place, over: f64| -> (f32, f32, bool, f64) {
        let z = if p.known { p.z } else { 0.0 };
        let v = Vec3::new(((p.x - game.ox) * 0.01) as f32, ((z + over) * 0.01) as f32, ((p.y - game.oy) * 0.01) as f32) - camera.position;
        let d = v.dot(forward);
        let (x, y) = (v.dot(right), v.dot(up));
        let far = ((p.x - px) * (p.x - px) + (p.y - py) * (p.y - py)).sqrt() / GU;
        if d > 0.3 {
            let (sx, sy) = (0.5 * w + x / d * focal, 0.5 * h - y / d * focal);
            return (sx, sy, sx > 0.04 * w && sx < 0.96 * w && sy > 0.06 * h && sy < 0.9 * h, far);
        }
        (if x > 0.0 { w } else { 0.0 }, 0.5 * h, false, far)
    };
    let goal = a.goal();
    let of = match goal {
        Some((_p, Goal::Colony(i))) | Some((_p, Goal::Siege(i))) => i,
        _ => a.colonies.len(),
    };
    let half = ((3.0 * u) as i32).max(2);
    let mut full = taken(gpu, a, u);
    // what the job is about comes first, and its words are always there
    if let Some((p, what)) = goal {
        let (x, y, seen, far) = see(&p, if what == Goal::Crate { 2.4 * GU } else { 8.0 * GU });
        let name = match what {
            Goal::Crate => String::from("Crate"),
            Goal::Colony(i) => a.colonies[i].name.clone(),
            Goal::Siege(i) => a.colonies[i].name.clone(),
        };
        let words = format!("{}  {}", name, metres(far));
        let wide = gpu.hud_words_width(text, &words) / 2 + 2 * text;
        if seen {
            // the pin and its words as one: where a panel or an instrument is in the way, at that one's edge
            let high = (23.0 * u) as i32 + 10 * text;
            let (x, mut y) = ((x as i32).max(wide).min(gpu.width() - wide), y as i32);
            for _try in 0..4 {
                match over_any(&full, [x - wide, y - high, x + wide, y]) {
                    Some(k) => y = if full[k][3] < gpu.height() / 2 { full[k][3] + high } else { full[k][1] },
                    None => break,
                }
            }
            crate::map::pin(gpu, x as f32, y as f32, 17.0 * u);
            middle(gpu, x, y - (23.0 * u) as i32 - 9 * text, text, WHITE, &words);
            full.push([x - wide, y - high, x + wide, y]);
        } else {
            // at the edge, on the side one has to turn to
            let on_right = x > 0.5 * w;
            let (x, y) = (if on_right { 0.96 * w } else { 0.04 * w }, y.max(0.3 * h).min(0.6 * h));
            let (t, d) = (9.0 * u, if on_right { 1.0 } else { -1.0 });
            let c = [WHITE.r, WHITE.g, WHITE.b, 255];
            gpu.hud_triangle([[x + d * t, y], [x, y - t], [x, y + t]], [c, c, c]);
            gpu.hud_triangle([[x + d * t, y], [x, y + t], [x, y - t]], [c, c, c]);
            let at = (y + 1.5 * t) as i32;
            if on_right { ends(gpu, (x + t) as i32, at, text, WHITE, &words) } else { gpu.hud_words((x - t) as i32, at, text, WHITE, 1.0, &words) }
            let from = if on_right { (x + t) as i32 - 2 * wide } else { (x - t) as i32 };
            full.push([from, (y - t) as i32, from + 2 * wide, at + 10 * text]);
        }
    }
    // the nearest first: a name that would lie over another or over a panel is left out, and on the way with a job only those one passes are there
    let mut list: Vec<(f64, usize)> = (0..a.colonies.len()).map(|i| (see(&a.pads[i], 0.0).3, i)).collect();
    list.sort_by(|p, q| p.0.total_cmp(&q.0));
    for (far, i) in list {
        let c = &a.colonies[i];
        if i == of || c.lost || a.here == Some(i) || (goal.is_some() && far > 1500.0) {
            continue;
        }
        let (x, y, seen, _far) = see(&a.pads[i], 8.0 * GU);
        if seen {
            let (x, y) = (x as i32, y as i32);
            if over_any(&full, [x - half, y - half, x + half, y + half]).is_some() {
                continue;
            }
            gpu.hud_panel(x - half - 1, y - half - 1, 2 * half + 2, 2 * half + 2, PLATE, 0.6);
            gpu.hud_panel(x - half, y - half, 2 * half, 2 * half, if low(c) { RED } else { WHITE }, 0.9);
            let words = format!("{}  {}", c.name, metres(far));
            let wide = gpu.hud_words_width(text, &words) / 2 + 2 * text;
            // over its mark, or else under it
            for top in [y - half - 10 * text, y + half + 2 * text] {
                let r = [x - wide, top, x + wide, top + 10 * text];
                if r[0] >= 0 && r[2] <= gpu.width() && over_any(&full, r).is_none() {
                    middle(gpu, x, top, text, SOFT, &words);
                    full.push(r);
                    break;
                }
            }
        }
    }
    let _ = pz;
}

pub fn draw(gpu: &mut Gpu, game: &Game, a: &Airlift, map: bool) {
    let (w, h) = (gpu.width(), gpu.height());
    let u = (h as f32 / 720.0).max(0.7);
    let text = size(14.0 * u);
    let big = ink::big(text);
    let edge = (EDGE * u) as i32;
    if a.over {
        if !map {
            over(gpu, a, u, text);
        }
        return;
    }
    let step = 13 * text;
    let thick = ((5.0 * u) as i32).max(3);
    // the tank, in the middle at the top: how much, and how far that goes with what hangs there
    let wide = (250.0 * u) as i32;
    let scarce = a.fuel < rules::LOW;
    let y = (16.0 * u) as i32;
    let c = if scarce { RED } else { WHITE };
    if !map {
        gpu.hud_words(w / 2 - wide / 2, y, text, c, 1.0, "Fuel");
        ends(gpu, w / 2 + wide / 2, y, text, c, &metres(rules::reach(a.fuel, a.weight())));
        bar(gpu, w / 2 - wide / 2, y + 10 * text, wide, thick, a.fuel, c);
    }
    // the job
    let mut y = (16.0 * u) as i32;
    if let Some(j) = &a.job {
        gpu.hud_words(edge, y, text, WHITE, 1.0, &told(a, j));
        y += step;
    }
    let left = |n: u32, one: &str, more: &str| format!("{} {}", n, if n == 1 { one } else { more });
    if map { // (it shows the colonies itself, and takes most of the triangles there are)
        return;
    }
    gpu.hud_words(edge, y, text, SOFT, 1.0, &left(a.done, "job done", "jobs done"));
    gpu.hud_words(edge, y + step, text, SOFT, 1.0, &left(a.sirens, "siren", "sirens"));
    gpu.hud_words(edge, y + 2 * step, text, if a.spares == 0 { RED } else { SOFT }, 1.0, &left(a.spares, "spare helicopter", "spare helicopters"));
    // the colonies: their stores, and under a siege their walls
    let right = w - edge;
    let short = (64.0 * u) as i32;
    let mut y = (16.0 * u) as i32;
    for (i, c) in a.colonies.iter().enumerate() {
        if c.home {
            continue;
        }
        let bad = low(c);
        let col = if c.lost { DIM } else if bad { RED } else if a.job.map_or(false, |j| j.to == i) { WHITE } else { SOFT };
        let part = if c.siege { c.walls } else { c.stores };
        bar(gpu, right - short, y + 3 * text, short, thick.min(4 * text), if c.lost { 0.0 } else { part }, if bad { RED } else { WHITE });
        let words = if c.lost { format!("{}, lost", c.name) } else if c.siege { format!("{}, walls", c.name) } else { c.name.clone() };
        ends(gpu, right - short - 5 * text, y, text, col, &words);
        y += step;
    }
    if a.said_for > 0.0 {
        banner(gpu, 0.24 * h as f32, 17.0 * u, if a.bad { RED } else { WHITE }, &a.said);
    }
    let wrecked = game.flight.as_ref().map_or(false, |f| f.plane.crashed());
    if wrecked {
        banner(gpu, 0.42 * h as f32, 21.0 * u, RED, if a.spares > 0 { "The helicopter is lost" } else { "The last helicopter is lost" });
        return;
    }
    // what may be taken here
    if let (Some(i), None) = (a.here, &a.job) {
        let c = &a.colonies[i];
        let head = if c.home { c.name.clone() } else { format!("{}  stores {:.0} %, fuel for {}", c.name, c.stores * 100.0, metres(rules::reach(c.fuel, 0.0))) };
        let row = 17 * text;
        let mut wide = gpu.hud_words_width(text, &head);
        let lines: Vec<(String, String, bool)> = a.offers.iter().map(|j| (told(a, j), metres(a.long(j)), a.long(j) < rules::reach(a.fuel, if j.kind == Kind::Relieve { 0.0 } else { rules::WEIGHS[j.goods] }))).collect();
        for l in lines.iter() {
            wide = wide.max(gpu.hud_words_width(text, &l.0) + gpu.hud_words_width(text, &l.1) + 34 * text);
        }
        let pad = 8 * text;
        let high = row * (lines.len() as i32 + 1) + pad;
        let (x, y) = ((w - wide) / 2 - pad, (0.29 * h as f32) as i32);
        gpu.hud_panel(x, y, wide + 2 * pad, high + pad, PLATE, 0.72);
        gpu.hud_words(x + pad, y + pad, text, GREY, 1.0, &head);
        for (k, l) in lines.iter().enumerate() {
            let at = y + pad + row * (k as i32 + 1) + 2 * text;
            gpu.hud_words(x + pad, at, text, WHITE, 1.0, &format!("{}", k + 1));
            gpu.hud_words(x + pad + 14 * text, at, text, WHITE, 1.0, &l.0);
            ends(gpu, x + pad + wide, at, text, if l.2 { GREY } else { RED }, &l.1);
        }
    }
    guide(gpu, game, a, u, text);
    // the keys, by what one could do now
    let foot = h - (5.0 * u) as i32;
    let mut k: Vec<&str> = Vec::new();
    if a.weight() > 0.0 {
        k.extend(["Space", "let go"]);
    }
    if a.job.map_or(false, |j| j.kind != Kind::Relieve) || a.hook.down {
        k.extend(["R", if a.hook.down { "line in" } else { "line out" }]);
    }
    if a.sirens > 0 && !a.landed {
        k.extend(["T", "drop a siren"]);
    }
    if a.job.is_some() {
        k.extend(["4", "give the job up"]);
    }
    k.extend(["B", "hover", "V", "view", "M", "map"]);
    keys_at(gpu, foot, u, 1.0, &k);
    let _ = big;
}

// Where the hook hangs over the crate, or the crate over the place for it, seen from above with the nose up; and how high.
fn guide(gpu: &mut Gpu, game: &Game, a: &Airlift, u: f32, text: i32) {
    let f = match &game.flight {
        Some(f) => f,
        None => return,
    };
    let (p, what) = match a.goal() {
        Some(g) if a.hook.out() && g.0.known => g,
        _ => return,
    };
    let (to, tall) = match what {
        Goal::Crate => ([p.x / GU, p.y / GU, p.z / GU], 1.1),
        Goal::Colony(i) => { let d = a.docks[i]; ([d.x / GU, d.y / GU, d.z / GU], 1.1) }
        Goal::Siege(_i) => return,
    };
    let d = [to[0] - a.hook.at[0], to[1] - a.hook.at[1]];
    let up = a.hook.at[2] - to[2] - tall;
    if d[0].hypot(d[1]) > GUIDE || up > 2.0 * GUIDE {
        return;
    }
    let (_b, _p, hd) = f.plane.bank_pitch_heading();
    let (s, c) = ((hd as f64).sin(), (hd as f64).cos());
    let (ahead, side) = (d[0] * s - d[1] * c, d[0] * c + d[1] * s);
    let r = (52.0 * u) as f64;
    let (cx, cy) = (gpu.width() as f64 * 0.5 + 0.21 * gpu.width() as f64, gpu.height() as f64 * 0.62);
    let box_of = |gpu: &mut Gpu, x: f64, y: f64, half: f64, c: Color, k: f32| gpu.hud_panel((x - half) as i32, (y - half) as i32, (2.0 * half) as i32, (2.0 * half) as i32, c, k);
    box_of(gpu, cx, cy, r, PLATE, 0.6);
    // (a wider plan while it is far)
    let shows = if d[0].hypot(d[1]) > 11.0 { GUIDE } else { 12.0 };
    let k = r / shows;
    let at = ((side * k).max(-r + 6.0).min(r - 6.0), (-ahead * k).max(-r + 6.0).min(r - 6.0));
    let near = d[0].hypot(d[1]) < worldlib::hook::GRABS;
    box_of(gpu, cx + at.0, cy + at.1, (0.6 * k).max(4.0), if near { WHITE } else { GREY }, 1.0);
    let arm = 7.0 * u as f64;
    let thin = ((1.5 * u) as i32).max(1);
    gpu.hud_panel((cx - arm) as i32, cy as i32 - thin / 2, (2.0 * arm) as i32, thin, WHITE, 1.0);
    gpu.hud_panel(cx as i32 - thin / 2, (cy - arm) as i32, thin, (2.0 * arm) as i32, WHITE, 1.0);
    let words = if up > 0.5 { format!("{:.0} m down", up) } else { String::from("At its height") };
    middle(gpu, cx as i32, (cy + r) as i32 + 4 * text, text, WHITE, &words);
}

fn over(gpu: &mut Gpu, a: &Airlift, u: f32, text: i32) {
    let (w, h) = (gpu.width(), gpu.height());
    gpu.hud_panel(0, 0, w, h, PLATE, 0.55);
    let lost = a.colonies.iter().filter(|c| c.lost).count();
    let why = if rules::fallen(&a.colonies) { "Too many colonies are lost" } else { "No helicopter is left" };
    banner(gpu, 0.36 * h as f32, 28.0 * u, RED, why);
    let s = a.t as i64;
    let y = (0.42 * h as f32) as i32;
    let jobs = if a.done == 1 { String::from("1 job done") } else { format!("{} jobs done", a.done) };
    middle(gpu, w / 2, y, text, WHITE, &format!("{} in {}:{:02}", jobs, s / 60, s % 60));
    middle(gpu, w / 2, y + 13 * text, text, SOFT, &format!("{} of {} colonies stand. The most jobs so far: {}", a.colonies.len() - lost, a.colonies.len(), a.best));
    prompt(gpu, y + 40 * text, u, "Enter", "fly again");
}
