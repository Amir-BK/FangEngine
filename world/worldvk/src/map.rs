// map - the map on M (also the console's `map`), with the richer look. What is on it comes from
// worldlib's worldmap.rs; here are its keys and its drawing.
//
// The world goes on while it is open, and one can walk, drive and fly with it. The mouse is the map's: it moves the map's own pointer, the wheel
// and - / + zoom (from one of ZOOMS to the next, and the view glides there), the left button drags; the right one sets a marker (worldlib's markers.rs) or takes the one it points at away, a left click on
// a marker names it, and while a name is typed the keys are the name's. No motion, click, wheel or zoom key reaches the game (`for_game`). In survival the bag and the map take turns (in the bag M
// moves a stack), and the dead have none. Escape closes it (main.rs).
//
// Two things a player may one day have to find: the map (Survival::map: without it M does nothing) and a GPS (Survival::gps: the arrow, the
// nearest town, and the map following the player). Without a GPS the map stays where it was dragged to, at first round where the world starts.
//
// The pointer is moved by the frame's input alone, so a tape has it. A mouse that is not captured moves the system's own pointer: then main.rs makes
// the input bring this one there (`toward`), and only the system's is seen.
//
// FANG_SURVHUD_LOG=1 writes what it shows to stderr when that changes (tools/check-map.sh).

use fang::color::Color;
use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_LESS, KEY_M, KEY_MORE};
use fang::math::{cos, exp2, log2, sin, TWO_PI};
use fangvk::gpu::{words_pieces, words_width, Gpu};
use fangvk::typing;
use worldgen::roads::{HAMLET, TOWN, VILLAGE};
use worldlib::game::{seed_name, Game};
use worldlib::markers::{world_of, LONGEST};
use worldlib::worldmap::{rough_n, Baker, Sheet, Strip, GRID, CITY, HOUSES_TO, LANDMARK, METRE, ROUGH, COAST, ROAD_GRAVEL, ROAD_MAJOR, ROAD_RUNWAY, ROAD_STREET, ROAD_TRACK, FENCE, ZOOMS};

use crate::ink::{GREY, PLATE, SOFT, WHITE};
use crate::online::beside;

const FIRST_ZOOM: usize = 1;
const GLIDE: f32 = 18.0; // how fast the view comes to the zoom that is wanted: half of what is left in 1/18 s
const HAMLETS_TO: usize = 2; // the widest zoom with the hamlets' names ...
const VILLAGES_TO: usize = 3; // ... and with the villages', and with the hamlets' marks
const MARKS: usize = 6000; // of those the landmarks' names may have
const PIN: f64 = 14.0; // the width of a marker's pin in a frame of 720 lines
const KEEP: usize = 25000; // vertices of the overlay the names leave to what is drawn after them (one name is some 800)

const CLICK: i32 = 5; // pixels the mouse may move in a click on a marker

const BACK: Color = PLATE;
const LINE: Color = Color { r: 220, g: 230, b: 220 };
const WATER: Color = Color { r: 62, g: 108, b: 146 };
const SHORE: Color = Color { r: 48, g: 74, b: 92 };
const COUNTRY: Color = Color { r: 214, g: 200, b: 160 };
const MAJOR: Color = Color { r: 236, g: 190, b: 96 };
const GRAVEL: Color = Color { r: 186, g: 172, b: 140 };
const TRACK: Color = Color { r: 142, g: 112, b: 76 };
const WIRE: Color = Color { r: 52, g: 58, b: 60 }; // a compound's fence
const STREET: Color = Color { r: 226, g: 222, b: 208 };
const RUNWAY: Color = Color { r: 72, g: 76, b: 84 };
const HOUSE: Color = Color { r: 92, g: 62, b: 52 };
const CRATE: Color = Color { r: 240, g: 140, b: 40 };
const MARK: Color = Color { r: 90, g: 200, b: 255 };
const PLAYER: Color = Color { r: 235, g: 64, b: 56 };

// The markers are kept in a file beside the settings', if those are kept.
const FILE: &str = "fang-markers.txt";

pub fn load_markers(game: &mut Game, settings: Option<&str>) {
    if let Some(s) = settings {
        if let Ok(text) = std::fs::read_to_string(beside(s, FILE)) {
            game.markers.read(&text);
        }
    }
}

// Once a frame: writes them when one was set, named or taken away.
pub fn save_markers(game: &mut Game, settings: Option<&str>) {
    if !game.markers.changed {
        return;
    }
    game.markers.changed = false;
    if let Some(s) = settings {
        let path = beside(s, FILE);
        if let Err(e) = std::fs::write(&path, format!("# FangEngine: the map's markers. Seed, island, x, y, name\n{}", game.markers.text())) {
            eprintln!("worldvk: cannot write {}: {}", path, e);
        }
    }
}

#[derive(Clone, Copy)]
struct CachedTri {
    at: [[f32; 2]; 3],
    color: [[u8; 4]; 3],
}

#[derive(Clone, Copy, PartialEq)]
struct MapCacheKey {
    x_bits: u64,
    y_bits: u64,
    half_bits: u64,
    zoom: usize,
    fw: i32,
    fh: i32,
    x0: i32,
    y0: i32,
    side: i32,
    under: [u64; 6], // the sheet under it, if there is one: which, and how much is on it
    sheet_zoom: usize,
    sheet_cx: u64,
    sheet_cy: u64,
    sheet_half: u64,
    sheet_cell: u64,
    sheet_gx: u64,
    sheet_gy: u64,
    sheet_n: i32,
    len_ground: usize,
    len_water: usize,
    len_discs: usize,
    len_streams: usize,
    len_roads: usize,
    len_houses: usize,
    len_placed: usize,
    len_places: usize,
    edits_stamp: u32,
    seed_sh: u32,
    seed_relief: bool,
    seed_island: u32,
    seed_rivers: bool,
    organic: bool,
    laid: bool,
}

fn cache_key(x: f64, y: f64, half: f64, zoom: usize, fw: i32, fh: i32, x0: i32, y0: i32, side: i32, sheet: &Sheet, under: Option<&Sheet>, game: &Game) -> MapCacheKey {
    let below = match under {
        Some(s) => [s.zoom as u64 + 1, s.cx.to_bits(), s.cy.to_bits(), s.ground.len() as u64, (s.water.len() + s.discs.len() + s.streams.len() + s.placed.len()) as u64, (s.roads.len() + s.houses.len()) as u64],
        None => [0; 6],
    };
    let seed = &game.world.seed;
    MapCacheKey {
        x_bits: x.to_bits(),
        y_bits: y.to_bits(),
        half_bits: half.to_bits(),
        zoom: zoom,
        fw: fw,
        fh: fh,
        x0: x0,
        y0: y0,
        side: side,
        under: below,
        sheet_zoom: sheet.zoom,
        sheet_cx: sheet.cx.to_bits(),
        sheet_cy: sheet.cy.to_bits(),
        sheet_half: sheet.half.to_bits(),
        sheet_cell: sheet.cell.to_bits(),
        sheet_gx: sheet.gx.to_bits(),
        sheet_gy: sheet.gy.to_bits(),
        sheet_n: sheet.n,
        len_ground: sheet.ground.len(),
        len_water: sheet.water.len(),
        len_discs: sheet.discs.len(),
        len_streams: sheet.streams.len(),
        len_roads: sheet.roads.len(),
        len_houses: sheet.houses.len(),
        len_placed: sheet.placed.len(),
        len_places: sheet.places.len(),
        edits_stamp: game.world.edits_stamp,
        seed_sh: seed.sh,
        seed_relief: seed.relief,
        seed_island: seed.island,
        seed_rivers: seed.rivers,
        organic: game.world.organic,
        laid: seed.laid(),
    }
}

