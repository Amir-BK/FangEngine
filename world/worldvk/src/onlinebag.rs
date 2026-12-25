// onlinebag - what a player of a shared world has: what is in the hands low on the screen, and the bag's window, in a plain form. The bag
// and the garment that one looks into are the server's (led.rs): a thing that is moved here is a wish, and lies where it was put once the
// server says so. The first half of this file is what the window shows and asks, without any drawing; the second draws it.
//
// I opens and closes it; with it open one looks into the nearest garment with room inside that lies within reach. The mouse moves a
// pointer: drag a thing to another cell. Or by keys: the arrows move the mark; M or E picks a thing up and puts it down, and while one is
// carried left and right step through the cells where it goes; R turns it. X drops the marked thing on the ground. The figure stands
// meanwhile.

use fang::color::Color;
use fang::host::{Input, BUTTON_LEFT, KEY_BRAKE, KEY_DOWN, KEY_E, KEY_I, KEY_LEFT, KEY_M, KEY_R, KEY_RIGHT, KEY_UP};
use fangvk::gpu::Gpu;
use survival::bag::{self, Cell, Entry, BACK, HANDS, HEAD, INSIDE, LYING, PLACES};
use survival::item;
use worldlib::led::{Led, Wish};

use crate::screen::WHITE;
use crate::survhud::Rect;
use crate::survhud_draw as drawn;
use crate::survhud_icons as icons;

// ---- what the window shows and asks

const BODY: u8 = 255; // a section's place for the places on the body, side by side
const NAMES: [&str; PLACES as usize] = ["Hands", "Head", "Top", "Vest", "Legs", "Back", "Arm", "Side"];

// A part of the window: a grid of cells. `place`: BODY, INSIDE + p for the room of what is in place p, or LYING.
struct Section {
    title: String,
    place: u8,
    wide: u8,
    high: u8,
}

// A cell that is shown, and where in the window it is.
#[derive(Clone, Copy)]
struct Spot {
    section: usize,
    x: u8,
    y: u8,
    cell: Cell,
}

fn sections(led: &Led) -> Vec<Section> {
    let mut out = vec![Section { title: "On you".to_string(), place: BODY, wide: PLACES, high: 1 }];
    for p in 0..PLACES {
        if let Some(e) = led.bag.get(Cell::on(p)) {
            let (wide, high) = bag::grid(e.item);
            if wide > 0 && high > 0 {
                out.push(Section { title: format!("In: {}", item::def(e.item).name), place: INSIDE + p, wide: wide, high: high });
            }
        }
    }
    if let Some(c) = &led.cargo {
        if let Some(head) = c.list.iter().find(|e| e.place == HANDS) {
            let (wide, high) = bag::grid(head.item);
            out.push(Section { title: format!("Lying here: {}", item::def(head.item).name), place: LYING, wide: wide, high: high });
        }
    }
    out
}

// All cells, section by section, row by row.
fn spots(sections: &[Section]) -> Vec<Spot> {
    let mut out = Vec::new();
    for (section, s) in sections.iter().enumerate() {
        for y in 0..s.high {
            for x in 0..s.wide {
                let cell = if s.place == BODY { Cell::on(x) } else { Cell::new(s.place, x, y) };
                out.push(Spot { section: section, x: x, y: y, cell: cell });
            }
        }
    }
    out
}

// The thing that has a cell among its own, under the cell that names it.
fn thing_at(led: &Led, cell: Cell) -> Option<(Cell, Entry)> {
    if cell.place == LYING {
        let list = &led.cargo.as_ref()?.list;
        let at = bag::covering(list, INSIDE, cell.x, cell.y)?;
        let e = list[bag::index_in(list, at)?];
        return Some((Cell::new(LYING, at.x, at.y), e));
    }
    let at = bag::covering(&led.bag.list, cell.place, cell.x, cell.y)?;
    Some((at, led.bag.get(at)?))
}

