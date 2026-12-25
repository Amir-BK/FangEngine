// onlinebag - the inventory window in a shared world: the same window as single player's (worldlib's invwin, drawn by invdraw.rs), with
// the hotbar. The bag and the garment that one looks into are the server's (led.rs), and what is done in the window is a wish to it
// (worldlib's invshared, which also says what the colours and the lines say there): a thing lies where it was put once the server says so.
//
// I opens and closes it; with it open one looks into the nearest garment with room inside that can be reached, and E takes all of it. 1 to 9
// take in hand, put away or put on, with the window open or not. The figure stands while it is open.

use fang::color::Color;
use fang::host::{Input, KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9, KEY_CTRL, KEY_E, KEY_I};
use fangvk::gpu::Gpu;
use survival::bag::Entry;
use survival::item;
use worldlib::character::Character;
use worldlib::invshared::{self, Around, Asking};
use worldlib::invwin::Window;
use worldlib::led::Led;
use worldlib::people::Outfit;
use worldlib::survive::Action;
use worldlib::world::World;

use crate::invpics::Pictures;
use crate::screen::WHITE;
use crate::survhud::{bag_words, layout_words, window_words, Layout, Rect, HOTBAR_AWAKE};
use crate::survhud_draw as drawn;

const HOTBAR_KEYS: [u64; 9] = [KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9];
const NO_ROOM: &str = "No room for that";
const BLACK: Color = Color { r: 0, g: 0, b: 0 };

pub struct BagView {
    width: i32,
    height: i32,
    outfit: Outfit,
    win: Window,
    pics: Option<Pictures>,
    around: Around,
    asking: Asking,
    keys: u64,       // of the frame before
    half: bool,      // Ctrl is held: half a stack goes
    awake: f32,      // seconds the hotbar stays bright
    was: Vec<Entry>, // the bag it was last bright for
    log: bool,       // FANG_SURVHUD_LOG=1: what the window shows, for the checks
    logged: String,
    logged_layout: String,
}

impl BagView {
    pub fn new() -> BagView {
        let log = std::env::var("FANG_SURVHUD_LOG").is_ok();
        BagView { width: 1280, height: 720, outfit: Outfit::default(), win: Window::new(), pics: None, around: Around::new(), asking: Asking::new(), keys: 0, half: false, awake: HOTBAR_AWAKE, was: Vec::new(), log: log, logged: String::new(), logged_layout: String::new() }
    }

    // The frame's input, for a frame of this size, after the server has been heard; what is left of it for the figure comes back.
    pub fn input(&mut self, led: &mut Led, world: &World, ch: &Character, input: &Input, width: i32, height: i32) -> Input {
        self.width = width;
        self.height = height;
        self.outfit = ch.outfit;
        let pressed = input.keys & !self.keys;
        self.keys = input.keys;
        if self.pics.is_none() {
            self.pics = Some(Pictures::new());
        }
        self.around.look(led, world);
        self.asking.tick(&self.around, led, input.dt);
        // (the line has dropped: nothing to show until there is a new one)
        if !led.placed {
            led.bag_open = false;
        }
        if pressed & KEY_I != 0 && led.placed {
            led.bag_open = !led.bag_open;
            let near = if led.bag_open { self.around.garment_near(led) } else { 0 };
            led.look_into(near);
        }
        // the open garment shuts with the window (also when Escape shut that), when it is out of reach, and when somebody takes it
        if led.looking != 0 && (!led.bag_open || !self.around.near.iter().any(|t| t.id == led.looking)) {
            led.look_into(0);
        }
        // (a copy: what is asked for changes the led)
        let mine = led.bag.copy();
        let view = self.around.view(&mine, invshared::swims(led), self.outfit, self.asking.home(), self.asking.selected);
        for n in 0..HOTBAR_KEYS.len() {
            if pressed & HOTBAR_KEYS[n] != 0 && led.placed && led.told {
                self.asking.key(&view, n);
                self.awake = HOTBAR_AWAKE;
            }
        }
        self.awake = (self.awake - input.dt).max(0.0);
        if !invshared::same(&self.was, &led.bag.list, 0) {
            self.was.clear();
            self.was.extend_from_slice(&led.bag.list);
            self.awake = HOTBAR_AWAKE;
        }
        let mut rest = *input;
        if led.bag_open {
            if let Some(p) = self.pics.as_mut() {
                p.tint(ch.chosen);
                p.dress(self.outfit);
            }
            // E with a garment open: all of it, or shuts an empty one (without one it is the window's)
            if pressed & KEY_E != 0 && self.around.open != 0 {
                if self.around.cargo.is_empty() {
                    led.look_into(0);
                } else {
                    self.asking.act(&view, led, Action::TakeAll);
                }
            }
            let keys = Layout::new(width, height).keys(true);
            let mut asks = Vec::new();
            self.win.update(input, &view, width, height, keys, &mut asks);
            for a in asks {
                self.asking.act(&view, led, a);
            }
            self.half = input.keys & KEY_CTRL != 0;
            rest = Input { keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0, ..*input };
        } else {
            self.win.shut(input);
        }
        if self.log {
            self.write_log(led);
        }
        rest
    }