fn same_rects(a: &[[i32; 4]], b: &[[i32; 4]]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        if a[i] != b[i] {
            return false;
        }
    }
    true
}

struct TriBuf<'a> {
    verts: &'a mut Vec<CachedTri>,
    room: usize,
    truncated: bool,
}

impl<'a> TriBuf<'a> {
    fn room_left(&self) -> usize {
        self.room.saturating_sub(self.verts.len() * 3)
    }

    fn tri(&mut self, at: [[f32; 2]; 3], color: [[u8; 4]; 3]) {
        if self.verts.len() * 3 + 3 > self.room {
            self.truncated = true;
            return;
        }
        self.verts.push(CachedTri { at: at, color: color });
    }

    fn panel(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color, alpha: f32) {
        if w <= 0 || h <= 0 {
            return;
        }
        if self.verts.len() * 3 + 6 > self.room {
            self.truncated = true;
            return;
        }
        let a = (alpha.max(0.0).min(1.0) * 255.0 + 0.5) as u8;
        let k = [c.r, c.g, c.b, a];
        let x0 = x as f32;
        let y0 = y as f32;
        let x1 = (x + w) as f32;
        let y1 = (y + h) as f32;
        self.verts.push(CachedTri { at: [[x0, y0], [x1, y0], [x1, y1]], color: [k, k, k] });
        self.verts.push(CachedTri { at: [[x0, y0], [x1, y1], [x0, y1]], color: [k, k, k] });
    }

    // Words as Gpu::hud_words draws them, kept for reuse.
    fn label(&mut self, x: i32, y: i32, scale: i32, c: Color, alpha: f32, text: &str) {
        words_pieces(x, y, scale, text, |x, y, w, h, rim| {
            if rim {
                self.panel(x, y, w, h, PLATE, 0.55 * alpha);
            } else {
                self.panel(x, y, w, h, c, alpha);
            }
        });
    }
}

pub struct MapView {
    pub open: bool,
    pub can_draw: bool, // the richer look is on: without it there is no map
    zoom: usize, // the one that is wanted, of ZOOMS
    half: f64,   // metres from the middle of the view to its edge, on their way to that
    was_open: bool,
    x: f64, // the middle of the view
    y: f64,
    placed: bool,   // x and y say something
    dragged: bool,  // it was moved by hand: it follows the player again when it is opened anew
    gps: bool,
    at: (f64, f64),       // the pointer, pixels from the middle of the map
    pub system: bool,     // the system's pointer is there already: none is drawn
    held: bool,           // the left button went down on the map and still is
    press: Option<usize>, // on this marker, and the mouse has not moved since: a click if it is let go now
    moved: i32,           // pixels since it went down
    naming: Option<(usize, String)>, // the marker whose name is being typed, and what there is of it
    baker: Baker,
    pub size: (i32, i32), // of the frame, pixels
    full: bool, // the last drawing left the overlay no room for the rest of the screen
    prev_keys: u64,
    prev_buttons: u8,
    log: bool,
    logged: String,
    cached_key: Option<MapCacheKey>,
    cached_tris: Vec<CachedTri>,
    cached_tris_room: usize,
    cached_tris_truncated: bool,
    cached_labels_key: Option<MapCacheKey>,
    cached_marks: Vec<[i32; 4]>,
    cached_label_tris: Vec<CachedTri>,
    cached_labels_room: usize,
    cached_labels_truncated: bool,
}