// How the thing that is named by `from` would go to `to`: turned as asked if it goes so, else the other way; None: it does not. (For the
// keys to step through the cells where it goes. What the server says is what counts: of the cells of a garment that lies there, and from
// them, only a free one is taken here.)
fn fits(led: &Led, from: Cell, to: Cell, turned: bool) -> Option<bool> {
    let (_, e) = thing_at(led, from)?;
    for way in [turned, !turned] {
        let t = way && to.place >= INSIDE;
        if to == from && t == e.turned {
            continue;
        }
        // (a garment goes onto its place even when that is taken: the two change)
        let change = to.place >= HEAD && to.place <= BACK && to != from && bag::slot(e.item) == to.place;
        let goes = if change {
            true
        } else if from.place != LYING && to.place != LYING {
            let mut list = led.bag.list.clone();
            match bag::index_in(&list, from) {
                Some(i) => bag::shift(&mut list, i, e.count, to.place, to.x, to.y, t),
                None => false,
            }
        } else {
            thing_at(led, to).is_none()
        };
        if goes {
            return Some(t);
        }
    }
    None
}

// Where the mark is when the window opens: on the first thing that is not a garment one has on, else in the hands.
fn first_thing(led: &Led) -> usize {
    let all = spots(&sections(led));
    let worn = |c: Cell| c.place >= HEAD && c.place <= BACK;
    all.iter().position(|s| thing_at(led, s.cell).map_or(false, |(at, _)| at == s.cell && !worn(at))).unwrap_or(0)
}

// The mark one cell on in the direction of a key: along the cells, or a row up or down; past the last row, into the next section. A thing
// that is carried steps along only through the cells where it goes.
fn step(led: &Led, all: &[Spot], mark: usize, key: u64, carry: Option<(Cell, bool)>) -> usize {
    let n = all.len();
    if key == KEY_LEFT || key == KEY_RIGHT {
        let by = if key == KEY_LEFT { n - 1 } else { 1 };
        let mut i = (mark + by) % n;
        while let Some((from, turned)) = carry {
            if i == mark || all[i].cell == from || fits(led, from, all[i].cell, turned).is_some() {
                break;
            }
            i = (i + by) % n;
        }
        return i;
    }
    let here = all[mark];
    let y = if key == KEY_UP { here.y as i32 - 1 } else { here.y as i32 + 1 };
    if let Some(i) = all.iter().position(|s| s.section == here.section && s.x == here.x && s.y as i32 == y) {
        return i;
    }
    let sections = all[n - 1].section + 1;
    let next = if key == KEY_UP { (here.section + sections - 1) % sections } else { (here.section + 1) % sections };
    all.iter().position(|s| s.section == next).unwrap_or(mark)
}

// What is named by `from` is to go to `to`.
fn put_down(led: &mut Led, from: Cell, to: Cell, turned: bool) {
    let e = match thing_at(led, from) {
        Some((_, e)) => e,
        None => return,
    };
    let turned = fits(led, from, to, turned).unwrap_or(turned && to.place >= INSIDE);
    // (the cell it is in, turned as it is: nothing to do)
    if from != to || turned != e.turned {
        led.drag(from, to, turned, e.count);
    }
}

fn drop_it(led: &mut Led, cell: Cell) {
    // (what lies in a garment on the ground is on the ground already)
    if cell.place == LYING {
        return;
    }
    if let Some((from, _)) = thing_at(led, cell) {
        led.wishes.push(Wish::Drop { from: from });
    }
}

pub struct BagView {
    width: i32,
    height: i32,
    mark: usize,                 // among the cells that are shown
    carry: Option<(Cell, bool)>, // a thing picked up by a key, and how it is turned
    drag: Option<Cell>,          // a thing that the left button holds
    px: i32,
    py: i32,
    by_mouse: bool,
    keys: u64, // of the frame before
    buttons: u8,
}

impl BagView {
    pub fn new() -> BagView {
        BagView { width: 1280, height: 720, mark: 0, carry: None, drag: None, px: 640, py: 360, by_mouse: false, keys: 0, buttons: 0 }
    }

