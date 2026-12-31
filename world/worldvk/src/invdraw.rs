// invdraw - the inventory window on the screen: what worldlib's invwin lays out, with the pictures of invpics. It draws from the
// View alone, as invwin decides from it alone. What is chosen lies on white. Under what is carried is what the rules answer
// (invwin::verdict): white where it would go, with a rim where it would join a stack or change places, red where nothing would happen.

use fang::color::Color;
use fangvk::gpu::Gpu;
use survival::bag::{self, Cell, Verdict, FITTED};
use survival::fit;
use survival::item::{self, ItemId, Kind};
use survival::weapon;
use worldlib::invwin::{drop_verdict, key_verdict, verdict, Goes, Held, Layout, Pane, Rect, Spot, Tile, View, Window, LEFT, OF_CONTAINER, PLACE_WORDS};

use crate::invpics::Pictures;
use crate::ink::{capital, fitting, DIM, GREY, PLATE, RED, SOFT, WHITE};
use crate::screen;
use crate::survhud_draw::{does, pointer, titled};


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
        if !line.is_empty() && gpu.hud_words_width(scale, &with) > width {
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

fn count_words(gpu: &mut Gpu, l: &Layout, r: Rect, count: u16, clip: Rect, c: Color, alpha: f32) {
    if count < 2 {
        return;
    }
    let n = count.to_string();
    let scale = l.small;
    let x = r.x + r.w - gpu.hud_words_width(scale, &n) - 3;
    let y = r.y + r.h - 7 * scale - 3;
    if y >= clip.y && y + 7 * scale <= clip.y + clip.h {
        gpu.hud_words(x, y, scale, c, alpha, &n);
    }
}

// A thing in its cells: a ground to stand on, its picture, its count.
fn thing(gpu: &mut Gpu, l: &Layout, pics: &Pictures, r: Rect, what: ItemId, count: u16, turned: bool, clip: Rect, alpha: f32, lit: Option<Rect>) {
    let words = if lit == Some(r) {
        place(gpu, r, clip, lit)
    } else {
        fill(gpu, shrink(r, 1), clip, WHITE, 0.1 * alpha);
        WHITE
    };
    pics.item(gpu, what, shrink(r, (l.cell / 10).max(2)), turned, alpha, (clip.y, clip.y + clip.h));
    count_words(gpu, l, r, count, clip, words, alpha);
}

// Is `held` the thing that is named by this spot?
fn is_held(held: Option<Held>, spot: Spot) -> bool {
    held.map_or(false, |h| h.from == spot)
}

fn pane(gpu: &mut Gpu, l: &Layout, pics: &Pictures, view: &View, p: Pane, held: Option<Held>, lit: Option<Rect>) {
    let clip = l.views[p.column as usize];
    if p.body() {
        let ground = place(gpu, p.at, clip, lit);
        if let Some(e) = view.thing(Cell::on(p.place)) {
            let faint = is_held(held, Spot::Cell(Cell::on(p.place)));
            let alpha = if faint { 0.3 } else { 1.0 };
            pics.item_within(gpu, e.item, shrink(p.at, (l.cell / 8).max(3)), l.cell * 3 / 2, alpha);
            count_words(gpu, l, p.at, e.count, clip, if ground.r == PLATE.r { PLATE } else { WHITE }, alpha);
        } else {
            named_in(gpu, l, p.at, PLACE_WORDS[p.place as usize], ground);
        }
        return;
    }
    if p.place == FITTED {
        gun_places(gpu, l, pics, view, p, held, clip, lit);
        return;
    }
    for y in 0..p.rows {
        for x in 0..p.cols {
            let r = p.cells(x, y, 1, 1);
            place(gpu, r, clip, lit);
        }
    }
}

// The places of the gun in the hands: what is on it, the name of an empty place, and one the gun does not have hardly to be seen.
fn gun_places(gpu: &mut Gpu, l: &Layout, pics: &Pictures, view: &View, p: Pane, held: Option<Held>, clip: Rect, lit: Option<Rect>) {
    let w = match view.gun_in_hands() {
        Some(w) => w,
        None => return,
    };
    for x in 0..p.cols {
        let r = p.cells(x, 0, 1, 1);
        if !fit::has(w, x as usize) {
            fill(gpu, shrink(r, 1), clip, WHITE, 0.03);
            continue;
        }
        let ground = place(gpu, r, clip, lit);
        let cell = Cell::new(FITTED, x, 0);
        match view.thing(cell) {
            Some(e) => {
                let alpha = if is_held(held, Spot::Cell(cell)) { 0.3 } else { 1.0 };
                pics.item_within(gpu, e.item, shrink(r, (l.cell / 8).max(3)), l.cell, alpha);
            }
            None => {
                if !named_in(gpu, l, r, fit::SLOT_WORDS[x as usize], ground) {
                    if let Some(part) = fit::usual(w, x as usize) {
                        // (no room for its name: faintly, what goes there)
                        pics.item_within(gpu, part, shrink(r, (l.cell / 8).max(3)), l.cell, 0.3);
                    }
                }
            }
        }
    }
}

// The ground of a place or a cell: white under what is chosen. Answers the colour of words on it.
fn place(gpu: &mut Gpu, r: Rect, clip: Rect, lit: Option<Rect>) -> Color {
    let chosen = lit == Some(r);
    fill(gpu, shrink(r, 1), clip, WHITE, if chosen { 0.95 } else { 0.1 });
    if chosen { PLATE } else { GREY }
}

// The name of an empty place in its middle; answers whether there was room for it.
fn named_in(gpu: &mut Gpu, l: &Layout, r: Rect, name: &str, c: Color) -> bool {
    // (the shoulders' own word is too long for a place)
    let words = if name.starts_with("shoulder") { "Sling".to_string() } else { capital(name) };
    let s = fitting(gpu, l.small, &words, r.w - 6);
    let wide = gpu.hud_words_width(s, &words);
    if wide > r.w - 4 {
        return false;
    }
    gpu.hud_words(r.x + (r.w - wide) / 2, r.y + (r.h - 7 * s) / 2, s, c, 1.0, &words);
    true
}

// The things that lie in a pane's grid.
fn contents(gpu: &mut Gpu, l: &Layout, pics: &Pictures, view: &View, p: Pane, held: Option<Held>, lit: Option<Rect>) {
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
        thing(gpu, l, pics, r, e.item, e.count, e.turned, clip, alpha, lit);
    }
}

