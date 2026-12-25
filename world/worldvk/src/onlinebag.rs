// onlinebag - what a player of a shared world has: the pockets low on the screen, and the bag's window. The bag is the server's (Tell::Bag): a stack
// that is moved here is a wish (led.rs), and lies in its new pocket once the server says so. These are the pockets single player had before
// its grid (survival::pockets); they stay until the shared world has the grid too.
//
// With the window open the mouse moves a pointer: drag a stack to another pocket. Or by keys: the arrows move the mark, M or E picks a stack up and puts
// it down, X drops the marked one on the ground (a wish too). I or Escape closes. The figure stands meanwhile.

use fang::color::Color;
use fang::host::{Input, BUTTON_LEFT, KEY_BRAKE, KEY_DOWN, KEY_E, KEY_I, KEY_LEFT, KEY_M, KEY_RIGHT, KEY_UP};
use fangvk::gpu::Gpu;
use survival::bag::Stack;
use survival::item;
use survival::pockets::{Pockets, HOTBAR, POCKETS};
use worldlib::led::{Led, Wish};

use crate::screen::WHITE;
use crate::survhud::{Rect, HOTBAR_AWAKE};
use crate::survhud_draw as drawn;
use crate::survhud_icons as icons;

const GREY: Color = Color { r: 200, g: 200, b: 200 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };
const COLUMNS: usize = 5;

// Where things are in a frame of w x h. `u` is 1 at 1280 x 720.
struct Layout {
    w: i32,
    h: i32,
    u: f32,
    text: i32, // a font pixel of the words
    cell: i32, // a pocket of the window
    gap: i32,
    pad: i32,
    title: i32, // the height of the window's title line
    bag: Rect,  // the window's panel
    pockets: usize,
}

impl Layout {
    fn new(w: i32, h: i32, pockets: usize) -> Layout {
        let cap = pockets.max(POCKETS);
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let least = if h >= 600 { 2 } else { 1 };
        let text = crate::screen::size(14.0 * u).max(least);
        let cell = (64.0 * u) as i32;
        let gap = (6.0 * u) as i32;
        let pad = (16.0 * u) as i32;
        let title = 7 * text + (10.0 * u) as i32;
        let columns = COLUMNS as i32;
        let wide = columns * cell + (columns - 1) * gap + 2 * pad;
        let rows = ((cap + COLUMNS - 1) / COLUMNS) as i32;
        let high = title + rows * cell + (rows - 1) * gap + 2 * pad;
        let bag = Rect { x: (w - wide) / 2, y: (h * 45) / 100 - high / 2, w: wide, h: high };
        Layout { w: w, h: h, u: u, text: text, cell: cell, gap: gap, pad: pad, title: title, bag: bag, pockets: cap }
    }

    fn pocket(&self, i: usize) -> Rect {
        let column = (i % COLUMNS) as i32;
        let row = (i / COLUMNS) as i32;
        Rect { x: self.bag.x + self.pad + column * (self.cell + self.gap), y: self.bag.y + self.pad + self.title + row * (self.cell + self.gap), w: self.cell, h: self.cell }
    }

    fn pocket_at(&self, x: i32, y: i32) -> Option<usize> {
        for i in 0..self.pockets {
            if self.pocket(i).has(x, y) {
                return Some(i);
            }
        }
        None
    }
}

pub struct BagView {
    width: i32,
    height: i32,
    selected: usize,
    drag: Option<usize>,  // a pocket whose stack the left button holds
    carry: Option<usize>, // one picked up by a key
    px: i32,
    py: i32,
    by_mouse: bool,
    keys: u64, // of the frame before
    buttons: u8,
    awake: f32, // seconds for which the row of pockets is still bright
    seen: Vec<(u8, u16)>,
}

fn list(bag: &Pockets) -> Vec<(u8, u16)> {
    bag.slots.iter().map(|s| s.map_or((0, 0), |s| (s.item, s.count))).collect()
}