impl MapView {
    pub fn new() -> MapView {
        MapView {
            open: false,
            can_draw: true,
            zoom: FIRST_ZOOM,
            half: ZOOMS[FIRST_ZOOM],
            was_open: false,
            x: 0.0,
            y: 0.0,
            placed: false,
            dragged: false,
            gps: true,
            at: (0.0, 0.0),
            system: false,
            held: false,
            press: None,
            moved: 0,
            naming: None,
            baker: Baker::new(),
            size: (1280, 720),
            full: false,
            prev_keys: 0,
            prev_buttons: 0,
            log: std::env::var("FANG_SURVHUD_LOG").is_ok(),
            logged: String::new(),
            cached_key: None,
            cached_tris: Vec::new(),
            cached_tris_room: 0,
            cached_tris_truncated: false,
            cached_labels_key: None,
            cached_marks: Vec::new(),
            cached_label_tris: Vec::new(),
            cached_labels_room: 0,
            cached_labels_truncated: false,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.dragged = false;
        self.at = (0.0, 0.0);
        self.held = false;
        self.press = None;
        self.naming = None;
    }

    // A marker's name is being typed: the keys are not the game's.
    pub fn naming(&self) -> bool {
        self.open && self.naming.is_some()
    }

    // Escape: the name stays what it was.
    pub fn stop_naming(&mut self) {
        self.naming = None;
    }

    // What was typed while a name is.
    pub fn typed(&mut self, text: &str, game: &mut Game) {
        for c in text.chars() {
            if c == typing::ENTER {
                self.name_it(game);
            } else if let Some(n) = self.naming.as_mut() {
                if c == typing::BACKSPACE {
                    n.1.pop();
                } else if (c.is_ascii_graphic() || c == ' ') && c != typing::CONSOLE && n.1.len() < LONGEST && !(c == ' ' && n.1.is_empty()) {
                    n.1.push(c);
                }
            }
        }
    }

    fn name_it(&mut self, game: &mut Game) {
        if let Some((i, name)) = self.naming.take() {
            game.markers.rename(i, &name);
            self.tell(game, "named", i);
        }
    }

    fn tell(&self, game: &Game, what: &str, i: usize) {
        if self.log && i < game.markers.list.len() {
            let m = &game.markers.list[i];
            eprintln!("survhud: marker {} {} at {} {}", what, m.name, m.x as i64, m.y as i64);
        }
    }

    // The motion that brings the pointer to the pixel (x, y) of the frame.
    pub fn toward(&self, x: i32, y: i32, game: &Game) -> (i32, i32) {
        let (x0, y0, side) = square(self.size.0, self.size.1, game);
        let half = side / 2;
        let to = ((x - x0 - half).max(-half).min(half), (y - y0 - half).max(-half).min(half));
        (to.0 - self.at.0 as i32, to.1 - self.at.1 as i32)
    }

    // The marker under the pointer, the nearest if there are several. `per`: pixels a game unit.
    fn under(&self, game: &Game, per: f64) -> Option<usize> {
        let u = unit_of(self.size.1) as f64;
        let mut best = 1.0e18;
        let mut found: Option<usize> = None;
        for i in game.markers.here(&world_of(&game.world)) {
            let m = &game.markers.list[i];
            let dx = (m.x - self.x) * per - self.at.0;
            let dy = (m.y - self.y) * per - PIN * 0.6 * u - self.at.1; // the middle of the pin, which stands on its place
            if dx.abs() <= 0.5 * PIN * u && dy.abs() <= 0.75 * PIN * u && dx * dx + dy * dy < best {
                best = dx * dx + dy * dy;
                found = Some(i);
            }
        }
        found
    }

    // What the game may see of this frame's input.
    pub fn for_game(&self, input: &Input) -> Input {
        if !self.open {
            return *input;
        }
        Input {
            keys: if self.naming.is_some() { 0 } else { input.keys & !(KEY_LESS | KEY_MORE) },
            dt: input.dt,
            buttons: input.buttons & !(BUTTON_LEFT | BUTTON_RIGHT),
            dx: 0, // the mouse moves the pointer, not the camera
            dy: 0,
            wheel: 0,
        }
    }

    // Once a frame, after the game's update, with the whole input.
    pub fn update(&mut self, input: &Input, game: &mut Game) {
        let pressed = if self.naming() { 0 } else { input.keys & !self.prev_keys };
        self.prev_keys = input.keys;
        let clicked = input.buttons & !self.prev_buttons;
        self.prev_buttons = input.buttons;
        let mut may = self.can_draw;
        self.gps = true;
        if let Some(s) = &game.survival {
            may = may && s.map && !s.dead && !s.ui_open();
            self.gps = s.gps;
        }
        if let Some(l) = &game.led {
            may = may && !l.bag_open; // (M carries a stack there)
        }
        if may && pressed & KEY_M != 0 {
            self.toggle();
        }
        if !may {
            self.open = false;
            self.naming = None;
        }
        // a round's circle is small on the widest views: the map opens at the nearest one that shows it
        if let (true, false, Some(r)) = (self.open, self.was_open, game.round()) {
            self.zoom = if r.now.current.r as f64 > ZOOMS[0] * METRE { 1 } else { 0 };
        }
        // Airlift: it opens at the nearest one that shows where the job goes, or the jobs one may take
        if let (true, false, Some(a), Some(f)) = (self.open, self.was_open, &game.airlift, &game.flight) {
            let (x, y, _z) = f.pos_game();
            let far = a.job.iter().chain(a.offers.iter().filter(|_| a.job.is_none())).map(|j| (a.pads[j.to].x - x).hypot(a.pads[j.to].y - y)).fold(0.0, f64::max);
            while self.zoom + 1 < ZOOMS.len() && ZOOMS[self.zoom] * METRE < 1.1 * far {
                self.zoom += 1;
            }
        }
        if !self.was_open {
            self.half = ZOOMS[self.zoom];
        }
        self.was_open = self.open;
        if self.open {
            self.move_view(input, pressed, clicked, game);
            self.baker.step(&mut game.world, self.x, self.y, self.zoom);
        }
        if self.log {
            let line = format!("map open {} zoom {} at {} {} dragged {} on show {} finished {} full {}", self.open, self.zoom, self.x as i64, self.y as i64, self.dragged, self.baker.on_show(), self.baker.finished(), self.full);
            if line != self.logged {
                eprintln!("survhud: {}", line);
                self.logged = line;
            }
        }
    }

    fn move_view(&mut self, input: &Input, pressed: u64, clicked: u8, game: &mut Game) {
        if !self.placed {
            let p = game.start_place();
            self.x = p.0;
            self.y = p.1;
            self.placed = true;
        }
        let side = side_of(self.size.0, self.size.1, game).max(1);
        let half = (side / 2) as f64;
        self.at.0 = (self.at.0 + (input.dx as f64)).max(-half).min(half);
        self.at.1 = (self.at.1 + (input.dy as f64)).max(-half).min(half);
        let was = 2.0 * self.half * METRE / (side as f64); // game units a pixel
        let closer = pressed & KEY_MORE != 0 || input.wheel > 0;
        let wider = pressed & KEY_LESS != 0 || input.wheel < 0;
        if closer && self.zoom > 0 {
            self.zoom -= 1;
        } else if wider && self.zoom + 1 < ZOOMS.len() {
            self.zoom += 1;
        }
        self.half = glide(self.half, ZOOMS[self.zoom], input.dt);
        let unit = 2.0 * self.half * METRE / (side as f64);
        if self.dragged || !self.gps {
            // what the pointer is on stays under it; while the map follows the player they stay in the middle
            self.x += self.at.0 * (was - unit);
            self.y += self.at.1 * (was - unit);
        }
        if clicked & (BUTTON_LEFT | BUTTON_RIGHT) != 0 {
            self.name_it(game); // a click anywhere ends a name as Enter does
        }
        if clicked & BUTTON_LEFT != 0 {
            self.held = true;
            self.moved = 0;
            self.press = self.under(game, 1.0 / unit);
        }
        if input.buttons & BUTTON_LEFT == 0 {
            if let Some(i) = self.press.take() {
                if self.held {
                    self.naming = Some((i, String::new()));
                }
            }
            self.held = false;
        }
        if self.held && (input.dx != 0 || input.dy != 0) {
            self.moved = self.moved.saturating_add(input.dx.abs()).saturating_add(input.dy.abs());
            if self.moved > CLICK {
                self.press = None;
            }
            if self.press.is_none() {
                self.x -= (input.dx as f64) * unit;
                self.y -= (input.dy as f64) * unit;
                self.dragged = true;
            }
        }
        if self.gps && !self.dragged {
            let p = game.at();
            self.x = p.0;
            self.y = p.1;
        }
        if clicked & BUTTON_RIGHT != 0 && !self.held {
            match self.under(game, 1.0 / unit) {
                Some(i) => {
                    self.tell(game, "gone", i);
                    game.markers.remove(i);
                }
                None => {
                    if game.markers.add(&world_of(&game.world), self.x + self.at.0 * unit, self.y + self.at.1 * unit) {
                        self.tell(game, "set", game.markers.list.len() - 1);
                    }
                }
            }
        }
    }

    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game) {
        if !self.open {
            return;
        }
        let fw = gpu.width();
        let fh = gpu.height();
        let u = unit_of(fh);
        let pad = (10.0 * u) as i32;
        let head = (HEAD * u) as i32;
        let (x0, y0, side) = square(fw, fh, game);
        let text = ((1.35 * u) + 0.5).max(1.0) as i32;
        let wide = side + 2 * pad;
        let high = side + 2 * head + 2 * pad;
        let ox = x0 - pad;
        let oy = y0 - pad - head;
        let words = crate::screen::size(14.0 * u); // over and under the map
        if !(game.aboard() || game.driving() || game.boating()) {
            gpu.hud_panel(0, 0, fw, fh, BACK, 0.45);
        }
        gpu.hud_panel(ox, oy, wide, high, BACK, 0.96);
        let v = View { x0: ox + pad, y0: oy + pad + head, side: side, u: u, text: text, x: self.x, y: self.y, per: (side as f64) / (2.0 * self.half * METRE), hole: [0.0; 4] };
        // what is shown is the zoom's the view is nearest to by now
        let zoom = level(self.half);
        let layers = self.baker.layers(self.x, self.y, self.half * METRE, zoom);
        if layers.is_empty() {
            return;
        }
        let sheet = layers[layers.len() - 1];
        let under = if layers.len() > 1 { Some(layers[0]) } else { None };
        let key = cache_key(self.x, self.y, self.half, zoom, fw, fh, v.x0, v.y0, side, sheet, under, game);
        let room_static = gpu.hud_room();
        let need_static = match self.cached_key {
            Some(k) => k != key || (self.cached_tris_truncated && room_static != self.cached_tris_room),
            None => true,
        };
        if need_static {
            self.cached_tris.clear();
            let mut buf = TriBuf { verts: &mut self.cached_tris, room: room_static, truncated: false };
            if let Some(s) = under {
                // (what the sheet over it will hide is left out; its last cells may not be drawn)
                let skip = skip_of(&v, sheet.cell);
                let (gx, gy, wide) = (sheet.gx, sheet.gy, ((sheet.n / skip * skip) as f64) * sheet.cell);
                let below = View { hole: [v.sx(gx), v.sy(gy), v.sx(gx + wide), v.sy(gy + wide)], ..v };
                paint(&mut buf, &below, s, zoom);
            }
            paint(&mut buf, &v, sheet, zoom);
            for i in 1..4 {
                buf.panel(v.x0 + side * i / 4, v.y0, 1, side, LINE, 0.18);
                buf.panel(v.x0, v.y0 + side * i / 4, side, 1, LINE, 0.18);
            }
            self.cached_tris_truncated = buf.truncated;
            self.cached_tris_room = room_static;
            self.cached_key = Some(key);
        }
        for i in 0..self.cached_tris.len() {
            let t = self.cached_tris[i];
            gpu.hud_triangle(t.at, t.color);
        }
        let marks = self.marks(gpu, &v, game);
        let room_labels = gpu.hud_room();
        let need_labels = match self.cached_labels_key {
            Some(k) => {
                k != key
                    || !same_rects(&self.cached_marks, &marks)
                    || (room_labels != self.cached_labels_room && (self.cached_labels_truncated || room_labels < self.cached_label_tris.len() * 3 + KEEP))
            }
            None => true,
        };
        if need_labels {
            self.cached_label_tris.clear();
            let mut buf = TriBuf { verts: &mut self.cached_label_tris, room: room_labels, truncated: false };
            names(zoom, &mut buf, &v, sheet, &marks);
            self.cached_labels_truncated = buf.truncated;
            self.cached_labels_room = room_labels;
            self.cached_labels_key = Some(key);
            self.cached_marks = marks;
        }
        for i in 0..self.cached_label_tris.len() {
            let t = self.cached_label_tris[i];
            gpu.hud_triangle(t.at, t.color);
        }
        if let Some(b) = &game.boats {
            if let Some(at) = b.left_at {
                boat_mark(gpu, &v, at);
            }
        }
        // Airlift: how far the tank goes, the way of the job, and the colonies (airliftdraw.rs has the rest)
        if let (Some(a), Some(f)) = (&game.airlift, &game.flight) {
            let (px, py, _pz) = f.pos_game();
            let mut tris: Vec<CachedTri> = Vec::new();
            let mut buf = TriBuf { verts: &mut tris, room: gpu.hud_room(), truncated: false };
            ring(&mut buf, &v, [px, py, survival::airlift::reach(a.fuel, a.weight()) * METRE], 1.6 * u, WHITE);
            let mut from = (px, py);
            for p in a.goal().map(|g| g.0).iter().chain(a.job.iter().map(|j| &a.pads[j.to])) {
                strip(&mut buf, &v, &Strip { x0: from.0, y0: from.1, x1: p.x, y1: p.y, hw: 0.0, kind: ROAD_RUNWAY }, 1.6 * u, WHITE);
                from = (p.x, p.y);
            }
            for i in 0..tris.len() {
                gpu.hud_triangle(tris[i].at, tris[i].color);
            }
            for i in 0..a.pads.len() {
                let (c, x, y) = (&a.colonies[i], v.sx(a.pads[i].x), v.sy(a.pads[i].y));
                let e = v.edges();
                if x < e[0] + 9.0 * u || x > e[2] - 9.0 * u || y < e[1] + 9.0 * u || y > e[3] - 9.0 * u {
                    continue;
                }
                // (a diamond: a town's mark is a square)
                for (r, color) in [(8.5 * u, BACK), (6.5 * u, if c.lost { LINE } else if c.siege || c.stores < 0.25 { crate::ink::RED } else { WHITE })] {
                    gpu.hud_triangle([[x - r, y], [x, y - r], [x + r, y]], [[color.r, color.g, color.b, 255]; 3]);
                    gpu.hud_triangle([[x - r, y], [x + r, y], [x, y + r]], [[color.r, color.g, color.b, 255]; 3]);
                }
            }
            for (i, _m, b) in colony_names(gpu, &v, game) {
                gpu.hud_panel(b[0] + 1, b[1] + 1, b[2] - b[0] - 2, b[3] - b[1] - 2, BACK, 0.72);
                gpu.hud_words(b[0] + 3, b[1] + 2, v.text, WHITE, 1.0, &a.colonies[i].name);
            }
        }
        // a round: the circle as it is, and the one it closes to (royale.rs)
        if let Some(r) = game.round() {
            let mut tris: Vec<CachedTri> = Vec::new();
            let mut buf = TriBuf { verts: &mut tris, room: gpu.hud_room(), truncated: false };
            if r.now.next != r.now.current {
                ring(&mut buf, &v, r.placed(r.now.next), 1.6 * u, CRATE);
            }
            ring(&mut buf, &v, r.placed(r.now.current), 2.6 * u, WHITE);
            // the aeroplane's way from the place where one may jump to where everybody is put out, while he is in it
            if r.aboard {
                let (a, b) = (r.line.at(r.line.opens), r.line.at(r.line.shuts));
                strip(&mut buf, &v, &Strip { x0: a[0], y0: a[1], x1: b[0], y1: b[1], hw: 0.0, kind: ROAD_RUNWAY }, 1.6 * u, WHITE);
            }
            for i in 0..tris.len() {
                gpu.hud_triangle(tris[i].at, tris[i].color);
            }
        }
        // the radio tower's answer: its crate, until somebody has been at it
        if let Some(c) = game.survival.as_ref().and_then(|s| s.drops.answer) {
            if !c.open {
                let (x, y) = (v.sx(c.x), v.sy(c.y));
                let r = 5.0 * u;
                let mut tris: Vec<CachedTri> = Vec::new();
                let mut buf = TriBuf { verts: &mut tris, room: gpu.hud_room(), truncated: false };
                v.fill(&mut buf, x - r - u, y - r - u, x + r + u, y + r + u, BACK);
                v.fill(&mut buf, x - r, y - r, x + r, y + r, CRATE);
                v.fill(&mut buf, x - r, y - 0.8 * u, x + r, y + 0.8 * u, BACK);
                for i in 0..tris.len() {
                    gpu.hud_triangle(tris[i].at, tris[i].color);
                }
            }
        }
        if self.gps {
            arrow(gpu, &v, game);
        }
        let at = (20.0 * u) as i32;
        gpu.hud_panel(v.x0 + side - at - (6.0 * u) as i32, v.y0 + (6.0 * u) as i32, at, at, BACK, 0.78);
        gpu.hud_words(v.x0 + side - (6.0 * u) as i32 - (at + 5 * text) / 2, v.y0 + (6.0 * u) as i32 + (at - 7 * text) / 2, text, WHITE, 1.0, "N");
        scale_bar(gpu, &v, zoom);

        let top = oy + (pad + head - 7 * words) / 2;
        let title = if self.gps { nearest(sheet, game) } else { "Map".to_string() };
        gpu.hud_words(v.x0, top, words, WHITE, 1.0, &title);
        let told = match &game.survival {
            Some(s) if s.round.is_some() => String::new(),
            Some(s) => format!("Day {}, {}", s.clock.day, s.clock.label()),
            None => format!("Seed {}", seed_name(game.world.seed_idx)),
        };
        gpu.hud_words(v.x0 + side - gpu.hud_words_width(words, &told), top, words, GREY, 1.0, &told);
        let back = self.dragged && self.gps;
        let foot: &[&str] = if self.naming.is_some() {
            &["", "Type a name", "Enter", "keep", "Esc", "leave it"]
        } else if self.under(game, v.per).is_some() && !self.held {
            &["Left click", "name", "Right click", "remove"]
        } else if back {
            &["M", "close", "Wheel", "zoom", "Right click", "marker", "M M", "back to you"]
        } else {
            &["M", "close", "Wheel", "zoom", "Drag", "move", "Right click", "marker"]
        };
        // (a small map, beside a car's instruments, has smaller words here)
        let mut size = words;
        while size > 1 && foot.iter().map(|t| gpu.hud_words_width(size, t) + 7 * size).sum::<i32>() > side {
            size -= 1;
        }
        let mut x = v.x0;
        for (i, words) in foot.iter().enumerate() {
            gpu.hud_words(x, v.y0 + side + (head + pad - 7 * size) / 2, size, if i % 2 == 0 { WHITE } else { GREY }, 1.0, words);
            x += gpu.hud_words_width(size, words) + if words.is_empty() { 0 } else if i % 2 == 0 { 4 * size } else { 10 * size };
        }
        let (px, py) = ((v.x0 + side / 2) as f32 + self.at.0 as f32, (v.y0 + side / 2) as f32 + self.at.1 as f32);
        if self.held && self.press.is_none() {
            drag_mark(gpu, px, py, u);
        } else if !self.system {
            pointer(gpu, px, py, u);
        }
        self.full = gpu.hud_room() < KEEP / 2;
    }

