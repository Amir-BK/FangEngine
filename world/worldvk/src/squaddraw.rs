// squaddraw - Squad on the screen (worldlib's squad.rs): how far one can go, the way there, rings under those in sight, what a shot would come to, the four at the bottom with
// their blood and points, and how it began and ended. Colours and sizes from ink.rs (docs/design/interface.md).

use fang::batch::Batch;
use fang::color::Color;
use fang::math::{cos, sin};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex};
use survival::item;
use survival::squad::{self as rules, METRE};
use survival::weapon;
use worldlib::game::Game;
use worldlib::invwin::Rect;
use worldlib::shapes::{pt, quad_out};
use worldlib::squad::{Phase, Squad, Unit};
use worldlib::squadgrid::CELL;
use worldlib::squadpanel::{inside, scale, Spot};

use crate::ink::{self, DIM, GREY, PLATE, RED, SOFT, WHITE};
use crate::screen::{banner, keys_at, prompt, size};
use crate::survhud::SurvHud;

const EDGE: f32 = 24.0;
const NEARER: f64 = 12.0;
const OVER: f64 = 1.6; // game units: so high over the ground lie the marks

// ---- on the ground

struct Marks<'a> {
    b: Batch,
    game: &'a Game,
    eye: [f64; 3],
}

impl<'a> Marks<'a> {
    fn quad(&mut self, p: [[f64; 3]; 4], c: Color) {
        let (ox, oy) = (self.game.ox, self.game.oy);
        let first = self.b.positions.len() as u32;
        let mut mid = [0.0; 3];
        for q in p.iter() {
            // (nearer to the eye, in its place in the picture: paving and stones stand a hand higher than the squares know)
            let to = [self.eye[0] - q[0], self.eye[1] - q[1], self.eye[2] - q[2]];
            let near = NEARER / (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt().max(NEARER);
            let q = [q[0] + to[0] * near, q[1] + to[1] * near, q[2] + to[2] * near];
            self.b.positions.push(pt(q[0] - ox, q[2], q[1] - oy));
            for k in 0..3 {
                mid[k] += q[k] * 0.25;
            }
        }
        let under = pt(mid[0] - ox, mid[2] - 50.0, mid[1] - oy);
        quad_out(&mut self.b, first, first + 1, first + 2, first + 3, under, c);
    }

    fn line(&mut self, a: [f64; 3], b: [f64; 3], wide: f64, c: Color) {
        let far = (b[0] - a[0]).hypot(b[1] - a[1]).max(0.01);
        let (sx, sy) = (-(b[1] - a[1]) / far * wide * 0.5, (b[0] - a[0]) / far * wide * 0.5);
        self.quad([[a[0] - sx, a[1] - sy, a[2]], [a[0] + sx, a[1] + sy, a[2]], [b[0] + sx, b[1] + sy, b[2]], [b[0] - sx, b[1] - sy, b[2]]], c);
    }

    fn ring(&mut self, at: [f64; 3], r: f64, wide: f64, c: Color) {
        const SIDES: i32 = 28;
        for i in 0..SIDES {
            let a = |k: i32| k as f32 * 6.2831855 / SIDES as f32;
            let p = |k: i32, r: f64| [at[0] + cos(a(k)) as f64 * r, at[1] + sin(a(k)) as f64 * r, at[2] + OVER];
            self.quad([p(i, r - wide * 0.5), p(i, r + wide * 0.5), p(i + 1, r + wide * 0.5), p(i + 1, r - wide * 0.5)], c);
        }
    }

    fn show(&mut self, gpu: &mut Gpu, verts: &mut Vec<Vertex>, alpha: u8) {
        if !self.b.indices.is_empty() {
            verts.clear();
            push_batch(&self.b, verts);
            gpu.draw_beacon(verts, alpha);
        }
        self.b = Batch::new();
    }
}

pub fn world(gpu: &mut Gpu, game: &Game, verts: &mut Vec<Vertex>) {
    let q = match &game.squad {
        Some(q) => q,
        None => return,
    };
    if q.phase == Phase::Brief || q.over() {
        return;
    }
    let mut m = Marks { b: Batch::new(), game: game, eye: q.view.eye };
    let thick = (q.view.far * 0.0022).max(1.2);
    let mine = &q.units[q.chosen];
    // how far the points go
    if let (true, true, false, Some(f)) = (q.in_turns(), q.orders(q.chosen), q.auto, &q.field) {
        let n = q.grid.n as usize;
        for c in 0..q.grid.free.len() {
            if !f.reached(c) {
                continue;
            }
            let p = q.grid.place(c);
            let h = 0.5 * CELL;
            for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let (x, y) = ((c % n) as i32 + dx, (c / n) as i32 + dy);
                let out = x < 0 || y < 0 || x >= n as i32 || y >= n as i32 || !f.reached(y as usize * n + x as usize);
                if out {
                    let (dx, dy) = (dx as f64, dy as f64);
                    let mid = [p[0] + dx * h, p[1] + dy * h, p[2] + OVER];
                    m.line([mid[0] - dy * h, mid[1] - dx * h, mid[2]], [mid[0] + dy * h, mid[1] + dx * h, mid[2]], thick * 0.8, WHITE);
                }
            }
        }
        m.show(gpu, verts, 120);
    }
    // the way under the pointer
    let aims = q.throwing || q.hover.unit.map_or(false, |j| !q.units[j].ours || q.units[j].bound);
    if q.orders(q.chosen) && !q.auto && !aims && mine.act.is_none() {
        let mut p = [mine.at[0], mine.at[1], mine.at[2] + OVER];
        for w in q.hover.way.iter() {
            let to = [w[0], w[1], w[2] + OVER];
            // (in dashes)
            let far = (to[0] - p[0]).hypot(to[1] - p[1]);
            let steps = (far / 16.0).ceil().max(1.0);
            let mut k = 0.0;
            while k < steps {
                let at = |t: f64| [p[0] + (to[0] - p[0]) * t, p[1] + (to[1] - p[1]) * t, p[2] + (to[2] - p[2]) * t];
                m.line(at(k / steps), at((k + 0.55) / steps), thick, WHITE);
                k += 1.0;
            }
            p = to;
        }
        if let (Some(c), false) = (q.hover.cell, q.hover.way.is_empty()) {
            m.ring(q.grid.place(c), 9.0, thick, WHITE);
        }
    }
    for (i, u) in q.units.iter().enumerate() {
        if !u.alive || !u.ours && !u.seen || u.bound && !seen_captive(q) {
            continue;
        }
        if u.ours {
            m.ring(u.at, if i == q.chosen { 17.0 } else { 14.0 }, if i == q.chosen { thick * 1.6 } else { thick * 0.7 }, if i == q.chosen { WHITE } else { GREY });
        } else {
            m.ring(u.at, 15.0, thick * 1.3, RED);
        }
    }
    if q.captive().map_or(false, |c| !q.units[c].bound) {
        m.ring(q.exit, 180.0, thick * 1.6, WHITE);
    }
    if q.throwing && !q.auto {
        let far = mine.metres(q.hover.at) <= rules::THROWS;
        m.ring([q.hover.at[0], q.hover.at[1], q.hover.at[2]], 3.0 * METRE, thick * 1.3, if far { WHITE } else { RED });
    }
    m.show(gpu, verts, 215);
}