// The hotbar's pockets in a row from (x, y), each `cell` wide and `gap` apart.
fn row(gpu: &mut Gpu, l: &Layout, bag: &Pockets, at: (i32, i32, i32, i32), a: f32) {
    let (x0, y, cell, gap) = at;
    let px = (cell / (icons::ICON + 2)).max(1);
    for i in 0..HOTBAR {
        let x = x0 + (i as i32) * (cell + gap);
        let pocket = match bag.hotbar(i) {
            Some(p) => p,
            None => continue,
        };
        gpu.hud_panel(x, y, cell, cell, BLACK, 0.3 * a);
        gpu.hud_label(x + 2, y + 2, 1.max(l.text / 2), GREY, 0.8 * a, &(i + 1).to_string());
        if let Some(st) = bag.slot(pocket) {
            drawn::stack(gpu, st.item, st.count, Rect { x: x, y: y, w: cell, h: cell }, px, 1.max(l.text - 1), a);
        }
    }
}

// What a thing does, in a line.
fn does(st: Stack) -> String {
    if st.item == item::DAYPACK || st.item == item::FIELD_PACK {
        return "Backpack (15 pockets) - equip".to_string();
    }
    if st.item == item::HIKING_PACK || st.item == item::TACTICAL_PACK {
        return "Backpack (20 pockets) - equip".to_string();
    }
    if st.item == item::CAP || st.item == item::BEANIE || st.item == item::BOONIE {
        return "Headwear - wear".to_string();
    }
    if item::def(st.item).kind == item::Kind::Gear {
        return "Clothing - wear".to_string();
    }
    drawn::does(st.item)
}

impl BagView {
    pub fn new() -> BagView {
        BagView { width: 1280, height: 720, selected: 0, drag: None, carry: None, px: 640, py: 360, by_mouse: false, keys: 0, buttons: 0, awake: 0.0, seen: Vec::new() }
    }

    // The frame's input, for a frame of this size; what is left of it for the figure comes back.
    pub fn input(&mut self, led: &mut Led, input: &Input, width: i32, height: i32) -> Input {
        self.width = width;
        self.height = height;
        self.awake = (self.awake - input.dt).max(0.0);
        let pressed = input.keys & !self.keys;
        let clicked = input.buttons & !self.buttons & BUTTON_LEFT != 0;
        let let_go = self.buttons & !input.buttons & BUTTON_LEFT != 0;
        self.keys = input.keys;
        self.buttons = input.buttons;
        let now = list(&led.bag);
        if now != self.seen {
            self.seen = now;
            self.awake = HOTBAR_AWAKE;
        }
        if pressed & KEY_I != 0 && led.placed {
            led.bag_open = !led.bag_open;
            self.px = width / 2;
            self.py = height / 2;
            self.by_mouse = false;
        }
        if !led.bag_open {
            self.drag = None;
            self.carry = None;
            return *input;
        }
        let l = Layout::new(width, height, led.bag.slots.len());
        let n = led.bag.slots.len().max(1);
        if input.dx != 0 || input.dy != 0 {
            self.px = (self.px + input.dx).max(0).min(width - 1);
            self.py = (self.py + input.dy).max(0).min(height - 1);
            self.by_mouse = true;
        }
        let at = l.pocket_at(self.px, self.py).filter(|i| *i < n);
        let mut mark = self.selected.min(n - 1);
        for (key, by) in [(KEY_LEFT, n - 1), (KEY_RIGHT, 1), (KEY_UP, n - COLUMNS % n), (KEY_DOWN, COLUMNS)] {
            if pressed & key != 0 {
                mark = (mark + by) % n;
                self.by_mouse = false;
            }
        }
        if clicked {
            self.carry = None;
            if let Some(i) = at {
                mark = i;
                self.drag = if led.bag.slot(i).is_some() { Some(i) } else { None };
            }
        }
        self.selected = mark;
        if let_go {
            if let (Some(from), Some(to)) = (self.drag, at) {
                self.shift(led, from, to);
                self.selected = to;
            }
            self.drag = None;
        }
        if pressed & (KEY_M | KEY_E) != 0 {
            match self.carry {
                Some(from) => {
                    self.shift(led, from, mark);
                    self.carry = None;
                }
                None => self.carry = if led.bag.slot(mark).is_some() { Some(mark) } else { None },
            }
        }
        // (not while a stack is on its way to another pocket)
        if pressed & KEY_BRAKE != 0 && self.carry.is_none() && self.drag.is_none() && led.bag.slot(mark).is_some() {
            led.wishes.push(Wish::Drop { from: mark as u8 });
        }
        Input { keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0, ..*input }
    }