    // The markers of this world and their names; what the names take.
    fn marks(&self, gpu: &mut Gpu, v: &View, game: &Game) -> Vec<[i32; 4]> {
        let mut taken: Vec<[i32; 4]> = Vec::new();
        for i in game.markers.here(&world_of(&game.world)) {
            let m = &game.markers.list[i];
            let (x, y) = (v.sx(m.x), v.sy(m.y));
            let e = v.edges();
            let z = PIN as f32 * v.u;
            if x < e[0] + 0.5 * z || x > e[2] - 0.5 * z || y < e[1] + 1.3 * z || y > e[3] {
                continue;
            }
            pin(gpu, x, y, z);
            let mut name = m.name.clone();
            let mut edited = false;
            if let Some(n) = &self.naming {
                if n.0 == i {
                    edited = true;
                    name = format!("{}_", n.1);
                }
            }
            if !edited && gpu.hud_room() < KEEP {
                continue;
            }
            let w = gpu.hud_words_width(v.text, &name);
            let h = 7 * v.text;
            let lx = (x as i32 - w / 2).max(v.x0 + 3).min(v.x0 + v.side - w - 3);
            let ly = (y as i32 + 5).min(v.y0 + v.side - h - 3);
            if edited {
                gpu.hud_panel(lx - 5, ly - 4, w + 10, h + 8, MARK, 1.0);
                gpu.hud_panel(lx - 4, ly - 3, w + 8, h + 6, BACK, 1.0);
            } else {
                gpu.hud_panel(lx - 2, ly - 1, w + 4, h + 2, BACK, 0.72);
            }
            gpu.hud_words(lx, ly, v.text, WHITE, 1.0, &name);
            taken.push([lx - 3, ly - 2, lx + w + 3, ly + h + 2]);
            taken.push([(x - 0.5 * z) as i32, (y - 1.3 * z) as i32, (x + 0.5 * z) as i32, y as i32]);
        }
        // (the towns' names keep off those of Airlift's colonies)
        for c in colony_names(gpu, v, game).iter() {
            taken.push(c.1);
            taken.push(c.2);
        }
        taken
    }

}