// Has one of ours come near enough to see him?
fn seen_captive(q: &Squad) -> bool {
    match q.captive() {
        Some(c) => !q.units[c].bound || q.roofs || q.units.iter().any(|u| u.ours && u.alive && !u.bound && u.metres(q.units[c].at) < 14.0),
        None => false,
    }
}

// ---- over it

fn middle(gpu: &mut Gpu, x: i32, y: i32, text: i32, c: Color, words: &str) {
    gpu.hud_words(x - gpu.hud_words_width(text, words) / 2, y, text, c, 1.0, words);
}

fn ends(gpu: &mut Gpu, right: i32, y: i32, text: i32, c: Color, words: &str) {
    gpu.hud_words(right - gpu.hud_words_width(text, words), y, text, c, 1.0, words);
}

fn blood(gpu: &mut Gpu, x: i32, y: i32, w: i32, h: i32, u: &Unit, c: Color, on: Color) {
    let part = (u.hp / u.f.health).max(0.0).min(1.0);
    gpu.hud_panel(x, y, w, h, on, 0.55);
    gpu.hud_panel(x, y, ((w as f64 * part) as i32).max(if u.alive { 1 } else { 0 }), h, if part < 0.4 { RED } else { c }, 1.0);
}

// Words on a plate of their own, so that they can be read over anything.
fn plate(gpu: &mut Gpu, x: i32, y: i32, text: i32, lines: &[(String, Color)]) {
    let wide = lines.iter().map(|l| gpu.hud_words_width(text, &l.0)).max().unwrap_or(0);
    let step = 12 * text;
    gpu.hud_panel(x - 4 * text, y - 4 * text, wide + 8 * text, step * lines.len() as i32 + 3 * text, PLATE, 0.72);
    for (i, l) in lines.iter().enumerate() {
        gpu.hud_words(x, y + step * i as i32, text, l.1, 1.0, &l.0);
    }
}

