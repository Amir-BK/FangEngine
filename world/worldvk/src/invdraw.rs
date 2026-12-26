// invdraw - the inventory window on the screen: what worldlib's invwin lays out, with the pictures of invpics. It draws from the
// View alone, as invwin decides from it alone. Green, yellow and red under what is carried are what the rules answer
// (invwin::verdict): it would go there, it would join a stack or change places, nothing would happen.

use fang::color::Color;
use fangvk::gpu::Gpu;
use survival::bag::{self, Cell, Verdict, FITTED, HANDS};
use survival::fit;
use survival::item::{self, ItemId, Kind};
use survival::weapon;
use worldlib::invwin::{drop_verdict, key_verdict, verdict, Goes, Held, Layout, Pane, Rect, Spot, Tile, View, Window, LEFT, MIDDLE, OF_CONTAINER, RIGHT};

use crate::invpics::Pictures;
use crate::screen::WHITE;
use crate::survhud_draw::{does, pointer, titled};

const GREY: Color = Color { r: 200, g: 200, b: 200 };
const DIM: Color = Color { r: 140, g: 140, b: 146 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };
const GREEN: Color = Color { r: 70, g: 200, b: 90 };
const YELLOW: Color = Color { r: 232, g: 196, b: 40 };
const RED: Color = Color { r: 224, g: 60, b: 50 };

// A panel, the part of it that is inside `clip`.
fn fill(gpu: &mut Gpu, r: Rect, clip: Rect, c: Color, alpha: f32) {
    let (x0, y0) = (r.x.max(clip.x), r.y.max(clip.y));
    let (x1, y1) = ((r.x + r.w).min(clip.x + clip.w), (r.y + r.h).min(clip.y + clip.h));
    if x1 > x0 && y1 > y0 {
        gpu.hud_panel(x0, y0, x1 - x0, y1 - y0, c, alpha);
    }
}

fn edge(gpu: &mut Gpu, r: Rect, t: i32, clip: Rect, c: Color, alpha: f32) {
    fill(gpu, Rect::new(r.x, r.y, r.w, t), clip, c, alpha);
    fill(gpu, Rect::new(r.x, r.y + r.h - t, r.w, t), clip, c, alpha);
    fill(gpu, Rect::new(r.x, r.y + t, t, r.h - 2 * t), clip, c, alpha);
    fill(gpu, Rect::new(r.x + r.w - t, r.y + t, t, r.h - 2 * t), clip, c, alpha);
}

fn shrink(r: Rect, by: i32) -> Rect {
    Rect::new(r.x + by, r.y + by, r.w - 2 * by, r.h - 2 * by)
}

// The largest font pixel up to `scale` at which the words are no wider than `width`.
fn fitting(gpu: &Gpu, scale: i32, text: &str, width: i32) -> i32 {
    let mut s = scale;
    while s > 1 && gpu.hud_label_width(s, text) > width {
        s -= 1;
    }
    s
}