// Airlift's colonies in view: which, where the mark is, and the name's rectangle: under the mark, over it or beside it, wherever no other is.
fn colony_names(gpu: &Gpu, v: &View, game: &Game) -> Vec<(usize, [i32; 4], [i32; 4])> {
    let mut out: Vec<(usize, [i32; 4], [i32; 4])> = Vec::new();
    let a = match &game.airlift {
        Some(a) => a,
        None => return out,
    };
    let (r, h) = ((9.0 * v.u) as i32, 7 * v.text);
    let mark = |i: usize| {
        let (x, y) = (v.sx(a.pads[i].x) as i32, v.sy(a.pads[i].y) as i32);
        [x - r, y - r, x + r, y + r]
    };
    for i in 0..a.pads.len() {
        let m = mark(i);
        if m[0] < v.x0 || m[2] > v.x0 + v.side || m[1] < v.y0 || m[3] > v.y0 + v.side {
            continue;
        }
        let (x, y) = (m[0] + r, m[1] + r);
        let w = gpu.hud_words_width(v.text, &a.colonies[i].name);
        for (lx, ly) in [(x - w / 2, y + r + 2), (x - w / 2, y - r - h - 2), (x + r + 4, y - h / 2), (x - r - w - 4, y - h / 2)] {
            let lx = lx.max(v.x0 + 3).min(v.x0 + v.side - w - 3);
            let b = [lx - 3, ly - 2, lx + w + 3, ly + h + 2];
            let meets = |t: &[i32; 4]| b[0] < t[2] && b[2] > t[0] && b[1] < t[3] && b[3] > t[1];
            if ly < v.y0 + 3 || ly + h > v.y0 + v.side - 3 || out.iter().any(|t| meets(&t.2)) || (0..a.pads.len()).any(|k| meets(&mark(k))) {
                continue;
            }
            out.push((i, m, b));
            break;
        }
    }
    out
}

// The view's half width a frame of `dt` seconds later: the same share of the way each moment, by ratio, so that it looks as even out as in.
fn glide(half: f64, to: f64, dt: f32) -> f64 {
    let left = log2((to / half) as f32);
    let rest = left * exp2(-GLIDE * dt.max(0.0));
    if rest.abs() < 0.004 {
        return to;
    }
    half * (exp2(left - rest) as f64)
}

// The zoom whose view is nearest to one of `half` metres.
fn level(half: f64) -> usize {
    let mut z = 0;
    while z + 1 < ZOOMS.len() && half * half > ZOOMS[z] * ZOOMS[z + 1] {
        z += 1;
    }
    z
}

// A sheet: the ground, and what lies on it. (Of one for a nearer view than the zoom's no houses: there would be too many.)
fn paint(buf: &mut TriBuf, v: &View, sheet: &Sheet, zoom: usize) {
    let u = v.u;
    ground(buf, v, sheet);
    for i in 0..sheet.water.len() {
        let r = sheet.water[i];
        // a little over its edge, or the rows of a lake show gaps where they are rounded apart
        v.fill(buf, v.sx(r[0]), v.sy(r[1]), v.sx(r[2]) + 0.6, v.sy(r[3]) + 0.6, WATER);
    }
    for i in 0..sheet.discs.len() {
        disc(buf, v, sheet.discs[i]);
    }
    for i in 0..sheet.streams.len() {
        strip(buf, v, &sheet.streams[i], 1.3 * u, WATER);
    }
    // the narrowest a road is drawn, pixels
    let thin = if zoom <= 1 { 2.2 } else { 1.5 } * u;
    let houses = if zoom <= HOUSES_TO { sheet.houses.len() } else { 0 };
    for i in 0..houses {
        if !sheet.houses[i].gone {
            strip(buf, v, &sheet.houses[i].body, 1.2 * u, HOUSE);
        }
    }
    let placed = if zoom <= HOUSES_TO { sheet.placed.len() } else { 0 };
    for i in 0..placed {
        strip(buf, v, &sheet.placed[i], 1.2 * u, HOUSE);
    }
    for i in 0..sheet.roads.len() {
        let r = &sheet.roads[i];
        let (least, colour) = if r.kind == COAST { (1.6 * u, SHORE) } else if r.kind == ROAD_RUNWAY { (2.2 * u, RUNWAY) } else if r.kind == ROAD_STREET { (thin * 0.8, STREET) } else if r.kind == ROAD_MAJOR { (thin * 1.5, MAJOR) } else if r.kind == ROAD_GRAVEL { (thin * 0.8, GRAVEL) } else if r.kind == ROAD_TRACK { (thin * 0.6, TRACK) } else if r.kind == FENCE { (thin * 0.4, WIRE) } else { (thin, COUNTRY) };
        strip(buf, v, r, least, colour);
    }
}