fn many(n: i32, one: &str, more: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { more })
}

pub fn draw(gpu: &mut Gpu, game: &Game, q: &Squad, hud: &SurvHud, map: bool) {
    if map {
        return;
    }
    let (w, h) = (gpu.width(), gpu.height());
    let u = (h as f32 / 720.0).max(0.7);
    let text = size(14.0 * u);
    match q.phase {
        Phase::Brief => {
            if q.kit.is_some() {
                kit(gpu, game, q, hud);
            } else {
                brief(gpu, q, u, text);
            }
            return;
        }
        Phase::Over(won) => {
            over(gpu, q, won, u, text);
            return;
        }
        _ => {}
    }
    heads(gpu, q, u, text);
    let edge = (EDGE * u) as i32;
    // what is to be done
    let y = (18.0 * u) as i32;
    let bound = q.captive().map_or(false, |c| q.units[c].bound);
    let down = q.units.iter().filter(|e| !e.ours && !e.alive).count();
    plate(gpu, edge, y, text, &[(String::from(if bound { "Find Linnet in the barracks" } else { "Bring Linnet back to the truck" }), WHITE), (format!("{} of them down", down), GREY)]);
    // whose turn it is
    let (what, c) = match q.phase {
        Phase::Ours => (String::from("Your turn"), WHITE),
        Phase::Theirs => (String::from("Their turn"), RED),
        Phase::Stopped => (format!("{} may act first", q.units[q.chosen].f.name), WHITE),
        _ => (String::new(), WHITE),
    };
    if q.in_turns() {
        let round = format!("Round {}", q.round);
        let long = gpu.hud_words_width(ink::big(text), &what).max(gpu.hud_words_width(text, &round));
        gpu.hud_panel(w / 2 - long / 2 - 10 * text, (10.0 * u) as i32, long + 20 * text, (8.0 * u) as i32 + 26 * text, PLATE, 0.72);
        middle(gpu, w / 2, (18.0 * u) as i32, ink::big(text), c, &what);
        middle(gpu, w / 2, (18.0 * u) as i32 + 7 * ink::big(text) + 3 * text, text, GREY, &round);
    }
    if q.told_for > 0.0 {
        let long = gpu.hud_words_width(text, &q.told);
        plate(gpu, w / 2 - long / 2, (78.0 * u) as i32, text, &[(q.told.clone(), if q.bad { RED } else { WHITE })]);
    }
    // (the panel's own size: it has to fit a narrow picture)
    let own = scale(q.view.size) as f32;
    let own_text = size(14.0 * own);
    cards(gpu, q, hud, own, own_text);
    if q.auto {
        keys_at(gpu, h - (6.0 * u) as i32, u, 0.9, &["W A S D", "look round", "Q E", "turn", "Wheel", "nearer", "V", "roofs"]);
    } else {
        chosen(gpu, q, hud, own, own_text);
        buttons(gpu, q, own, own_text);
        if !q.in_turns() {
            // until somebody is seen there is time to learn how one looks round
            keys_at(gpu, q.card_place(0).y - (8.0 * u) as i32, u, 0.9, &["Click", "go", "Shift click", "all go", "W A S D", "look round", "Q E", "turn", "Wheel", "nearer"]);
        }
    }
    if !q.auto {
        pointer(gpu, game, q, u, text);
    }
}