// Words in lines no wider than `width`.
fn wrapped(gpu: &Gpu, scale: i32, text: &str, width: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let mut with = line.clone();
        if !with.is_empty() {
            with.push(' ');
        }
        with.push_str(word);
        if !line.is_empty() && gpu.hud_label_width(scale, &with) > width {
            lines.push(line);
            line = word.to_string();
        } else {
            line = with;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn count_words(gpu: &mut Gpu, l: &Layout, r: Rect, count: u16, clip: Rect, alpha: f32) {
    if count < 2 {
        return;
    }
    let n = count.to_string();
    let scale = if r.w >= l.cell * 2 { l.text } else { l.small };
    let x = r.x + r.w - gpu.hud_label_width(scale, &n) - 3;
    let y = r.y + r.h - 7 * scale - 3;
    if y >= clip.y && y + 7 * scale <= clip.y + clip.h {
        gpu.hud_label(x, y, scale, WHITE, alpha, &n);
    }
}

// A thing in its cells: a ground to stand on, its picture, its count.
fn thing(gpu: &mut Gpu, l: &Layout, pics: &Pictures, r: Rect, what: ItemId, count: u16, turned: bool, clip: Rect, alpha: f32) {
    fill(gpu, shrink(r, 1), clip, WHITE, 0.15 * alpha);
    edge(gpu, shrink(r, 1), 1, clip, WHITE, 0.22 * alpha);
    pics.item(gpu, what, shrink(r, (l.cell / 10).max(2)), turned, alpha, (clip.y, clip.y + clip.h));
    count_words(gpu, l, r, count, clip, alpha);
}

// Is `held` the thing that is named by this spot?
fn is_held(held: Option<Held>, spot: Spot) -> bool {
    held.map_or(false, |h| h.from == spot)
}

fn pane(gpu: &mut Gpu, l: &Layout, pics: &Pictures, view: &View, p: Pane, held: Option<Held>) {
    let clip = l.views[p.column as usize];
    if p.body() {
        let hands = p.place == HANDS;
        fill(gpu, p.at, clip, BLACK, 0.35);
        fill(gpu, p.at, clip, WHITE, if hands { 0.14 } else { 0.08 });
        edge(gpu, p.at, if hands { (l.cell / 12).max(2) } else { 1 }, clip, WHITE, if hands { 0.75 } else { 0.28 });
        if let Some(e) = view.thing(Cell::on(p.place)) {
            let faint = is_held(held, Spot::Cell(Cell::on(p.place)));
            let alpha = if faint { 0.3 } else { 1.0 };
            pics.item_within(gpu, e.item, shrink(p.at, (l.cell / 8).max(3)), l.cell * 3 / 2, alpha);
            count_words(gpu, l, p.at, e.count, clip, alpha);
        }
        return;
    }
    if p.place == FITTED {
        gun_places(gpu, l, pics, view, p, held, clip);
        return;
    }
    for y in 0..p.rows {
        for x in 0..p.cols {
            let r = p.cells(x, y, 1, 1);
            fill(gpu, shrink(r, 1), clip, WHITE, 0.07);
        }
    }
    edge(gpu, p.at, 1, clip, WHITE, 0.3);
}

// The places of the gun in the hands: what is on it, the name of an empty place, and one the gun does not have drawn closed.
fn gun_places(gpu: &mut Gpu, l: &Layout, pics: &Pictures, view: &View, p: Pane, held: Option<Held>, clip: Rect) {
    let w = match view.gun_in_hands() {
        Some(w) => w,
        None => return,
    };
    for x in 0..p.cols {
        let r = p.cells(x, 0, 1, 1);
        let inner = shrink(r, 1);
        if !fit::has(w, x as usize) {
            fill(gpu, inner, clip, BLACK, 0.55);
            edge(gpu, inner, 1, clip, WHITE, 0.1);
            // (a bar across it: shut)
            let bar = (l.cell / 8).max(2);
            fill(gpu, Rect::new(r.x + r.w / 4, r.y + (r.h - bar) / 2, r.w / 2, bar), clip, WHITE, 0.16);
            continue;
        }
        fill(gpu, inner, clip, BLACK, 0.35);
        fill(gpu, inner, clip, WHITE, 0.08);
        edge(gpu, inner, 1, clip, WHITE, 0.45);
        let cell = Cell::new(FITTED, x, 0);
        match view.thing(cell) {
            Some(e) => {
                let alpha = if is_held(held, Spot::Cell(cell)) { 0.3 } else { 1.0 };
                pics.item_within(gpu, e.item, shrink(r, (l.cell / 8).max(3)), l.cell, alpha);
            }
            None => {
                let words = fit::SLOT_WORDS[x as usize];
                let s = fitting(gpu, l.small, words, r.w - 4);
                let wide = gpu.hud_label_width(s, words);
                if wide <= r.w - 4 {
                    gpu.hud_label(r.x + (r.w - wide) / 2, r.y + (r.h - 7 * s) / 2, s, DIM, 1.0, words);
                } else if let Some(part) = fit::usual(w, x as usize) {
                    // (no room for its name: faintly, what goes there)
                    pics.item_within(gpu, part, shrink(r, (l.cell / 8).max(3)), l.cell, 0.3);
                }
            }
        }
    }
}

// The things that lie in a pane's grid.
fn contents(gpu: &mut Gpu, l: &Layout, pics: &Pictures, view: &View, p: Pane, held: Option<Held>) {
    if p.body() || p.place == FITTED {
        return;
    }
    let clip = l.views[p.column as usize];
    let (list, of) = match view.shown_in(p.place) {
        Some(o) => (o.cargo, bag::INSIDE),
        None => (view.list, p.place),
    };
    for e in list.iter() {
        if e.place != of {
            continue;
        }
        let (w, h) = bag::shape(e.item, e.turned);
        let r = p.cells(e.x, e.y, w, h);
        let alpha = if is_held(held, Spot::Cell(Cell::new(p.place, e.x, e.y))) { 0.3 } else { 1.0 };
        thing(gpu, l, pics, r, e.item, e.count, e.turned, clip, alpha);
    }
}

fn heads(gpu: &mut Gpu, l: &Layout) {
    for h in l.heads.iter() {
        let clip = l.views[h.column as usize];
        let scale = if h.place { l.small } else { l.text };
        if h.at.y < clip.y || h.at.y + 7 * scale > clip.y + clip.h {
            continue;
        }
        if h.place {
            let s = fitting(gpu, scale, &h.words, h.at.w);
            gpu.hud_label(h.at.x, h.at.y + 1, s, GREY, 1.0, &h.words);
            continue;
        }
        let note = if h.note.is_empty() { 0 } else { gpu.hud_label_width(l.small, &h.note) + 2 * l.small };
        let s = fitting(gpu, scale, &h.words, h.at.w - note - 4);
        fill(gpu, Rect::new(h.at.x, h.at.y + 1, h.at.w, h.at.h - 3), clip, WHITE, 0.1);
        gpu.hud_label(h.at.x + 3, h.at.y + (h.at.h - 7 * s) / 2, s, WHITE, 1.0, &h.words);
        if note > 0 {
            gpu.hud_label(h.at.x + h.at.w - note, h.at.y + (h.at.h - 7 * l.small) / 2, l.small, GREY, 1.0, &h.note);
        }
    }
}

// The head of a shown garment's section: its picture, its name, the cells used of all; the "take all" at its right end is drawn with the
// others.
fn section_head(gpu: &mut Gpu, l: &Layout, pics: &Pictures, t: Tile, clip: Rect, alpha: f32) {
    let all = match t.spot {
        Spot::Near(_) => l.views[LEFT as usize].x + l.views[LEFT as usize].w - t.at.x,
        _ => t.at.w,
    };
    fill(gpu, Rect::new(t.at.x, t.at.y + 1, all, t.at.h - 2), clip, WHITE, 0.13);
    let side = t.at.h - 2;
    pics.item_within(gpu, t.item, Rect::new(t.at.x + 1, t.at.y + 1, side, side), side, alpha);
    if t.at.y < clip.y || t.at.y + 7 * l.text > clip.y + clip.h {
        return;
    }
    let note = format!("{}/{}", t.used, t.cells);
    let wide = gpu.hud_label_width(l.small, &note);
    let x = t.at.x + side + 2 * l.small + 2;
    let words = item::def(t.item).name;
    let s = fitting(gpu, l.text, words, t.at.x + t.at.w - x - wide - 4 * l.small);
    gpu.hud_label(x, t.at.y + (t.at.h - 7 * s) / 2, s, WHITE, alpha, words);
    gpu.hud_label(t.at.x + t.at.w - wide - 2 * l.small, t.at.y + (t.at.h - 7 * l.small) / 2, l.small, GREY, alpha, &note);
}

fn scrollbar(gpu: &mut Gpu, l: &Layout, win: &Window, k: usize, all: Rect) {
    let most = l.most(k);
    if most <= 0 {
        return;
    }
    let v = l.views[k + 1];
    let wide = (l.cell / 9).max(3);
    let x = v.x + v.w + 2;
    let long = ((v.h as i64 * v.h as i64) / (v.h + most) as i64) as i32;
    let at = (((v.h - long) as i64 * win.scroll[k].max(0).min(most) as i64) / most as i64) as i32;
    fill(gpu, Rect::new(x, v.y, wide, v.h), all, WHITE, 0.1);
    fill(gpu, Rect::new(x, v.y + at, wide, long.max(8)), all, WHITE, 0.55);
}

// What the info says of the marked thing.
fn told(view: &View, spot: Spot) -> Option<(ItemId, u16)> {
    match spot {
        Spot::Cell(c) => view.thing(view.named(c)).map(|e| (e.item, e.count)),
        Spot::Near(id) => view.near_of(id).map(|t| (t.item, t.count)),
        Spot::Found(i) => match view.found {
            Some(f) if i < f.items.len() => Some((f.items[i].item, f.items[i].count)),
            _ => None,
        },
        _ => None,
    }
}

// What a part does, in a few words.
fn part_does(what: ItemId) -> &'static str {
    match what {
        item::SUPPRESSOR => "Shots are heard far less, no flash",
        item::MUFFLER => "Shots are heard less and stray a little, no flash",
        item::RED_DOT => "A dot to aim by, a steadier gun",
        item::SCOPE => "A scope to aim by",
        item::FOREGRIP => "Climbs and spreads less, a little steadier",
        item::BIPOD => "Lying down: far steadier, climbs less",
        item::BIG_MAGAZINE => "Half as many rounds again, slower to reload",
        _ => "Fitted to a gun",
    }
}

// What a thing does, in a line: where parts are fitted, a gun's magazine follows what is on it, one in the bag names that, and a part says
// what it does and whether it goes on the gun in the hands.
fn said_of(view: &View, what: ItemId) -> String {
    let smith = match view.gun {
        Some(s) => s,
        None => return does(what),
    };
    let d = item::def(what);
    if d.kind == Kind::Part {
        let mut line = part_does(what).to_string();
        if let Some(w) = view.gun_in_hands() {
            line.push_str(if fit::fits(w, what) { ". Goes on the " } else { ". Does not go on the " });
            line.push_str(weapon::def(w).name);
        }
        return line;
    }
    let w = d.weapon;
    if d.kind != Kind::Weapon || !weapon::def(w).gun {
        return does(what);
    }
    let on = smith.fitted.on(w);
    let mut line = format!("Gun, {} in the magazine, takes {}", fit::tuned(w, on, false).magazine, item::def(weapon::def(w).ammo).name);
    if view.gun_in_hands() == Some(w) {
        return line; // (what is on it is seen in the row under it)
    }
    let mut first = true;
    for part in on {
        if let Some(p) = part {
            line.push_str(if first { ". On it: " } else { ", " });
            line.push_str(item::def(p).name);
            first = false;
        }
    }
    line
}

fn info(gpu: &mut Gpu, l: &Layout, view: &View, spot: Spot) {
    let r = l.info;
    let (what, count) = match told(view, spot) {
        Some(t) => t,
        None => return,
    };
    let title = titled(what, count);
    let s = fitting(gpu, l.text, &title, r.w);
    let mut y = r.y;
    if y + 7 * s > r.y + r.h {
        return;
    }
    gpu.hud_label(r.x, y, s, WHITE, 1.0, &title);
    y += 11 * s;
    let mut facts = said_of(view, what);
    if let Spot::Near(id) = spot {
        if let Some(t) = view.near_of(id) {
            if t.cargo.len() > 0 {
                facts.push_str(&format!(" ({} inside)", t.cargo.len()));
            }
        }
    }
    let (w, h) = bag::shape(what, false);
    let size = format!(" - {} x {}", w, h);
    let mut lines = wrapped(gpu, l.small, &facts, r.w);
    // the size stays in one piece: where the last line has no room for it, it goes under it
    if let Some(last) = lines.pop() {
        let whole = format!("{}{}", last, size);
        if gpu.hud_label_width(l.small, &whole) > r.w {
            lines.push(last);
            lines.push(size.trim().to_string());
        } else {
            lines.push(whole);
        }
    }
    for line in lines.iter() {
        if y + 7 * l.small > r.y + r.h {
            break;
        }
        gpu.hud_label(r.x, y, l.small, GREY, 1.0, line);
        y += 10 * l.small;
    }
}

fn hint(view: &View, win: &Window) -> &'static str {
    if win.drag.is_some() {
        return "Let go to put down   R turn   Ctrl half   outside: drop";
    }
    if win.carry.is_some() {
        return "Arrows move   M put down   R turn   Ctrl half   I close";
    }
    // (beside a container E takes all of that, wherever the mark is)
    let loot = takes_all(view, win);
    if view.shared.is_some() {
        return shared_hint(view, win, loot);
    }
    match win.mark {
        Spot::Cell(c) if c.place == FITTED && view.thing(c).is_some() => "Click or Enter take off   M move   drag to a cell   X drop",
        Spot::Cell(c) if view.is_for_the_gun(c) => "Double click or Enter fit   drag to the gun   M move   X drop",
        Spot::Near(id) => {
            if view.shown_id(id).is_some() {
                if loot { "Double click or Enter take   M move   drag to a cell   I close" } else { "Double click or Enter take   M move   E take all   I close" }
            } else if view.near_of(id).map_or(false, |t| bag::grid(t.item).0 > 0) {
                "Click or Enter open   double click take   M move   I close"
            } else {
                "Click or Enter take   M move   drag to a cell   I close"
            }
        }
        Spot::Found(_) => "Click or Enter take   M move   E take all   I close",
        Spot::All(_) => "Enter or E take all   I close",
        _ => {
            if loot {
                "Enter use   M move   X drop   E take all   I close"
            } else {
                "Drag or M move   E use   R turn   X drop   I close"
            }
        }
    }
}