// The towns' marks and names, the largest first: a name that would lie over another, or over `marks`, is left out.
fn names(zoom: usize, buf: &mut TriBuf, v: &View, sheet: &Sheet, marks: &[[i32; 4]]) {
    // the corners with the scale and the north
    let (left, foot, right) = (v.x0, v.y0 + v.side, v.x0 + v.side);
    let corner = (28.0 * v.u) as i32;
    let mut taken: Vec<[i32; 4]> = vec![[left, foot - corner, left + v.side / 4 + corner, foot], [right - corner, v.y0, right, v.y0 + corner]];
    for m in 0..marks.len() {
        taken.push(marks[m]);
    }
    let mut seen: Vec<[i32; 4]> = Vec::new(); // the place, where it is and its mark's half width
    for i in 0..sheet.places.len() {
        let p = &sheet.places[i];
        let x = v.sx(p.x) as i32;
        let y = v.sy(p.y) as i32;
        if x < v.x0 + 4 || x >= v.x0 + v.side - 4 || y < v.y0 + 4 || y >= v.y0 + v.side - 4 || (p.class == HAMLET && zoom > VILLAGES_TO) {
            continue;
        }
        let mut r = 0;
        if zoom >= 2 {
            // near by the streets are the mark
            r = ((if p.class == CITY { 7.0 } else if p.class >= TOWN { 4.5 } else if p.class == VILLAGE { 3.2 } else { 2.2 }) * v.u) as i32;
            buf.panel(x - r - 1, y - r - 1, 2 * r + 2, 2 * r + 2, BACK, 1.0);
            buf.panel(x - r, y - r, 2 * r, 2 * r, name_colour(p.class), 1.0);
        }
        seen.push([i as i32, x, y, r]);
    }
    // over all the marks; the few landmarks before the towns, whose names may use up what room there is
    seen.sort_by_key(|q| sheet.places[q[0] as usize].class != LANDMARK);
    for n in 0..seen.len() {
        let q = seen[n];
        let (i, x, y, r) = (q[0], q[1], q[2], q[3]);
        let p = &sheet.places[i as usize];
        let colour = name_colour(p.class);
        let unnamed = (p.class == HAMLET && zoom > HAMLETS_TO) || (p.class == VILLAGE && zoom > VILLAGES_TO);
        if unnamed {
            continue;
        }
        if buf.room_left() < if p.class == LANDMARK { KEEP - MARKS } else { KEEP } {
            buf.truncated = true;
            continue;
        }
        let w = words_width(v.text, &p.name);
        let h = 7 * v.text;
        let lx = (x - w / 2).max(v.x0 + 3).min(v.x0 + v.side - w - 3);
        // (a landmark's under its mark, for a town's is often over the same spot)
        let ly = if p.class == LANDMARK { (y + r + 4).min(v.y0 + v.side - h - 3) } else { (y - r - h - 4).max(v.y0 + 3) };
        let mut free = true;
        for k in 0..taken.len() {
            let t = taken[k];
            if lx - 3 < t[2] && lx + w + 3 > t[0] && ly - 2 < t[3] && ly + h + 2 > t[1] {
                free = false;
            }
        }
        if free {
            buf.panel(lx - 2, ly - 1, w + 4, h + 2, BACK, 0.72);
            buf.label(lx, ly, v.text, colour, 1.0, &p.name);
            taken.push([lx - 3, ly - 2, lx + w + 3, ly + h + 2]);
        }
    }
}

// Where the world is on the screen: the square of `side` pixels from (x0, y0) on, its middle at (x, y) of the world, `per` pixels a game unit.
struct View {
    x0: i32,
    y0: i32,
    side: i32,
    u: f32,
    text: i32,
    x: f64,
    y: f64,
    per: f64,
    hole: [f32; 4], // left, top, right, bottom of what need not be drawn: something will lie over it
}

impl View {
    fn sx(&self, x: f64) -> f32 {
        ((x - self.x) * self.per) as f32 + (self.x0 as f32) + 0.5 * (self.side as f32)
    }
    fn sy(&self, y: f64) -> f32 {
        ((y - self.y) * self.per) as f32 + (self.y0 as f32) + 0.5 * (self.side as f32)
    }
    // The square's edges: left, top, right, bottom.
    fn edges(&self) -> [f32; 4] {
        [self.x0 as f32, self.y0 as f32, (self.x0 + self.side) as f32, (self.y0 + self.side) as f32]
    }

    // Is a rectangle (corners in pixels) wholly in the hole?
    fn hidden(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        x0 > self.hole[0] && y0 > self.hole[1] && x1 < self.hole[2] && y1 < self.hole[3]
    }

    // A rectangle (corners in pixels), cut at the edges.
    fn fill(&self, buf: &mut TriBuf, x0: f32, y0: f32, x1: f32, y1: f32, c: Color) {
        let e = self.edges();
        let (a, b, d, f) = (x0.max(e[0]), y0.max(e[1]), x1.min(e[2]), y1.min(e[3]));
        if a >= d || b >= f || self.hidden(x0, y0, x1, y1) {
            return;
        }
        let k = [c.r, c.g, c.b, 255];
        buf.tri([[a, b], [d, b], [d, f]], [k, k, k]);
        buf.tri([[a, b], [d, f], [a, f]], [k, k, k]);
    }
}

const HEAD: f32 = 28.0; // the height of the lines over and under the map

// The size of what is drawn: 1 in a frame of 720 lines.
fn unit_of(fh: i32) -> f32 {
    ((fh as f32) / 720.0).max(0.7)
}

// Where the map lies in the frame: its left and upper edge, and its side.
fn square(fw: i32, fh: i32, game: &Game) -> (i32, i32, i32) {
    let u = unit_of(fh);
    let pad = (10.0 * u) as i32;
    let head = (HEAD * u) as i32;
    let side = side_of(fw, fh, game);
    let aboard = game.aboard() || game.driving() || game.boating();
    let oy = if aboard { pad } else { ((fh - side - 2 * head - 2 * pad) / 2).max(0) };
    ((fw - side - 2 * pad) / 2 + pad, oy + pad + head, side)
}

fn blend(a: Color, b: Color, t: f32) -> [f32; 3] {
    [(a.r as f32) * (1.0 - t) + (b.r as f32) * t, (a.g as f32) * (1.0 - t) + (b.g as f32) * t, (a.b as f32) * (1.0 - t) + (b.b as f32) * t]
}