    // The frame's input, for a frame of this size and a figure at `at`; what is left of it for the figure comes back.
    pub fn input(&mut self, led: &mut Led, input: &Input, at: (f64, f64, f64), width: i32, height: i32) -> Input {
        self.width = width;
        self.height = height;
        let pressed = input.keys & !self.keys;
        let clicked = input.buttons & !self.buttons & BUTTON_LEFT != 0;
        let let_go = self.buttons & !input.buttons & BUTTON_LEFT != 0;
        self.keys = input.keys;
        self.buttons = input.buttons;
        if pressed & KEY_I != 0 && led.placed {
            led.bag_open = !led.bag_open;
            let near = if led.bag_open { led.garment_near(at.0, at.1, at.2) } else { 0 };
            led.look_into(near);
            self.px = width / 2;
            self.py = height / 2;
            self.by_mouse = false;
            self.mark = first_thing(led);
        }
        if !led.bag_open {
            self.drag = None;
            self.carry = None;
            // (Escape shuts the window from outside)
            if led.looking != 0 {
                led.look_into(0);
            }
            return *input;
        }
        let shown = sections(led);
        let all = spots(&shown);
        self.mark = self.mark.min(all.len() - 1);
        if input.dx != 0 || input.dy != 0 {
            self.px = (self.px + input.dx).max(0).min(width - 1);
            self.py = (self.py + input.dy).max(0).min(height - 1);
            self.by_mouse = true;
        }
        let under = Layout::new(width, height, &shown).spot_at(&all, self.px, self.py);
        for key in [KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN] {
            if pressed & key != 0 {
                self.mark = step(led, &all, self.mark, key, self.carry);
                self.by_mouse = false;
            }
        }
        if clicked {
            self.carry = None;
            if let Some(i) = under {
                self.mark = i;
                self.drag = thing_at(led, all[i].cell).map(|t| t.0);
            }
        }
        if let_go {
            if let (Some(from), Some(i)) = (self.drag, under) {
                let turned = thing_at(led, from).map_or(false, |t| t.1.turned);
                put_down(led, from, all[i].cell, turned);
                self.mark = i;
            }
            self.drag = None;
        }
        if pressed & (KEY_M | KEY_E) != 0 {
            match self.carry {
                Some((from, turned)) => {
                    put_down(led, from, all[self.mark].cell, turned);
                    self.carry = None;
                }
                None => {
                    if let Some((from, e)) = thing_at(led, all[self.mark].cell) {
                        self.carry = Some((from, e.turned));
                        self.mark = all.iter().position(|s| s.cell == from).unwrap_or(self.mark);
                    }
                }
            }
        }
        if pressed & KEY_R != 0 {
            if let Some((_, turned)) = self.carry.as_mut() {
                *turned = !*turned;
            }
        }
        // (not while a thing is on its way to another cell)
        if pressed & KEY_BRAKE != 0 && self.carry.is_none() && self.drag.is_none() {
            drop_it(led, all[self.mark].cell);
        }
        Input { keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0, ..*input }
    }

    // ---- the drawing

    pub fn draw(&self, gpu: &mut Gpu, led: &Led) {
        let shown = sections(led);
        let l = Layout::new(self.width, self.height, &shown);
        if !led.bag_open {
            if let Some(e) = led.bag.hand() {
                let cell = (38.0 * l.u) as i32;
                let r = Rect { x: (l.w - cell) / 2, y: l.h - (drawn::FOOT * l.u) as i32 - cell, w: cell, h: cell };
                gpu.hud_panel(r.x, r.y, r.w, r.h, BLACK, 0.3);
                drawn::stack(gpu, e.item, e.count, r, (cell / (icons::ICON + 2)).max(1), 1.max(l.text - 1), 1.0);
            }
            return;
        }
        let all = spots(&shown);
        let mark = self.mark.min(all.len() - 1);
        let under = if self.by_mouse { l.spot_at(&all, self.px, self.py) } else { None };
        let small = 1.max(l.text / 2);
        let px = (l.cell / icons::ICON).max(1);
        gpu.hud_panel(l.panel.x, l.panel.y, l.panel.w, l.panel.h, BLACK, 0.68);
        for (i, s) in shown.iter().enumerate() {
            let (x, y) = l.at[i];
            gpu.hud_label(x, y - l.title, small, WHITE, 1.0, &s.title);
        }
        for (i, s) in all.iter().enumerate() {
            let r = l.cell_rect(s, 1, 1);
            gpu.hud_panel(r.x, r.y, r.w, r.h, WHITE, if under == Some(i) { 0.2 } else { 0.08 });
            if shown[s.section].place == BODY && led.bag.get(s.cell).is_none() {
                gpu.hud_label(r.x + 1, r.y + 2, 1, GREY, 0.6, NAMES[s.x as usize]);
            }
        }
        for s in all.iter() {
            if let Some((named, e)) = thing_at(led, s.cell).filter(|t| t.0 == s.cell) {
                let (wide, high) = if shown[s.section].place == BODY { (1, 1) } else { bag::shape(e.item, e.turned) };
                let r = l.cell_rect(s, wide, high);
                let held = self.drag == Some(named) || self.carry.map_or(false, |c| c.0 == named);
                gpu.hud_panel(r.x, r.y, r.w, r.h, WHITE, 0.12);
                drawn::stack(gpu, e.item, e.count, r, px, small, if held { 0.3 } else { 1.0 });
            }
        }
        drawn::outline(gpu, l.cell_rect(&all[mark], 1, 1), l.text, 1.0);
        let (title, what) = match thing_at(led, all[under.unwrap_or(mark)].cell) {
            Some((_, e)) => (drawn::titled(e.item, e.count), drawn::does(e.item)),
            None => (String::new(), String::new()),
        };
        let hint = if self.carry.is_some() { "M or E put down   R turn   I close" } else { "Drag or M move   X drop   I close" };
        drawn::about(gpu, (l.w, l.u, l.text, l.pad), l.panel.y + l.panel.h, &title, &what, hint);
        // what is being dragged or carried, then the pointer over everything
        if let Some((_, e)) = self.drag.and_then(|c| thing_at(led, c)) {
            icons::draw(gpu, e.item, self.px - 6 * px, self.py - 6 * px, px, 0.9);
        } else if let Some((_, e)) = self.carry.and_then(|c| thing_at(led, c.0)) {
            let r = l.cell_rect(&all[mark], 1, 1);
            icons::draw(gpu, e.item, r.x + r.w / 2 - 4 * px, r.y + r.h / 2 - 4 * px, px, 0.9);
        }
        drawn::pointer(gpu, self.px, self.py, (l.u + 0.5) as i32 + 1);
    }
}