// Would E take all of something here: of the container, or of the section that the mark is in?
fn takes_all(view: &View, win: &Window) -> bool {
    view.found.is_some() || matches!(win.mark, Spot::Cell(c) if view.shown_in(c.place).is_some())
}

// The same in a shared world, where nothing can be eaten, drunk or bound up yet: what is used is taken in hand, clothes are worn.
fn shared_hint(view: &View, win: &Window, loot: bool) -> &'static str {
    match win.mark {
        Spot::Cell(c) => {
            let wear = view.thing(view.named(c)).map_or(false, |e| bag::is_clothing(e.item) && c.place != bag::slot(e.item));
            if loot {
                if wear { "Enter wear   M move   X drop   E take all   I close" } else { "Enter in hand   M move   X drop   E take all   I close" }
            } else if wear {
                "Drag or M move   E wear   R turn   X drop   I close"
            } else {
                "Drag or M move   E in hand   R turn   X drop   I close"
            }
        }
        Spot::Near(id) => {
            if view.shown_id(id).is_some() {
                "Double click or Enter take   M move   E take all   I close"
            } else if view.near_of(id).map_or(false, |t| bag::grid(t.item).0 > 0) {
                "Click or Enter open   double click take   M move   I close"
            } else {
                "Click or Enter take   M move   drag to a cell   I close"
            }
        }
        Spot::All(_) => "Enter or E take all   I close",
        _ => "M move   I close",
    }
}

