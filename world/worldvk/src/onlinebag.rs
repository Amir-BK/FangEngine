// onlinebag - what a player of a shared world has: the pockets low on the screen, and the bag's window. The bag is the server's (Tell::Bag): a stack
// that is moved here is a wish (led.rs), and lies in its new pocket once the server says so. The looks are single player's (survhud_draw.rs).
//
// With the window open the mouse moves a pointer: drag a stack to another pocket. Or by keys: the arrows move the mark, M or E picks a stack up and puts
// it down, X drops the marked one on the ground (a wish too). I or Escape closes. The figure stands meanwhile.

use fang::host::{Input, BUTTON_LEFT, KEY_BRAKE, KEY_DOWN, KEY_E, KEY_I, KEY_LEFT, KEY_M, KEY_RIGHT, KEY_UP};
use fangvk::gpu::Gpu;
use survival::bag::{Bag, HOTBAR};
use worldlib::led::{Led, Wish};

use crate::survhud::{Layout, COLUMNS, HOTBAR_AWAKE};
use crate::survhud_draw as drawn;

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

fn list(bag: &Bag) -> Vec<(u8, u16)> {
    bag.slots.iter().map(|s| s.map_or((0, 0), |s| (s.item, s.count))).collect()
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
        let l = Layout::new(width, height, led.bag.slots.len(), None);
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
        let l = Layout::new(self.width, self.height, led.bag.slots.len(), None);
        let (cell, gap) = ((38.0 * l.u) as i32, (4.0 * l.u) as i32);
        let n = HOTBAR as i32;
        let x = (l.w - n * cell - (n - 1) * gap) / 2;
        let a = if led.bag_open { 1.0 } else { 0.35 + 0.65 * (self.awake / (0.5 * HOTBAR_AWAKE)).min(1.0) };
        drawn::row(gpu, &l, &led.bag, None, (x, l.h - (drawn::FOOT * l.u) as i32 - cell, cell, gap), a);
        if !led.bag_open {
            return;
        }
        let over = if self.by_mouse { Some((self.px, self.py)) } else { None };
        let told = drawn::pockets(gpu, &l, &led.bag, None, self.selected, true, over, [self.drag, self.carry]);
        drawn::about(gpu, &l, told, if self.carry.is_some() { "M or E put down   I close" } else { "Drag or M move   X drop   I close" });
        drawn::moved(gpu, &l, &led.bag, self.selected, (self.px, self.py), self.drag, self.carry);
    }
}