// Names, blood, numbers and words over the heads.
fn heads(gpu: &mut Gpu, q: &Squad, u: f32, text: i32) {
    let small = size(12.0 * u);
    for (i, k) in q.units.iter().enumerate() {
        if !k.alive || !k.ours && !k.seen || k.bound && !seen_captive(q) {
            // where somebody was seen last
            if let (true, false, false, Some(at)) = (k.alive, k.ours, k.seen, k.last) {
                if let (true, Some(p)) = (q.in_turns(), q.view.seen([at[0], at[1], at[2] + 40.0])) {
                    middle(gpu, p[0] as i32, p[1] as i32, text, RED, "?");
                }
            }
            continue;
        }
        let up = if k.low { 52.0 } else { 74.0 };
        if let Some(p) = q.view.seen([k.at[0], k.at[1], k.at[2] + up]) {
            let (x, y) = (p[0] as i32, p[1] as i32);
            let (wide, high) = ((34.0 * u) as i32, ((3.0 * u) as i32).max(2));
            blood(gpu, x - wide / 2, y, wide, high, k, if k.ours { WHITE } else { RED }, PLATE);
            if k.bound {
                middle(gpu, x, y - 11 * small, small, WHITE, "Linnet");
            } else if i == q.chosen && k.said_for <= 0.0 {
                middle(gpu, x, y - 11 * small, small, WHITE, k.f.name);
            }
            if k.said_for > 0.0 && !k.said.is_empty() {
                let long = gpu.hud_words_width(small, &k.said);
                gpu.hud_panel(x - long / 2 - 4 * small, y - 16 * small, long + 8 * small, 13 * small, PLATE, 0.72);
                middle(gpu, x, y - 13 * small, small, if k.ours { WHITE } else { SOFT }, &k.said);
            }
        }
    }
    for n in q.numbers.iter() {
        if let Some(p) = q.view.seen([n.at[0], n.at[1], n.at[2] + 40.0 + 26.0 * n.age]) {
            middle(gpu, p[0] as i32, (p[1] as i32 - 8 * text).max((100.0 * u) as i32), ink::big(text), if n.bad { RED } else { WHITE }, &n.text);
        }
    }
}