// Where what is on its way would be put, in the colour of the answer.
fn target(gpu: &mut Gpu, l: &Layout, view: &View, win: &Window, held: &Held, half: bool) {
    let (spot, outside) = if win.drag.is_some() {
        (l.spot_at(win.px, win.py, true), !l.panel.has(win.px, win.py))
    } else {
        (Some(win.mark), false)
    };
    let n = if half { held.count / 2 + held.count % 2 } else { held.count };
    let (r, clip, answer) = match win.goes(view, held, spot, outside) {
        Some(Goes::Cell(to)) => {
            let p = match l.pane(to.place) {
                Some(p) => p,
                None => return,
            };
            let r = if p.body() {
                p.at
            } else {
                let (w, h) = if p.place == FITTED { (1, 1) } else { bag::shape(held.item, held.turned) };
                p.cells(to.x, to.y, w, h)
            };
            // (of a footprint that hangs over the grid's side, only the grid's own part is coloured)
            let v = l.views[p.column as usize];
            let (x0, y0) = (v.x.max(p.at.x), v.y.max(p.at.y));
            let inside = Rect::new(x0, y0, (v.x + v.w).min(p.at.x + p.at.w) - x0, (v.y + v.h).min(p.at.y + p.at.h) - y0);
            (r, inside, verdict(view, held, to, n))
        }
        Some(Goes::Key(k)) => (l.keys[k], l.keys[k], key_verdict(view, held)),
        Some(Goes::Ground) => (Rect::new(l.ground.x, l.ground.y, l.ground.w, l.ground.h), l.views[LEFT as usize], drop_verdict(view, held, n)),
        None => return,
    };
    let c = match answer {
        Verdict::Fits => GREEN,
        Verdict::Changes => YELLOW,
        Verdict::No => RED,
    };
    fill(gpu, shrink(r, 1), clip, c, 0.38);
    edge(gpu, r, (l.cell / 12).max(2), clip, c, 0.95);
}