    fn shift(&self, led: &mut Led, from: usize, to: usize) {
        if from != to {
            led.wishes.push(Wish::Move { from: from as u8, to: to as u8 });
        }
    }

    pub fn draw(&self, gpu: &mut Gpu, led: &Led) {
        let l = Layout::new(self.width, self.height, led.bag.slots.len());
        let (cell, gap) = ((38.0 * l.u) as i32, (4.0 * l.u) as i32);
        let n = HOTBAR as i32;
        let x = (l.w - n * cell - (n - 1) * gap) / 2;
        let a = if led.bag_open { 1.0 } else { 0.35 + 0.65 * (self.awake / (0.5 * HOTBAR_AWAKE)).min(1.0) };
        row(gpu, &l, &led.bag, (x, l.h - (drawn::FOOT * l.u) as i32 - cell, cell, gap), a);
        if !led.bag_open {
            return;
        }
        let over = if self.by_mouse { Some((self.px, self.py)) } else { None };
        let told = self.pockets(gpu, &l, &led.bag, over);
        let (title, what) = match told {
            Some(st) => (drawn::titled(st.item, st.count), does(st)),
            None => (String::new(), String::new()),
        };
        let hint = if self.carry.is_some() { "M or E put down   I close" } else { "Drag or M move   X drop   I close" };
        drawn::about(gpu, (l.w, l.u, l.text, l.pad), l.bag.y + l.bag.h, &title, &what, hint);
        // what is being dragged or carried, then the pointer over everything
        let px = ((l.cell * 3 / 4) / icons::ICON).max(1);
        if let Some(i) = self.drag {
            if let Some(st) = led.bag.slot(i) {
                icons::draw(gpu, st.item, self.px - 6 * px, self.py - 6 * px, px, 0.9);
            }
        } else if let Some(i) = self.carry {
            if let Some(st) = led.bag.slot(i) {
                let r = l.pocket(self.selected.min(l.pockets - 1));
                icons::draw(gpu, st.item, r.x + r.w / 2 - 4 * px, r.y + r.h / 2 - 4 * px, px, 0.9);
            }
        }
        drawn::pointer(gpu, self.px, self.py, (l.u + 0.5) as i32 + 1);
    }

    // The window. Answers what there is to tell about: the stack under the pointer, or the marked one.
    fn pockets(&self, gpu: &mut Gpu, l: &Layout, bag: &Pockets, over: Option<(i32, i32)>) -> Option<Stack> {
        let px = ((l.cell * 3 / 4) / icons::ICON).max(1);
        let mut told: Option<Stack> = bag.slot(self.selected);
        gpu.hud_panel(l.bag.x, l.bag.y, l.bag.w, l.bag.h, BLACK, 0.68);
        gpu.hud_label(l.bag.x + l.pad, l.bag.y + l.pad, l.text, WHITE, 1.0, "Bag");
        for i in 0..bag.slots.len() {
            let r = l.pocket(i);
            let over = match over {
                Some((x, y)) => r.has(x, y),
                None => false,
            };
            gpu.hud_panel(r.x, r.y, r.w, r.h, WHITE, if over { 0.2 } else { 0.08 });
            if i == self.selected {
                drawn::outline(gpu, r, l.text, 1.0);
            }
            if let Some(st) = bag.slot(i) {
                drawn::stack(gpu, st.item, st.count, r, px, l.text, if self.drag != Some(i) && self.carry != Some(i) { 1.0 } else { 0.3 });
                if over {
                    told = Some(st);
                }
            }
        }
        told
    }
}