// Those at the bottom: a face, a name, blood, points and rounds.
fn cards(gpu: &mut Gpu, q: &Squad, hud: &SurvHud, u: f32, text: i32) {
    let small = size(12.0 * u);
    let pad = (8.0 * u) as i32;
    for (n, i) in q.cards().iter().enumerate() {
        let (i, r) = (*i, q.card_place(n));
        let k = &q.units[i];
        let picked = i == q.chosen;
        let (back, c, soft) = if picked { (WHITE, PLATE, PLATE) } else if k.alive { (PLATE, WHITE, GREY) } else { (PLATE, DIM, DIM) };
        gpu.hud_panel(r.x, r.y, r.w, r.h, back, if picked { 0.95 } else if q.hover.spot == Some(Spot::Card(i)) { 0.92 } else { 0.76 });
        let face = Rect { x: r.x, y: r.y, w: (56.0 * u) as i32, h: r.h };
        gpu.hud_panel(face.x, face.y, face.w, face.h, DIM, if k.alive { 0.55 } else { 0.2 });
        if let (true, Some(p)) = (k.alive, hud.faces.get(i)) {
            p.head(gpu, face);
        }
        let (x, right) = (r.x + face.w + pad, r.x + r.w - pad);
        gpu.hud_words(x, r.y + pad, text, c, 1.0, k.f.name);
        if !k.alive {
            gpu.hud_words(x, r.y + r.h - pad - 7 * small, small, RED, 1.0, "Dead");
            continue;
        }
        ends(gpu, right, r.y + pad, text, soft, &format!("{}", if q.in_turns() { k.ap } else { i as i32 + 1 }));
        let (wide, thin) = (right - x, ((4.0 * u) as i32).max(3));
        let line = r.y + pad + 11 * text;
        blood(gpu, x, line, wide, thin, k, c, if picked { GREY } else { DIM });
        if q.in_turns() {
            // one notch a point
            let most = k.f.points().max(k.ap).max(1);
            let y = line + thin + ((4.0 * u) as i32).max(3);
            for p in 0..most {
                let (from, to) = (x + wide * p / most, x + wide * (p + 1) / most);
                gpu.hud_panel(from, y, (to - from - (u as i32).max(1)).max(1), thin, if p < k.ap { c } else { DIM }, if p < k.ap { 1.0 } else { 0.4 });
            }
        }
        let foot = r.y + r.h - pad - 7 * small;
        gpu.hud_words(x, foot, small, if k.bleeds { RED } else { soft }, 1.0, if k.bleeds { "Bleeds" } else if k.low { "Low" } else { k.f.trade });
        if k.f.gun.is_some() && (k.loaded == 0 || k.bleeds || k.low) {
            ends(gpu, right, foot, small, if k.loaded == 0 { RED } else { soft }, if k.loaded == 0 { "Empty" } else { "" });
        }
    }
}

// What the chosen one holds and how the next shot would be.
fn chosen(gpu: &mut Gpu, q: &Squad, hud: &SurvHud, u: f32, text: i32) {
    let k = &q.units[q.chosen];
    // (what they were given, or what they took from the truck)
    let held = (0..item::WORDS.len()).map(|i| i as item::ItemId).find(|i| weapon::def(k.weapon).gun && item::def(*i).weapon == k.weapon);
    let gun = match held {
        Some(g) if k.alive && k.f.gun.is_some() => g,
        _ => return,
    };
    let r = q.gun_place();
    let (small, pad) = (size(12.0 * u), (8.0 * u) as i32);
    gpu.hud_panel(r.x, r.y, r.w, r.h, PLATE, 0.76);
    let picture = Rect { x: r.x + pad, y: r.y + pad / 2, w: r.w * 42 / 100, h: r.h - pad };
    if let Some(p) = &hud.pics {
        p.item_within(gpu, gun, picture, r.h, 1.0);
    }
    let x = picture.x + picture.w + pad;
    gpu.hud_words(x, r.y + pad, text, WHITE, 1.0, &ink::capital(weapon::def(k.weapon).name));
    let how = match (k.burst && rules::bursts(k.weapon), k.aims) {
        (true, 0) => "Burst, from the hip",
        (true, 1) => "Burst, aimed",
        (true, _) => "Burst, aimed well",
        (false, 0) => "From the hip",
        (false, 1) => "Aimed",
        (false, 2) => "Aimed well",
        _ => "Aimed long",
    };
    gpu.hud_words(x, r.y + pad + 12 * text, small, SOFT, 1.0, how);
    let foot = r.y + r.h - pad - 7 * small;
    gpu.hud_words(x, foot, small, if k.loaded == 0 { RED } else { WHITE }, 1.0, &many(k.loaded as i32, "round", "rounds"));
    ends(gpu, r.x + r.w - pad, foot, small, GREY, &format!("{} more", k.spare));
}