// The window, over a darkened picture. `half`: Ctrl is held. `said`: what has just happened, in the place of the keys for as long as
// it is worth reading. `under`: what lies on the darkened picture, under what is carried (the hotbar).
pub fn draw<F: Fn(&mut Gpu)>(gpu: &mut Gpu, win: &Window, view: &View, l: &Layout, pics: &Pictures, half: bool, said: Option<&str>, under: F) {
    let all = Rect::new(0, 0, l.w, l.h);
    fill(gpu, all, all, BLACK, 0.66);
    under(gpu);
    let left = l.views[LEFT as usize];
    let right = l.views[RIGHT as usize];
    for (k, v) in [left, right].iter().enumerate() {
        let t = l.titles[k];
        let back = Rect::new(v.x - l.cell / 6, t.y - 2, v.w + l.cell / 3, v.y + v.h - t.y + 4);
        fill(gpu, back, all, BLACK, 0.55);
        let name = if k == 0 { "VICINITY" } else { "INVENTORY" };
        gpu.hud_label(t.x + 3, t.y + (t.h - 7 * l.text) / 2, l.text, WHITE, 1.0, name);
        fill(gpu, Rect::new(t.x, t.y + t.h - 2, t.w, 2), all, WHITE, 0.5);
    }
    // behind the figure and the places
    let mut back = Rect::new(l.figure.x, l.figure.y, l.figure.w, l.figure.h);
    for p in l.panes.iter() {
        if p.column == MIDDLE {
            let (x0, y0) = (back.x.min(p.at.x), back.y.min(p.at.y));
            back = Rect::new(x0, y0, (back.x + back.w).max(p.at.x + p.at.w) - x0, (back.y + back.h).max(p.at.y + p.at.h) - y0);
        }
    }
    fill(gpu, shrink(back, -l.cell / 4), all, BLACK, 0.5);
    let held = if win.drag.is_some() { win.drag } else { win.carry };
    pics.figure(gpu, l.figure);
    heads(gpu, l);
    for i in 0..l.panes.len() {
        pane(gpu, l, pics, view, l.panes[i], held);
    }
    for i in 0..l.panes.len() {
        contents(gpu, l, pics, view, l.panes[i], held);
    }
    // what lies about, and the container's things
    for &t in l.tiles.iter() {
        let alpha = if is_held(held, t.spot) { 0.3 } else { 1.0 };
        if t.head {
            section_head(gpu, l, pics, t, left, alpha);
            continue;
        }
        thing(gpu, l, pics, t.at, t.item, t.count, t.turned, left, alpha);
        if t.holds {
            // a garment with room: full or empty. (What is in one that a server has not told of yet is not known: no mark.)
            let d = (l.cell / 5).max(4);
            let mark = Rect::new(t.at.x + 3, t.at.y + 3, d, d);
            if t.full {
                fill(gpu, mark, left, WHITE, 0.9);
            } else if t.known {
                edge(gpu, mark, 1, left, WHITE, 0.9);
            }
        }
    }
    let empty_ground = view.near.is_empty();
    if empty_ground {
        let y = l.ground.y + l.title + 4;
        if y >= left.y && y + 7 * l.small <= left.y + left.h {
            gpu.hud_label(left.x + 3, y, l.small, DIM, 1.0, "nothing within reach");
        }
    }
    for &(place, a) in l.all.iter() {
        // (a section has one only while there is something in it; the container's also says that it is empty)
        let container = place == OF_CONTAINER;
        let none = container && view.found.map_or(true, |f| f.items.is_empty());
        if a.y >= left.y && a.y + a.h <= left.y + left.h {
            let words = if none {
                "empty"
            } else if container {
                "E  take all"
            } else {
                "take all"
            };
            if !none && win.by_mouse && a.has(win.px, win.py) {
                fill(gpu, a, left, WHITE, 0.2);
            }
            let x = if container { a.x + 3 } else { a.x + a.w - gpu.hud_label_width(l.text, words) - 3 };
            gpu.hud_label(x, a.y + (a.h - 7 * l.text) / 2, l.text, if none { DIM } else { WHITE }, 1.0, words);
        }
    }
    scrollbar(gpu, l, win, 0, all);
    scrollbar(gpu, l, win, 1, all);
    // the pointed and the marked thing
    let t = (l.cell / 14).max(2);
    if let Some(r) = l.rect_of(view, win.mark) {
        let column = l.column_of(win.mark);
        let clip = match win.mark {
            Spot::Key(_) => all,
            _ => l.views[column as usize],
        };
        edge(gpu, r, t, if column == MIDDLE { all } else { clip }, WHITE, 1.0);
    }
    if let Some(h) = held {
        target(gpu, l, view, win, &h, half);
    }
    info(gpu, l, view, held.map_or(win.mark, |h| h.from));
    let words = said.unwrap_or(hint(view, win));
    let s = fitting(gpu, l.small, words, l.foot.w - 6);
    fill(gpu, l.foot, all, BLACK, 0.55);
    gpu.hud_label(l.foot.x + (l.foot.w - gpu.hud_label_width(s, words)) / 2, l.foot.y + (l.foot.h - 7 * s) / 2, s, if said.is_some() { WHITE } else { GREY }, 1.0, words);
    // what is on its way, at its real size, and the pointer over everything
    if let Some(h) = held {
        let (w, high) = bag::shape(h.item, h.turned);
        let (w, high) = (w as i32 * l.cell, high as i32 * l.cell);
        let (x, y) = if win.drag.is_some() {
            (win.px - h.grab.0 as i32 * l.cell - l.cell / 2, win.py - h.grab.1 as i32 * l.cell - l.cell / 2)
        } else {
            let r = l.rect_of(view, win.mark).unwrap_or(l.panel);
            (r.x + l.cell / 3, r.y + l.cell / 3)
        };
        pics.item(gpu, h.item, shrink(Rect::new(x, y, w, high), 2), h.turned, 0.85, (0, l.h));
    }
    pointer(gpu, win.px, win.py, (l.cell / 24).max(1) + 1);
}