// The map's width in a frame of fw x fh, pixels; in a car or a plane it is smaller and at the top, clear of the instruments. Not kept from
// the drawing: a drag has to move the map as far in a replay that does not draw (tape.rs).
fn side_of(fw: i32, fh: i32, game: &Game) -> i32 {
    (fh * (if game.aboard() || game.driving() || game.boating() { 60 } else { 80 }) / 100).min(fw * 68 / 100)
}

// Every how many cells of `small` game units the ground is drawn with: so many that no more are in view than for the sheet's own zoom, or little more.
fn skip_of(v: &View, small: f64) -> i32 {
    let across = (v.side as f64) / (small * v.per); // cells in view
    let mut skip = 1;
    while across / (skip as f64) > 1.25 * (GRID as f64) {
        skip *= 2;
    }
    skip
}

// The ground: the cells of the sheet that are in view, each shaded from corner to corner; the rough ones until all the others are there.
// Of a finer sheet (while a wider one is made) every second or fourth corner does.
fn ground(buf: &mut TriBuf, v: &View, s: &Sheet) {
    let e = v.edges();
    let (n, small, corners) = if s.whole() { (s.n, s.cell, &s.ground) } else { (rough_n(s.n), s.cell * (ROUGH as f64), &s.rough) };
    let wide = n + 1;
    let skip = skip_of(v, small);
    let cell = small * (skip as f64);
    let mut j = 0;
    while j + skip <= n {
        let y0 = v.sy(s.gy + (j as f64) * small);
        let y1 = v.sy(s.gy + (j as f64) * small + cell);
        if y1 > e[1] && y0 < e[3] {
            let mut i = 0;
            while i + skip <= n {
                let x0 = v.sx(s.gx + (i as f64) * small);
                let x1 = v.sx(s.gx + (i as f64) * small + cell);
                let last = ((j + skip) * wide + i + skip) as usize;
                if x1 > e[0] && x0 < e[2] && last < corners.len() && !v.hidden(x0, y0, x1, y1) {
                    let k = (j * wide + i) as usize;
                    let below = ((j + skip) * wide + i) as usize;
                    let four = [corners[k], corners[k + (skip as usize)], corners[below], corners[last]];
                    shade(buf, &e, [x0, y0, x1, y1], &four);
                }
                i += skip;
            }
        }
        j += skip;
    }
}

// One cell with a colour at each corner (top left, top right, bottom left, bottom right), cut at the edges.
fn shade(buf: &mut TriBuf, e: &[f32; 4], r: [f32; 4], c: &[Color; 4]) {
    let a = [r[0].max(e[0]), r[1].max(e[1]), r[2].min(e[2]), r[3].min(e[3])];
    let at = [[a[0], a[1]], [a[2], a[1]], [a[0], a[3]], [a[2], a[3]]];
    let mut k = [[0u8; 4]; 4];
    for i in 0..4 {
        let tx = (at[i][0] - r[0]) / (r[2] - r[0]);
        let ty = (at[i][1] - r[1]) / (r[3] - r[1]);
        let top = blend(c[0], c[1], tx);
        let foot = blend(c[2], c[3], tx);
        k[i] = [(top[0] + (foot[0] - top[0]) * ty) as u8, (top[1] + (foot[1] - top[1]) * ty) as u8, (top[2] + (foot[2] - top[2]) * ty) as u8, 255];
    }
    buf.tri([at[0], at[1], at[3]], [k[0], k[1], k[3]]);
    buf.tri([at[0], at[3], at[2]], [k[0], k[3], k[2]]);
}

// A far lake: an octagon, a square when it is tiny; left out when it is not wholly in view.
fn disc(buf: &mut TriBuf, v: &View, d: [f64; 3]) {
    let e = v.edges();
    let (x, y) = (v.sx(d[0]), v.sy(d[1]));
    let r = ((d[2] * v.per) as f32).max(1.2);
    if x - r < e[0] || y - r < e[1] || x + r > e[2] || y + r > e[3] {
        return;
    }
    if r < 3.0 {
        v.fill(buf, x - 0.9 * r, y - 0.9 * r, x + 0.9 * r, y + 0.9 * r, WATER);
        return;
    }
    let k = [WATER.r, WATER.g, WATER.b, 255];
    let q = 0.7071 * r;
    let rim = [[x + r, y], [x + q, y + q], [x, y + r], [x - q, y + q], [x - r, y], [x - q, y - q], [x, y - r], [x + q, y - q]];
    for i in 1..7 {
        buf.tri([rim[0], rim[i], rim[i + 1]], [k, k, k]);
    }
}

// A circle of the world (middle and radius) as a line `wide` pixels broad.
fn ring(buf: &mut TriBuf, v: &View, c: [f64; 3], wide: f32, color: Color) {
    if c[2] <= 0.0 {
        return;
    }
    let mut last = (c[0] + c[2], c[1]);
    for i in 1..49 {
        let a = i as f32 / 48.0 * TWO_PI;
        let at = (c[0] + c[2] * (cos(a) as f64), c[1] + c[2] * (sin(a) as f64));
        strip(buf, v, &Strip { x0: last.0, y0: last.1, x1: at.0, y1: at.1, hw: 0.0, kind: ROAD_RUNWAY }, wide, color);
        last = at;
    }
}

// A strip at least `least` pixels wide, its middle line cut at the edges.
fn strip(buf: &mut TriBuf, v: &View, s: &Strip, least: f32, c: Color) {
    let (ax, ay, bx, by) = (v.sx(s.x0), v.sy(s.y0), v.sx(s.x1), v.sy(s.y1));
    let hw = ((s.hw * v.per) as f32).max(0.5 * least);
    let e = v.edges();
    if v.hidden(ax.min(bx) - hw, ay.min(by) - hw, ax.max(bx) + hw, ay.max(by) + hw) {
        return;
    }
    if s.x0 == s.x1 || s.y0 == s.y1 {
        // along the axes: a rectangle, and at a road's ends half its width more, so that corners are whole
        let more = if s.kind >= ROAD_RUNWAY { 0.0 } else { hw };
        let (ex, ey) = if s.y0 == s.y1 { (more, hw) } else { (hw, more) };
        v.fill(buf, ax.min(bx) - ex, ay.min(by) - ey, ax.max(bx) + ex, ay.max(by) + ey, c);
        return;
    }
    // Liang and Barsky
    let (dx, dy) = (bx - ax, by - ay);
    let mut t0: f32 = 0.0;
    let mut t1: f32 = 1.0;
    let p = [-dx, dx, -dy, dy];
    let q = [ax - e[0] - hw, e[2] - hw - ax, ay - e[1] - hw, e[3] - hw - ay];
    for i in 0..4 {
        let r = q[i] / p[i];
        if p[i] < 0.0 {
            t0 = t0.max(r);
        } else {
            t1 = t1.min(r);
        }
    }
    if t0 >= t1 {
        return;
    }
    let long = (dx * dx + dy * dy).sqrt().max(0.001);
    let (nx, ny) = (-dy / long * hw, dx / long * hw);
    let (x0, y0, x1, y1) = (ax + t0 * dx, ay + t0 * dy, ax + t1 * dx, ay + t1 * dy);
    let k = [c.r, c.g, c.b, 255];
    buf.tri([[x0 - nx, y0 - ny], [x0 + nx, y0 + ny], [x1 + nx, y1 + ny]], [k, k, k]);
    buf.tri([[x0 - nx, y0 - ny], [x1 + nx, y1 + ny], [x1 - nx, y1 - ny]], [k, k, k]);
}