fn buttons(gpu: &mut Gpu, q: &Squad, u: f32, text: i32) {
    let small = size(12.0 * u);
    let pad = (7.0 * u) as i32;
    for (n, b) in q.buttons().iter().enumerate() {
        let r = q.button_place(n);
        let over = q.hover.spot == Some(Spot::Button(n));
        let (back, c, soft) = if b.on || over && b.can { (WHITE, PLATE, PLATE) } else { (PLATE, if b.can { WHITE } else { DIM }, if b.can { GREY } else { DIM }) };
        gpu.hud_panel(r.x, r.y, r.w, r.h, back, if b.on || over { 0.95 } else if b.can { 0.76 } else { 0.5 });
        gpu.hud_words(r.x + pad, r.y + pad, text, c, 1.0, b.name);
        let foot = r.y + r.h - pad + small - 7 * small;
        gpu.hud_words(r.x + pad, foot, small, soft, 1.0, b.word);
        if b.price > 0 {
            ends(gpu, r.x + r.w - pad, foot, small, c, &format!("{}", b.price));
        }
    }
}

// What a click would do here, and what it costs.
fn pointer(gpu: &mut Gpu, _game: &Game, q: &Squad, u: f32, text: i32) {
    let p = q.view.pointer;
    let (x, y) = (p[0] as i32, p[1] as i32);
    if !q.view.system {
        let (l, t) = ((9.0 * u) as i32, ((2.0 * u) as i32).max(1));
        for (dx, dy, a, b) in [(-l, 0, l - 3 * t, t), (3 * t, 0, l - 3 * t, t), (0, -l, t, l - 3 * t), (0, 3 * t, t, l - 3 * t)] {
            gpu.hud_panel(x + dx, y + dy, a, b, WHITE, 1.0);
        }
    }
    if let Some(s) = q.hover.spot {
        if let Spot::Button(n) = s {
            if let Some(b) = q.buttons().get(n) {
                let long = gpu.hud_words_width(text, &b.tip);
                let x = x.min(gpu.width() - long - 8 * text).max(8 * text);
                plate(gpu, x, q.card_place(0).y - 14 * text, text, &[(b.tip.clone(), SOFT)]);
            }
        }
        return;
    }
    if !q.orders(q.chosen) {
        return;
    }
    let k = &q.units[q.chosen];
    let turns = q.in_turns();
    let points = |n: i32| (many(n, "point", "points"), if turns && n > k.ap { RED } else { SOFT });
    let mut lines: Vec<(String, Color)> = Vec::new();
    if q.throwing {
        let far = k.metres(q.hover.at);
        lines.push((String::from("Throw"), if far > rules::THROWS { RED } else { WHITE }));
        lines.push(points(rules::THROW));
    } else if let Some(j) = q.hover.unit {
        let o = &q.units[j];
        if o.ours && o.bound && seen_captive(q) {
            lines.push((String::from("Cut Linnet loose"), WHITE));
            lines.push(points(rules::FREE));
        } else if o.ours {
            lines.push((String::from(o.f.name), WHITE));
        } else if k.f.gun.is_some() {
            if q.hover.odds <= 0.0 {
                lines.push((String::from("No line of fire"), RED));
                if let Some(m) = o.seer.filter(|m| *m != q.chosen) {
                    lines.push((format!("{} sees them", q.units[m].f.name), WHITE));
                }
            } else {
                lines.push((format!("{}  {:.0} %", o.f.name, q.hover.odds * 100.0), WHITE));
                if k.loaded == 0 {
                    lines.push((String::from("Reload first"), RED));
                }
            }
            lines.push((format!("{:.0} m", k.metres(o.at)), SOFT));
            lines.push(points(rules::shot(k.weapon, k.aims, k.burst && rules::bursts(k.weapon))));
        }
    } else if turns && !q.hover.way.is_empty() {
        lines.push(points(q.hover.cost));
    }
    if !lines.is_empty() {
        let wide = lines.iter().map(|l| gpu.hud_words_width(text, &l.0)).max().unwrap_or(0);
        let off = (18.0 * u) as i32;
        let x = if x + off + wide + 8 * text > gpu.width() { x - off - wide } else { x + off };
        plate(gpu, x, y + off, text, &lines);
    }
}