    pub fn draw(&self, gpu: &mut Gpu, led: &Led) {
        let pics = match &self.pics {
            Some(p) => p,
            None => return,
        };
        let l = Layout::new(self.width, self.height);
        let said = self.asking.said;
        if !led.bag_open || !self.win.open {
            drawn::hotbar(gpu, Some(pics), &led.bag, false, self.awake, &l);
            // what is in the hands and on no key is shown over the keys
            if let Some(e) = led.bag.hand().filter(|e| !led.bag.hot.contains(&Some(e.item))) {
                let key = l.keys(false)[0];
                let r = Rect { x: (l.w - key.w) / 2, y: key.y - key.h - (6.0 * l.u) as i32, w: key.w, h: key.h };
                gpu.hud_panel(r.x, r.y, r.w, r.h, BLACK, 0.3);
                pics.item_within(gpu, e.item, r, r.w / 2, 1.0);
            }
            if said > 0.0 {
                drawn::word(gpu, &l, l.w / 2, (112.0 * l.u) as i32, NO_ROOM, WHITE, said.min(1.0));
            }
            return;
        }
        let view = self.around.view(&led.bag, invshared::swims(led), self.outfit, self.asking.home(), self.asking.selected);
        let said = if said > 0.0 { Some(NO_ROOM) } else { None };
        drawn::window(gpu, &self.win, &view, pics, &led.bag, self.half, said, &l);
    }

    // What the window shows, a line when it changes.
    fn write_log(&mut self, led: &Led) {
        let mut line = bag_words(&led.bag, self.asking.selected, led.bag_open);
        if self.win.open {
            line.push_str(&window_words(&self.win));
            line.push_str(&format!(" pointer {},{}", self.win.px, self.win.py));
        }
        line.push_str(" | near");
        for t in self.around.near.iter() {
            line.push_str(&format!(" {}:{}x{}", t.id, item::WORDS[t.item as usize], t.count));
        }
        if self.around.open != 0 {
            line.push_str(&format!(" | open {}:{}", self.around.open, item::WORDS[self.around.what as usize]));
            for e in self.around.cargo.iter() {
                line.push_str(&format!(" {},{}:{}x{}", e.x, e.y, item::WORDS[e.item as usize], e.count));
            }
        }
        line.push_str(&format!(" | asked {} done {} dropped {} said {}", self.asking.waiting(), self.asking.done, self.asking.given_up, if self.asking.said > 0.0 { 1 } else { 0 }));
        if line != self.logged {
            eprintln!("worldvk: window: {}", line);
            self.logged = line;
        }
        if self.win.open {
            let view = self.around.view(&led.bag, invshared::swims(led), self.outfit, self.asking.home(), self.asking.selected);
            let layout = layout_words(&self.win.layout(&view, self.width, self.height, Layout::new(self.width, self.height).keys(true)));
            if layout != self.logged_layout {
                eprintln!("worldvk: window: {}", layout);
                self.logged_layout = layout;
            }
        }
    }
}