fn heads(gpu: &mut Gpu, l: &Layout) {
    for h in l.heads.iter() {
        let clip = l.views[h.column as usize];
        if h.place || h.at.y < clip.y || h.at.y + 7 * l.text > clip.y + clip.h {
            continue; // (a place's name stands in it while it is empty)
        }
        let note = if h.note.is_empty() { 0 } else { gpu.hud_words_width(l.small, &h.note) };
        let s = fitting(gpu, l.text, &h.words, h.at.w - note - 4 * l.text);
        gpu.hud_words(h.at.x, h.at.y + (h.at.h - 7 * s) / 2, s, SOFT, 1.0, &h.words);
        if note > 0 {
            gpu.hud_words(h.at.x + h.at.w - note, h.at.y + (h.at.h - 7 * l.small) / 2, l.small, DIM, 1.0, &h.note);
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
    fill(gpu, Rect::new(t.at.x, t.at.y + 1, all, t.at.h - 2), clip, WHITE, 0.1);
    let side = t.at.h - 2;
    pics.item_within(gpu, t.item, Rect::new(t.at.x + 1, t.at.y + 1, side, side), side, alpha);
    if t.at.y < clip.y || t.at.y + 7 * l.text > clip.y + clip.h {
        return;
    }
    let note = format!("{} of {}", t.used, t.cells);
    let wide = gpu.hud_words_width(l.small, &note);
    let x = t.at.x + side + 2 * l.small + 2;
    let words = item::def(t.item).name;
    let s = fitting(gpu, l.text, words, t.at.x + t.at.w - x - wide - 4 * l.small);
    gpu.hud_words(x, t.at.y + (t.at.h - 7 * s) / 2, s, WHITE, alpha, words);
    gpu.hud_words(t.at.x + t.at.w - wide - 2 * l.small, t.at.y + (t.at.h - 7 * l.small) / 2, l.small, DIM, alpha, &note);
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
    gpu.hud_words(r.x, y, s, WHITE, 1.0, &title);
    y += 11 * s;
    let mut facts = said_of(view, what);
    if let Spot::Near(id) = spot {
        if let Some(t) = view.near_of(id) {
            if t.cargo.len() > 0 {
                facts.push_str(&format!(", {} inside", t.cargo.len()));
            }
        }
    }
    let (w, h) = bag::shape(what, false);
    let size = format!(", takes {} x {}", w, h);
    let mut lines = wrapped(gpu, l.small, &facts, r.w);
    // the size stays in one piece: where the last line has no room for it, it goes under it
    if let Some(last) = lines.pop() {
        let whole = format!("{}{}", last, size);
        if gpu.hud_words_width(l.small, &whole) > r.w {
            lines.push(last);
            lines.push(size.trim_start_matches(", ").to_string());
        } else {
            lines.push(whole);
        }
    }
    for line in lines.iter() {
        if y + 7 * l.small > r.y + r.h {
            break;
        }
        gpu.hud_words(r.x, y, l.small, GREY, 1.0, line);
        y += 10 * l.small;
    }
}

// The scale that gives screen.rs's lines the size of the window's words.
fn gauge(l: &Layout) -> f32 {
    l.small as f32 * 0.5
}

// A hint's words as keys and what they do.
fn pairs_of(line: &'static str) -> Vec<&'static str> {
    const KEYS: [&str; 17] = ["Double click or Enter", "Click or Enter", "Enter or E", "Drag or M", "double click", "Let go", "outside", "Arrows", "Enter", "drag", "Ctrl", "Drag", "E", "I", "M", "R", "X"];
    let mut out = Vec::new();
    for part in line.split("   ") {
        for k in KEYS {
            if part.len() > k.len() + 1 && part.starts_with(k) && part.as_bytes()[k.len()] == b' ' {
                out.push(&part[..k.len()]);
                out.push(&part[k.len() + 1..]);
                break;
            }
        }
    }
    out
}

fn hint(view: &View, win: &Window) -> &'static str {
    if win.drag.is_some() {
        return "Let go to put down   R turn   Ctrl half   outside drop";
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
    view.takes_by_e() || matches!(win.mark, Spot::Cell(c) if view.shown_in(c.place).is_some())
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
        Verdict::No => RED,
        _ => WHITE,
    };
    fill(gpu, shrink(r, 1), clip, c, if answer == Verdict::Changes { 0.15 } else { 0.45 });
    if answer == Verdict::Changes {
        edge(gpu, shrink(r, 1), (l.cell / 16).max(2), clip, c, 1.0);
    }
}

// The window, over a darkened picture. `half`: Ctrl is held. `said`: what has just happened, in the place of the keys for as long as
// it is worth reading. `under`: what lies on the darkened picture, under what is carried (the hotbar).
pub fn draw<F: Fn(&mut Gpu)>(gpu: &mut Gpu, win: &Window, view: &View, l: &Layout, pics: &Pictures, half: bool, said: Option<&str>, under: F) {
    let all = Rect::new(0, 0, l.w, l.h);
    fill(gpu, all, all, PLATE, 0.86);
    under(gpu);
    let left = l.views[LEFT as usize];
    for (k, name) in ["Around you", "Bag", view.whose].iter().enumerate() {
        let t = l.titles[k];
        if t.w > 0 {
            gpu.hud_words(t.x, t.y + (t.h - 7 * l.text) / 2, l.text, WHITE, 1.0, name);
        }
    }
    let held = if win.drag.is_some() { win.drag } else { win.carry };
    // what is chosen, while nothing is on its way
    let lit = if held.is_some() { None } else { l.rect_of(view, win.mark) };
    pics.figure(gpu, l.figure);
    heads(gpu, l);
    for i in 0..l.panes.len() {
        pane(gpu, l, pics, view, l.panes[i], held, lit);
    }
    for i in 0..l.panes.len() {
        contents(gpu, l, pics, view, l.panes[i], held, lit);
    }
    // what lies about, and the container's things
    for &t in l.tiles.iter() {
        let alpha = if is_held(held, t.spot) { 0.3 } else { 1.0 };
        if t.head {
            section_head(gpu, l, pics, t, left, alpha);
            continue;
        }
        thing(gpu, l, pics, t.at, t.item, t.count, t.turned, left, alpha, lit);
        if t.holds {
            // a garment with room: full or empty. (What is in one that a server has not told of yet is not known: no mark.)
            let d = (l.cell / 5).max(4);
            let mark = Rect::new(t.at.x + 3, t.at.y + 3, d, d);
            let c = if lit == Some(t.at) { PLATE } else { WHITE };
            if t.full {
                fill(gpu, mark, left, c, 0.9);
            } else if t.known {
                edge(gpu, mark, 1, left, c, 0.9);
            }
        }
    }
    let empty_ground = view.near.is_empty();
    if empty_ground {
        let y = l.loose + (l.title - 7 * l.small) / 2;
        if y >= left.y && y + 7 * l.small <= left.y + left.h {
            gpu.hud_words(left.x, y, l.small, DIM, 1.0, "Nothing within reach");
        }
    }
    for &(place, a) in l.all.iter() {
        // (a section has one only while there is something in it; the container's also says that it is empty)
        let container = place == OF_CONTAINER;
        let none = container && view.found.map_or(true, |f| f.items.is_empty());
        if a.y >= left.y && a.y + a.h <= left.y + left.h {
            let words = if none {
                "Empty"
            } else if container {
                "E  take all"
            } else {
                "take all"
            };
            if !none && win.by_mouse && a.has(win.px, win.py) {
                fill(gpu, a, left, WHITE, 0.2);
            }
            let x = if container { a.x } else { a.x + a.w - gpu.hud_words_width(l.text, words) - 3 };
            gpu.hud_words(x, a.y + (a.h - 7 * l.text) / 2, l.text, if none { DIM } else { WHITE }, 1.0, words);
        }
    }
    scrollbar(gpu, l, win, 0, all);
    scrollbar(gpu, l, win, 1, all);
    // a chosen line of words, and a head
    if let Some(r) = lit.filter(|_r| matches!(win.mark, Spot::All(_)) || l.tile(win.mark).map_or(false, |t| t.head)) {
        fill(gpu, Rect::new(r.x, r.y + r.h - 2, r.w, 2), left, WHITE, 1.0);
    }
    if let Some(h) = held {
        target(gpu, l, view, win, &h, half);
    }
    info(gpu, l, view, held.map_or(win.mark, |h| h.from));
    let foot = l.foot.y + (l.foot.h + 7 * l.small) / 2;
    match said {
        Some(words) => screen::keys_at(gpu, foot, gauge(l), 1.0, &[words]),
        None => screen::keys_at(gpu, foot, gauge(l), 1.0, &pairs_of(hint(view, win))),
    }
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