// A marker: a pin with its point at (x, y), `z` pixels wide.
pub fn pin(gpu: &mut Gpu, x: f32, y: f32, z: f32) {
    for pass in 0..2 {
        let (r, c, foot) = if pass == 0 { (0.5 * z, WHITE, y) } else { (0.5 * z - 1.5, MARK, y - 2.5) };
        let k = [c.r, c.g, c.b, 255];
        let cy = y - 0.8 * z;
        let q = 0.7071 * r;
        let rim = [[x, foot], [x + r, cy], [x + q, cy - q], [x, cy - r], [x - q, cy - q], [x - r, cy]];
        for i in 1..5 {
            gpu.hud_triangle([rim[0], rim[i + 1], rim[i]], [k, k, k]);
        }
    }
    let d = [BACK.r, BACK.g, BACK.b, 255];
    let (r, cy) = (0.17 * z, y - 0.8 * z);
    gpu.hud_triangle([[x - r, cy - r], [x + r, cy - r], [x + r, cy + r]], [d, d, d]);
    gpu.hud_triangle([[x - r, cy - r], [x + r, cy + r], [x - r, cy + r]], [d, d, d]);
}

// The pointer, its point at (x, y): white in a dark rim.
fn pointer(gpu: &mut Gpu, x: f32, y: f32, u: f32) {
    for pass in 0..2 {
        let c = if pass == 0 { BACK } else { WHITE };
        let k = [c.r, c.g, c.b, 255];
        let (z, x, y) = if pass == 0 { (19.0 * u, x, y) } else { (13.5 * u, x + 1.6 * u, y + 3.6 * u) };
        // the arrow is two triangles that share the line from its point to its notch
        let (tip, notch) = ([x, y], [x + 0.29 * z, y + 0.71 * z]);
        gpu.hud_triangle([tip, notch, [x, y + z]], [k, k, k]);
        gpu.hud_triangle([tip, [x + 0.71 * z, y + 0.71 * z], notch], [k, k, k]);
    }
}

// Instead of it while the map is dragged: four arrows, away from (x, y).
fn drag_mark(gpu: &mut Gpu, x: f32, y: f32, u: f32) {
    for pass in 0..2 {
        let (c, more) = if pass == 0 { (BACK, 1.5 * u) } else { (WHITE, 0.0) };
        let k = [c.r, c.g, c.b, 255];
        let (long, head, wide, bar) = (13.0 * u + 1.6 * more, 7.0 * u - more, 4.5 * u + 1.6 * more, 1.0 * u + more);
        for d in [[1.0f32, 0.0f32], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]] {
            // along d, and across it
            let p = |a: f32, b: f32| [x + d[0] * a - d[1] * b, y + d[1] * a + d[0] * b];
            gpu.hud_triangle([p(long, 0.0), p(head, wide), p(head, -wide)], [k, k, k]);
            gpu.hud_triangle([p(0.0, -bar), p(head, -bar), p(head, bar)], [k, k, k]);
            gpu.hud_triangle([p(0.0, -bar), p(head, bar), p(0.0, bar)], [k, k, k]);
        }
    }
}

// The player, pointing where the camera looks (yaw 0 is north).
fn arrow(gpu: &mut Gpu, v: &View, game: &Game) {
    let (px, py, yaw) = game.at();
    let (x, y) = (v.sx(px), v.sy(py));
    let e = v.edges();
    if x < e[0] || x > e[2] || y < e[1] || y > e[3] {
        return;
    }
    let (fx, fy) = (-sin(yaw), -cos(yaw));
    for pass in 0..2 {
        let (z, c) = if pass == 0 { (12.0 * v.u, WHITE) } else { (8.5 * v.u, PLAYER) };
        let k = [c.r, c.g, c.b, 255];
        let b = 0.6 * z;
        gpu.hud_triangle([[x + fx * z, y + fy * z], [x - fx * b + fy * b, y - fy * b - fx * b], [x - fx * b - fy * b, y - fy * b + fx * b]], [k, k, k]);
    }
}

// Where the boat one got out of last lies: a small hull in a white rim.
fn boat_mark(gpu: &mut Gpu, v: &View, at: (f64, f64)) {
    let (x, y) = (v.sx(at.0), v.sy(at.1));
    let e = v.edges();
    if x < e[0] || x > e[2] || y < e[1] || y > e[3] {
        return;
    }
    for pass in 0..2 {
        let (z, c) = if pass == 0 { (8.0 * v.u, WHITE) } else { (5.5 * v.u, PLAYER) };
        let k = [c.r, c.g, c.b, 255];
        gpu.hud_triangle([[x - z, y - 0.3 * z], [x + z, y - 0.3 * z], [x, y + 0.8 * z]], [k, k, k]);
    }
}

// A quarter of the zoom's view, low on the left, and how far that is.
fn scale_bar(gpu: &mut Gpu, v: &View, zoom: usize) {
    let metres = ZOOMS[zoom] * 0.5;
    let long = (metres * METRE * v.per + 0.5) as i32;
    let name = if metres < 1000.0 { format!("{} m", metres as i32) } else { format!("{} km", (metres / 1000.0) as i32) };
    let x = v.x0 + (8.0 * v.u) as i32;
    let y = v.y0 + v.side - (10.0 * v.u) as i32;
    let h = 7 * v.text;
    gpu.hud_panel(x - 4, y - h - 8, long + 8, h + 14, BACK, 0.6);
    gpu.hud_panel(x, y, long, 2, WHITE, 1.0);
    gpu.hud_panel(x, y - 3, 2, 5, WHITE, 1.0);
    gpu.hud_panel(x + long - 2, y - 3, 2, 5, WHITE, 1.0);
    gpu.hud_words(x + 6, y - h - 4, v.text, WHITE, 1.0, &name);
}

fn name_colour(class: i32) -> Color {
    // (what is no town is said a little lower)
    if class == LANDMARK { SOFT } else { WHITE }
}

// The town the player is in or nearest to.
fn nearest(sheet: &Sheet, game: &Game) -> String {
    let (px, py, _) = game.at();
    let mut best = 1.0e18;
    let mut found = sheet.places.len();
    for i in 0..sheet.places.len() {
        let p = &sheet.places[i];
        let d = (p.x - px) * (p.x - px) + (p.y - py) * (p.y - py);
        if d < best && p.class != LANDMARK {
            best = d;
            found = i;
        }
    }
    if found == sheet.places.len() {
        return "Map".to_string();
    }
    let p = &sheet.places[found];
    let metres = best.sqrt() / METRE;
    if metres < 150.0 {
        return p.name.clone();
    }
    let away = if metres < 1000.0 { format!("{} m", (metres / 10.0) as i32 * 10) } else { format!("{}.{} km", metres as i32 / 1000, metres as i32 % 1000 / 100) };
    format!("{}  {} {}", p.name, away, compass(p.x - px, p.y - py))
}

fn compass(dx: f64, dy: f64) -> &'static str {
    let ew = dx.abs() > 0.41 * dy.abs();
    let ns = dy.abs() > 0.41 * dx.abs();
    if ns && ew {
        return if dy < 0.0 { if dx > 0.0 { "NE" } else { "NW" } } else if dx > 0.0 { "SE" } else { "SW" };
    }
    if ns {
        return if dy < 0.0 { "N" } else { "S" };
    }
    if dx > 0.0 { "E" } else { "W" }
}