// "AK-47, red dot, suppressor".
fn carries(k: &Unit) -> String {
    let mut s = ink::capital(weapon::def(k.weapon).name);
    for p in k.parts.iter() {
        if let Some(p) = p {
            s.push_str(", ");
            s.push_str(&item::def(*p).name.to_lowercase());
        }
    }
    s
}

// A button before they go: its key small under its name.
fn choice(gpu: &mut Gpu, q: &Squad, r: Rect, name: &str, key: &str, u: f32, text: i32) {
    let over = inside(&r, q.view.pointer);
    let pad = (7.0 * u) as i32;
    let small = size(12.0 * u);
    gpu.hud_panel(r.x, r.y, r.w, r.h, if over { WHITE } else { DIM }, if over { 0.95 } else { 0.45 });
    gpu.hud_words(r.x + pad, r.y + pad, text, if over { PLATE } else { WHITE }, 1.0, name);
    gpu.hud_words(r.x + pad, r.y + r.h - pad - 6 * small, small, if over { PLATE } else { GREY }, 1.0, key);
}

// One bag open in survival's window, and beside it the four, to go from one to the next.
fn kit(gpu: &mut Gpu, game: &Game, q: &Squad, hud: &SurvHud) {
    if let Some(s) = &game.survival {
        hud.inventory(gpu, game, s, &crate::survhud::Layout::new(gpu.width(), gpu.height()));
    }
    gpu.hud_top(); // (a window full of things leaves no room for four faces)
    let u = scale(q.view.size) as f32;
    let (text, small, pad) = (size(14.0 * u), size(12.0 * u), (8.0 * u) as i32);
    let head = q.kit_place(0);
    gpu.hud_words(head.x, head.y - 10 * text, text, WHITE, 1.0, "Squad");
    for (n, i) in q.cards().iter().enumerate() {
        let (k, r) = (&q.units[*i], q.kit_place(n));
        let picked = q.kit == Some(*i);
        let (c, soft) = if picked { (PLATE, PLATE) } else { (WHITE, GREY) };
        gpu.hud_panel(r.x, r.y, r.w, r.h, if picked { WHITE } else { DIM }, if picked { 0.95 } else if inside(&r, q.view.pointer) { 0.6 } else { 0.35 });
        let face = Rect { x: r.x, y: r.y, w: (56.0 * u) as i32, h: r.h };
        gpu.hud_panel(face.x, face.y, face.w, face.h, DIM, 0.55);
        if let Some(p) = hud.faces.get(*i) {
            p.head(gpu, face);
        }
        let x = r.x + face.w + pad;
        gpu.hud_words(x, r.y + pad, text, c, 1.0, k.f.name);
        ends(gpu, r.x + r.w - pad, r.y + pad, text, soft, &format!("{}", n + 1));
        gpu.hud_words(x, r.y + pad + 12 * text, small, soft, 1.0, k.f.trade);
        let gun = ink::capital(weapon::def(k.weapon).name);
        let parts = k.parts.iter().filter(|p| p.is_some()).count();
        gpu.hud_words(x, r.y + r.h - pad - 7 * small, small, soft, 1.0, &if parts > 0 { format!("{} +{}", gun, parts) } else { gun });
    }
    choice(gpu, q, q.kit_place(4), "Done", "I", u, text);
    // (the window's pointer lies under the cards)
    if !q.view.system {
        let (x, y, t) = (q.view.pointer[0] as i32, q.view.pointer[1] as i32, ((2.0 * u) as i32).max(1));
        if x >= head.x {
            gpu.hud_panel(x - 3 * t, y, 7 * t, t, WHITE, 1.0);
            gpu.hud_panel(x, y - 3 * t, t, 7 * t, WHITE, 1.0);
        }
    }
}