const GREY: Color = Color { r: 200, g: 200, b: 200 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };

// Where things are in a frame of w x h. `u` is 1 at 1280 x 720. One's own sections stand under each other, the garment that lies there
// beside them.
struct Layout {
    w: i32,
    h: i32,
    u: f32,
    text: i32, // a font pixel of the words
    cell: i32,
    gap: i32,
    pad: i32,
    title: i32,          // the height of a section's title line
    at: Vec<(i32, i32)>, // the upper left cell of each section
    panel: Rect,
}

impl Layout {
    fn new(w: i32, h: i32, shown: &[Section]) -> Layout {
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let least = if h >= 600 { 2 } else { 1 };
        let text = crate::screen::size(14.0 * u).max(least);
        let cell = (30.0 * u) as i32;
        let gap = (2.0 * u) as i32;
        let pad = (16.0 * u) as i32;
        let title = 7 * 1.max(text / 2) + (6.0 * u) as i32;
        let column = (PLACES as i32) * (cell + gap);
        let beside = shown.iter().any(|s| s.place == LYING);
        let wide = if beside { 2 * column + 3 * pad } else { column + 2 * pad };
        let high_of = |s: &Section| title + (s.high as i32) * (cell + gap);
        let own: i32 = shown.iter().filter(|s| s.place != LYING).map(high_of).sum();
        let lying: i32 = shown.iter().filter(|s| s.place == LYING).map(high_of).sum();
        let high = own.max(lying) + 2 * pad;
        let panel = Rect { x: (w - wide) / 2, y: ((h * 45) / 100 - high / 2).max(0), w: wide, h: high };
        let mut at = Vec::new();
        let mut y = panel.y + pad;
        for s in shown.iter() {
            if s.place == LYING {
                at.push((panel.x + 2 * pad + column, panel.y + pad + title));
            } else {
                at.push((panel.x + pad, y + title));
                y += high_of(s);
            }
        }
        Layout { w: w, h: h, u: u, text: text, cell: cell, gap: gap, pad: pad, title: title, at: at, panel: panel }
    }

    // The room of `wide` by `high` cells from a spot's on.
    fn cell_rect(&self, s: &Spot, wide: u8, high: u8) -> Rect {
        let (x, y) = self.at[s.section];
        let one = self.cell + self.gap;
        Rect { x: x + (s.x as i32) * one, y: y + (s.y as i32) * one, w: (wide as i32) * one - self.gap, h: (high as i32) * one - self.gap }
    }

    fn spot_at(&self, all: &[Spot], x: i32, y: i32) -> Option<usize> {
        all.iter().position(|s| self.cell_rect(s, 1, 1).has(x, y))
    }
}