fn brief(gpu: &mut Gpu, q: &Squad, u: f32, text: i32) {
    let place = q.brief_place();
    let (x, mut y) = (place.x, place.y);
    gpu.hud_panel(x, y, place.w, place.h, PLATE, 0.86);
    let pad = (28.0 * u) as i32;
    // (a low picture: words a step smaller, or they run over the buttons)
    let text = if 175 * text + pad > q.brief_button(0).y - y { (text - 1).max(1) } else { text };
    y += pad;
    gpu.hud_words(x + pad, y, ink::big(text), WHITE, 1.0, "Dead signal");
    y += 24 * text;
    for l in ["Major Krol holds the old base with ten men and one radio engineer,", "Linnet, tied up in the north barracks. Get in, cut Linnet loose and", "bring them back to the truck. The south gate is open, and there is", "a gap in the north wall.", "", "You go where you like until somebody sees somebody. Then it goes in", "turns: walking, aiming and shooting take points."] {
        gpu.hud_words(x + pad, y, text, SOFT, 1.0, l);
        y += 13 * text;
    }
    y += 8 * text;
    for k in q.units.iter().filter(|k| k.ours && k.f.gun.is_some()) {
        gpu.hud_words(x + pad, y, text, WHITE, 1.0, k.f.name);
        gpu.hud_words(x + pad + (100.0 * u) as i32, y, text, SOFT, 1.0, k.f.trade);
        gpu.hud_words(x + pad + (250.0 * u) as i32, y, text, SOFT, 1.0, &carries(k));
        y += 13 * text;
    }
    let own = scale(q.view.size) as f32;
    choice(gpu, q, q.brief_button(0), "Equip the squad", "I", own, size(14.0 * own));
    choice(gpu, q, q.brief_button(1), "Go", "Enter", own, size(14.0 * own));
}

fn over(gpu: &mut Gpu, q: &Squad, won: bool, u: f32, text: i32) {
    let (w, h) = (gpu.width(), gpu.height());
    let rows = q.units.iter().filter(|k| k.ours).count() as i32;
    let (wide, high) = ((460.0 * u) as i32, (150.0 * u) as i32 + 13 * text * (rows + 1));
    let (x, y0) = ((w - wide) / 2, (h - high) / 2);
    gpu.hud_panel(x, y0, wide, high, PLATE, 0.86);
    let pad = (28.0 * u) as i32;
    banner(gpu, y0 as f32 + pad as f32 + 8.0 * u, 26.0 * u, if won { WHITE } else { RED }, if won { "Linnet is out" } else { "The job is lost" });
    let mut y = y0 + pad + (30.0 * u) as i32;
    let why = if won {
        format!("{} rounds, {} of them down", q.rounds, q.units.iter().filter(|k| !k.ours && !k.alive).count())
    } else if q.captive().map_or(true, |c| !q.units[c].alive) {
        String::from("Linnet is dead")
    } else {
        String::from("None of the four is left")
    };
    middle(gpu, w / 2, y, text, SOFT, &why);
    y += 24 * text;
    for k in q.units.iter().filter(|k| k.ours) {
        gpu.hud_words(x + pad, y, text, if k.alive { WHITE } else { DIM }, 1.0, k.f.name);
        let state = if !k.alive { "Dead" } else if k.bound { "Still there" } else if k.hp < 0.4 * k.f.health { "Badly hurt" } else if k.hp < 0.9 * k.f.health { "Hurt" } else { "Well" };
        gpu.hud_words(x + pad + (130.0 * u) as i32, y, text, if k.alive { SOFT } else { RED }, 1.0, state);
        if k.f.gun.is_some() {
            ends(gpu, x + wide - pad, y, text, SOFT, &many(k.kills as i32, "kill", "kills"));
        }
        y += 13 * text;
    }
    prompt(gpu, y0 + high - pad / 2, u, "Enter", "once more");
}
