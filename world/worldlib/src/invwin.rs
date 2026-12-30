// invwin - survival's inventory window, without its drawing: where everything sits (`Layout`), and what mouse, keys and pad do
// in it (`Window`). It is told what there is to show by a `View`, and asks for things with a list of survive::Action: it knows no
// Survival, so that another game (a shared world) can have the same window. worldvk's survhud.rs drives it, or onlinebag.rs in a shared
// world (with invshared.rs for what that asks of its server); invdraw.rs draws it.
//
// Under the hands, with a gun in them that takes parts, are its four places (docs/design/arms.md, "What is fitted"): a part of the bag is
// dragged there or onto the gun, and what is there is clicked or dragged off.
//
// Left the vicinity: the open container, a section for every garment within reach that is shown with its grid (its head is the garment,
// with "take all" at its right end), and what else lies on the ground within reach. In the middle the figure with the places on the
// body around it, the hands below. Right the grids of all that is worn, one under another. The two outer columns scroll (the wheel; by
// keys as the mark moves). A narrow frame has the places above and the two columns below.
//
// Mouse: the mark goes with the pointer. A click takes what lies in the vicinity (an empty garment with room inside, or one that has no
// slot, it makes a section of; a section's head it only marks); a double click uses, wears or takes in hand; a drag moves a thing to a
// cell, a place, a key of the hotbar, or (from one's own things) to the ground, which is the vicinity or anywhere outside the window.
// R turns what is dragged; Ctrl takes half a stack.
// Keys: the arrows (WASD) move the mark, Enter uses or takes it, M picks it up and puts it down, as a click then does (also on a
// key of the hotbar and on the ground), R turns it, X drops it, E takes all of the section that the mark is in (elsewhere as Enter; beside a container E is
// survive.rs's). The pad presses these keys (padkeys.rs). I closes (survive.rs), Escape too (main.rs).

use fang::host::{Input, BUTTON_LEFT, KEY_BRAKE, KEY_CTRL, KEY_DOWN, KEY_E, KEY_LEFT, KEY_M, KEY_R, KEY_RESTART, KEY_RIGHT, KEY_UP};
use survival::bag::{self, Bag, Cell, Entry, Stack, Verdict, BACK, FITTED, HANDS, HEAD, HOLSTER, INSIDE, LEGS, LYING, PLACES, SECOND, SHOULDER, SIDE, TOP, VEST};
use survival::fit::{self, Dest, Done, Fitted, Loaded};
use survival::item::{self, ItemId, Kind};
use survival::weapon;

use crate::invshared;
use crate::people::Outfit;
use crate::survive::Action;
use crate::survive_bag::there;
use crate::survive_within::OF_HOUSE;

pub const VICINITY_COLUMNS: u8 = 9; // the longest thing there is lies flat in so many
const LIST: f32 = 210.0; // how wide the list beside the window is, in a frame 720 high
pub const KEYS: usize = 9;
const DOUBLE_CLICK: f32 = 0.35;
// The mark is on nothing of one's own: X then drops nothing.
pub const NOWHERE: Cell = Cell { place: 255, x: 0, y: 0 };
pub const PLACE_WORDS: [&str; 10] = ["hands", "head", "top", "vest", "legs", "back", "shoulder", "melee", "shoulder 2", "sidearm"];

// The column a thing is in: the fixed middle, or one of the two that scroll.
pub const MIDDLE: u8 = 0;
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;

#[derive(Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x: x, y: y, w: w, h: h }
    }

    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    pub fn middle(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

// A thing within reach: on the ground, or in a house (survive_within.rs).
#[derive(Clone, Copy)]
pub struct Near<'a> {
    pub id: u32,
    pub item: ItemId,
    pub count: u16,
    pub cargo: &'a [Entry], // what is in it, if it is a garment (place INSIDE),
    pub known: bool,        // and whether that is known (a server may not have told yet)
}

// A garment within reach whose grid is shown where it lies.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    pub slot: u8, // its cells are those of place LYING + slot
    pub id: u32,
    pub title: Option<&'static str>, // another name than the garment's: a crate has the grid of a pack
    pub item: ItemId,
    pub cargo: &'a [Entry],
}

// The searched container.
#[derive(Clone, Copy)]
pub struct Found<'a> {
    pub title: &'a str,
    pub items: &'a [Stack],
}

// What the window knows of the guns' parts: what is on them, and the rounds that are loaded.
#[derive(Clone, Copy)]
pub struct Gunsmith {
    pub fitted: Fitted,
    pub loaded: Loaded,
}

// What the window shows.
pub struct View<'a> {
    pub gun: Option<Gunsmith>, // parts are fitted to guns here (the arms switch, in a game for one)
    pub list: &'a [Entry], // worn and carried
    pub hot: [Option<ItemId>; 9],
    pub round: bool, // Bag::round
    pub home: Option<Cell>, // where what is in the hands came from
    pub bag_open: bool,     // the bag itself is open (a container shows it without): X is then survive.rs's
    pub found: Option<Found<'a>>,
    pub shown: Vec<Shown<'a>>, // in the order of their slots
    pub near: Vec<Near<'a>>,   // the shown garments among them
    pub outfit: Outfit,        // of the figure
    pub mark: Cell,            // the marked cell when the window opens
    pub whose: &'static str,   // over the figure
    pub shared: Option<Shared>, // a world shared with others: its server says what may be done (invshared.rs)
}

#[derive(Clone, Copy)]
pub struct Shared {
    pub swims: bool, // nothing can be let fall in deep water
}

impl<'a> View<'a> {
    pub fn near_of(&self, id: u32) -> Option<Near<'a>> {
        for n in self.near.iter() {
            if n.id == id {
                return Some(*n);
            }
        }
        None
    }

    // Is E the game's here, and not the window's: with a container or a crate open, where it takes all, or shuts an empty one?
    pub fn takes_by_e(&self) -> bool {
        self.found.is_some() || self.shown.iter().any(|o| o.title.is_some())
    }

    // The shown garment whose grid a place is,
    pub fn shown_in(&self, place: u8) -> Option<Shown<'a>> {
        let slot = bag::lies(place)? as u8;
        for s in self.shown.iter() {
            if s.slot == slot {
                return Some(*s);
            }
        }
        None
    }

    // and the one with this id.
    pub fn shown_id(&self, id: u32) -> Option<Shown<'a>> {
        for s in self.shown.iter() {
            if s.id == id {
                return Some(*s);
            }
        }
        None
    }

    // The gun in the hands that parts are put on (also one that takes none).
    pub fn gun_in_hands(&self) -> Option<u8> {
        self.gun?;
        let e = self.thing(Cell::on(HANDS))?;
        let w = item::def(e.item).weapon;
        if weapon::def(w).gun { Some(w) } else { None }
    }

    // Would what is in this cell of the bag, used or dragged onto the gun, be fitted rather than anything else?
    pub fn is_for_the_gun(&self, cell: Cell) -> bool {
        cell.place != HANDS && bag::lies(cell.place).is_none() && cell.place != FITTED && self.gun_in_hands().is_some() && self.thing(cell).map_or(false, |e| item::def(e.item).kind == Kind::Part)
    }

    // Has a thing within reach a grid that can be shown where it lies? (One in a wardrobe or on a table is taken first.)
    fn opens(&self, t: &Near) -> bool {
        bag::grid(t.item).0 > 0 && (self.shared.is_some() || t.id & OF_HOUSE == 0)
    }

    // The thing named by a cell: one's own, of a shown garment (place LYING + slot), or on the gun in the hands (FITTED).
    pub fn thing(&self, cell: Cell) -> Option<Entry> {
        if cell.place == FITTED {
            let w = self.gun_in_hands()?;
            let slot = cell.x as usize;
            if slot >= fit::SLOTS || cell.y != 0 {
                return None;
            }
            let part = self.gun?.fitted.on(w)[slot]?;
            return Some(Entry { item: part, count: 1, place: FITTED, x: cell.x, y: 0, turned: false });
        }
        if bag::lies(cell.place).is_none() {
            return match bag::index_in(self.list, cell) {
                Some(i) => Some(self.list[i]),
                None => None,
            };
        }
        let o = self.shown_in(cell.place)?;
        for e in o.cargo.iter() {
            if e.x == cell.x && e.y == cell.y {
                let mut e = *e;
                e.place = cell.place;
                return Some(e);
            }
        }
        None
    }

    // The cell that names what covers a cell; the cell itself if it is free.
    pub fn named(&self, cell: Cell) -> Cell {
        if cell.place == FITTED {
            return cell;
        }
        if bag::lies(cell.place).is_none() {
            return bag::covering(self.list, cell.place, cell.x, cell.y).unwrap_or(cell);
        }
        if let Some(o) = self.shown_in(cell.place) {
            if let Some(c) = bag::covering(o.cargo, INSIDE, cell.x, cell.y) {
                return Cell::new(cell.place, c.x, c.y);
            }
        }
        cell
    }

    // The garment whose grid a place is.
    pub fn garment(&self, place: u8) -> Option<ItemId> {
        if bag::lies(place).is_some() {
            return self.shown_in(place).map(|o| o.item);
        }
        if place < INSIDE || place >= INSIDE + PLACES || place == FITTED {
            return None;
        }
        self.thing(Cell::on(place - INSIDE)).map(|e| e.item)
    }
}

// What can be marked and pointed at.
#[derive(Clone, Copy, PartialEq)]
pub enum Spot {
    Cell(Cell),    // a place on the body, a cell of a grid
    Near(u32),     // a thing on the ground (of a shown garment: its section's head)
    Found(usize),  // a thing of the container
    All(u8),       // a "take all": the container's (OF_CONTAINER), or a section's by the place of its grid
    Ground,        // the ground itself (for what is carried)
    Key(usize),    // a key of the hotbar (for what is carried)
}

// A thing on its way, dragged by the button or carried by keys.
#[derive(Clone, Copy)]
pub struct Held {
    pub from: Spot, // Cell (the thing's own), Near or Found
    pub item: ItemId,
    pub count: u16,
    pub turned: bool,  // how it will lie
    pub was: bool,     // and how it lay
    pub grab: (u8, u8), // by which of its cells it is held
}

// A stretch of cells: a place on the body (one cell) or the grid of a garment.
#[derive(Clone, Copy)]
pub struct Pane {
    pub place: u8, // as in Cell::place
    pub of: ItemId,
    pub cols: u8,
    pub rows: u8,
    pub at: Rect,
    pub column: u8,
}

impl Pane {
    pub fn body(&self) -> bool {
        self.place < PLACES
    }

    // The cells from (x, y), w wide and h high.
    pub fn cells(&self, x: u8, y: u8, w: u8, h: u8) -> Rect {
        let side = self.at.w / self.cols.max(1) as i32;
        Rect { x: self.at.x + x as i32 * side, y: self.at.y + y as i32 * side, w: w as i32 * side, h: h as i32 * side }
    }
}

pub const OF_CONTAINER: u8 = 255; // Spot::All's

// A thing of the vicinity, in its cells, or the head of a shown garment's section.
#[derive(Clone, Copy)]
pub struct Tile {
    pub spot: Spot,
    pub item: ItemId,
    pub count: u16,
    pub turned: bool, // (too long for the column as it is)
    pub holds: bool,  // a garment with room inside that can be shown where it lies,
    pub known: bool,  // whether what is in it is known,
    pub full: bool,   // and whether there are things in it
    pub head: bool,   // a section's head: `at` ends where its "take all" begins,
    pub used: u16,    // and of its grid so many cells are taken,
    pub cells: u16,   // of so many
    pub at: Rect,
}

// A line over a part of a column, or over a place.
pub struct Head {
    pub at: Rect,
    pub words: String,
    pub note: String, // at the right end: used / all cells
    pub column: u8,
    pub place: bool, // the name of a place on the body
}

// Where things are in a frame of w x h.
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub cell: i32,
    pub text: i32,  // a font pixel of the words,
    pub small: i32, // and of the small ones
    pub title: i32, // the height of a title line
    pub panel: Rect,
    pub views: [Rect; 3], // what of each column is seen (the middle's: all of it)
    pub titles: [Rect; 3], // over the left and the right column, and over the middle (none in a narrow frame)
    pub figure: Rect,
    pub info: Rect, // the marked thing's name and facts
    pub foot: Rect, // the keys
    pub panes: Vec<Pane>,
    pub tiles: Vec<Tile>,
    pub heads: Vec<Head>,
    pub all: Vec<(u8, Rect)>, // the "take all"s, as Spot::All names them
    pub ground: Rect,         // of the left column: what is let go of here falls to the ground
    pub loose: i32,           // where what lies loose begins
    pub high: [i32; 3], // of each column's content
    pub keys: [Rect; 9],
}

// A font pixel's size for text whose capitals are about `cap` pixels high (worldvk screen.rs: size).
fn font(cap: f32) -> i32 {
    ((cap / 7.0 + 0.5) as i32).max(1)
}

// Things into a column `columns` cells wide, each where it first fits, row by row: (x, y, turned) each. Answers the rows used.
pub fn pack_tiles(things: &[ItemId], columns: u8, out: &mut Vec<(u8, u8, bool)>) -> u8 {
    out.clear();
    let mut rows: Vec<u16> = Vec::new(); // a bit per taken cell
    let mut used = 0usize;
    for i in 0..things.len() {
        let (mut w, mut h) = bag::shape(things[i], false);
        let turned = w > columns;
        if turned {
            let t = w;
            w = h;
            h = t;
        }
        let mask = (1u16 << w.min(columns)) - 1;
        let mut y = 0usize;
        loop {
            while rows.len() < y + h as usize {
                rows.push(0);
            }
            let mut x = 0u8;
            let mut put = false;
            while x + w <= columns {
                let mut free = true;
                for r in y..y + h as usize {
                    if rows[r] & (mask << x) != 0 {
                        free = false;
                    }
                }
                if free {
                    for r in y..y + h as usize {
                        rows[r] |= mask << x;
                    }
                    out.push((x, y as u8, turned));
                    used = used.max(y + h as usize);
                    put = true;
                    break;
                }
                x += 1;
            }
            if put || y > 200 {
                break;
            }
            y += 1;
        }
    }
    used.min(250) as u8
}

impl Layout {
    // `keys`: where the hotbar's keys are on the screen (the window ends over them). `scroll`: of the left and the right column.
    pub fn new(view: &View, w: i32, h: i32, keys: [Rect; 9], scroll: [i32; 2]) -> Layout {
        let u = ((h as f32) / 720.0).min((w as f32) / 1100.0).max(0.7);
        let least = if h >= 600 { 2 } else { 1 };
        let text = font(14.0 * u).max(least);
        let wide = w * 10 >= h * 12;
        // (a small frame has smaller words for all but the names)
        let small = if u > 0.75 { text } else { (text - 1).max(1) };
        let top = if wide { (24.0 * u) as i32 } else { (h / 120).max(3) };
        let bottom = keys[0].y - (h / 100).max(4);
        let high = (bottom - top).max(100);
        let foot_high = 7 * small + 9;
        // beside the bag there is a list of what can be made (worldvk's craftdraw.rs), if that does not make the cells much smaller
        let side = (24.0 * u) as i32;
        let list = if view.shared.is_some() { 0 } else { (LIST * u) as i32 };
        let by_height = (high - foot_high) * 10 / 145;
        let beside = (w - 2 * side - list) * 100 / 2625;
        let with_list = wide && beside * 10 >= by_height * 8;
        let c = if with_list { by_height.min(beside) } else if wide { by_height.min(w * 10 / 262) } else { (high * 10 / 262).min(w * 10 / 172) }.max(8);
        let gap = if wide { c * 3 / 4 } else { c / 2 };
        let pad = if with_list { 0 } else { (c / 4).max(3) };
        let title = (7 * text + 6).max(c * 2 / 3);
        let (vicinity, middle, gear) = (VICINITY_COLUMNS as i32 * c, 8 * c, 7 * c);
        let total = if wide { vicinity + middle + gear + 2 * gap + 2 * pad } else { vicinity + gear + gap + 2 * pad };
        let x0 = if with_list && list > 0 { side } else { (w - total) / 2 };
        let body_top = top + title + if wide { c / 5 } else { 2 };
        let body_bottom = bottom - foot_high;
        // the places: four down each side of the figure
        let row = 2 * c + c / 6;
        let places_high = 4 * row - c / 6;
        let mid_x = if wide { x0 + pad + vicinity + gap } else { x0 + pad + c / 2 };
        let side_x = x0 + pad + vicinity + gap; // (a narrow frame: beside the places)
        let mut panes: Vec<Pane> = Vec::new();
        let mut heads: Vec<Head> = Vec::new();
        let places: [(u8, i32, i32); 8] = [(HEAD, 0, 0), (TOP, 0, 1), (VEST, 0, 2), (LEGS, 0, 3), (BACK, 1, 0), (SHOULDER, 1, 1), (SECOND, 1, 2), (HOLSTER, 1, 3)];
        for i in 0..places.len() {
            let (place, side, at) = places[i];
            let x = mid_x + side * (middle - 2 * c);
            let y = body_top + at * row;
            panes.push(Pane { place: place, of: 0, cols: 1, rows: 1, at: Rect::new(x, y, 2 * c, 2 * c), column: MIDDLE });
            heads.push(Head { at: Rect::new(x, y, 2 * c, 2 * c), words: PLACE_WORDS[place as usize].to_string(), note: String::new(), column: MIDDLE, place: true });
        }
        let figure = Rect::new(mid_x + 2 * c + c / 4, body_top, middle - 4 * c - c / 2, places_high);
        // the places of a gun in the hands that takes parts, in a row under it
        // (in a small frame the hands give them some of their height)
        let small_frame = c < 24;
        let row_of_parts = view.gun_in_hands().map_or(false, |w| fit::takes_parts(w));
        let beside_blade = if wide { middle } else { gear } - 2 * c - c / 6;
        let slot = if small_frame { c } else { beside_blade / fit::SLOTS as i32 };
        let under = if row_of_parts { slot + c / 6 } else { 0 };
        let hands_high = if row_of_parts && small_frame { 2 * c } else { 3 * c };
        let (hands, below);
        if wide {
            hands = Rect::new(mid_x, body_top + places_high + c / 4, beside_blade, hands_high);
            below = Rect::new(0, 0, 0, 0); // (under what is worn, further down)
        } else {
            hands = Rect::new(side_x, body_top, beside_blade, hands_high);
            let y = hands.y + hands.h + c / 4 + under;
            below = Rect::new(side_x, y, gear, (body_top + places_high - y).max(0));
        }
        // a blade or a bat beside them, as high as they are, in what is left of the width
        let edge = if wide { mid_x + middle } else { side_x + gear };
        let melee = Rect::new(edge - 2 * c, hands.y, 2 * c, hands.h);
        panes.push(Pane { place: SIDE, of: 0, cols: 1, rows: 1, at: melee, column: MIDDLE });
        heads.push(Head { at: melee, words: PLACE_WORDS[SIDE as usize].to_string(), note: String::new(), column: MIDDLE, place: true });
        panes.push(Pane { place: HANDS, of: 0, cols: 1, rows: 1, at: hands, column: MIDDLE });
        heads.push(Head { at: hands, words: PLACE_WORDS[0].to_string(), note: String::new(), column: MIDDLE, place: true });
        if row_of_parts {
            let wide_of = fit::SLOTS as i32 * slot;
            let at = Rect::new(if small_frame { hands.x + (hands.w - wide_of) / 2 } else { hands.x }, hands.y + hands.h + c / 6, wide_of, slot);
            panes.push(Pane { place: FITTED, of: 0, cols: fit::SLOTS as u8, rows: 1, at: at, column: MIDDLE });
        }
        // the two columns
        let (column_top, titles_y) = if wide { (body_top, top) } else { (body_top + places_high + c / 4 + title, body_top + places_high + c / 4) };
        let column_high = (body_bottom - column_top).max(c);
        let right_x = if wide { x0 + total - pad - gear } else { x0 + pad + vicinity + gap };
        let left = Rect::new(x0 + pad, column_top, vicinity, column_high);
        // (what is said of the marked thing stands under what is worn)
        let told = if wide { 12 * text + 4 * 11 * small } else { 0 };
        let right = Rect::new(right_x, column_top, gear, (column_high - told).max(c));
        let titles = [Rect::new(left.x, titles_y, left.w, title), Rect::new(right.x, titles_y, right.w, title), Rect::new(mid_x, top, if wide { middle } else { 0 }, title)];

        // the vicinity
        let mut tiles: Vec<Tile> = Vec::new();
        let mut all: Vec<(u8, Rect)> = Vec::new();
        let mut y = left.y - scroll[0];
        let mut places_of: Vec<(u8, u8, bool)> = Vec::new();
        if let Some(f) = view.found {
            heads.push(Head { at: Rect::new(left.x, y, left.w, title), words: f.title.to_string(), note: String::new(), column: LEFT, place: false });
            y += title;
            let mut things: Vec<ItemId> = Vec::new();
            for st in f.items.iter() {
                things.push(st.item);
            }
            let rows = pack_tiles(&things, VICINITY_COLUMNS, &mut places_of).max(2);
            for i in 0..places_of.len() {
                let (tx, ty, turned) = places_of[i];
                let (mut tw, mut th) = bag::shape(f.items[i].item, turned);
                tw = tw.min(VICINITY_COLUMNS);
                th = th.max(1);
                tiles.push(Tile { spot: Spot::Found(i), item: f.items[i].item, count: f.items[i].count, turned: turned, holds: false, known: true, full: false, head: false, used: 0, cells: 0, at: Rect::new(left.x + tx as i32 * c, y + ty as i32 * c, tw as i32 * c, th as i32 * c) });
            }
            y += rows as i32 * c;
            all.push((OF_CONTAINER, Rect::new(left.x, y, left.w, title)));
            y += title + c / 4;
        }
        for o in view.shown.iter() {
            let (cols, rows) = bag::grid(o.item);
            let mut used = 0u32;
            for e in o.cargo.iter() {
                let (ew, eh) = bag::shape(e.item, e.turned);
                used += ew as u32 * eh as u32;
            }
            // "take all" at the head's right end, where there is something to take and room for the words beside the name
            let wide_all = 50 * text + 4;
            let takes = !o.cargo.is_empty() && left.w >= wide_all + 5 * title;
            let head_wide = if takes { left.w - wide_all } else { left.w };
            if let Some(name) = o.title {
                // (a crate stays where it is: its head is words, and no thing to take)
                heads.push(Head { at: Rect::new(left.x, y, head_wide, title), words: name.to_string(), note: format!("{} of {}", used, cols as u32 * rows as u32), column: LEFT, place: false });
            } else {
                tiles.push(Tile { spot: Spot::Near(o.id), item: o.item, count: 1, turned: false, holds: true, known: true, full: !o.cargo.is_empty(), head: true, used: used as u16, cells: cols as u16 * rows as u16, at: Rect::new(left.x, y, head_wide, title) });
            }
            if takes {
                all.push((LYING + o.slot, Rect::new(left.x + head_wide, y, wide_all, title)));
            }
            y += title;
            panes.push(Pane { place: LYING + o.slot, of: o.item, cols: cols, rows: rows, at: Rect::new(left.x, y, cols as i32 * c, rows as i32 * c), column: LEFT });
            y += rows as i32 * c + c / 4;
        }
        let ground_top = y;
        if view.found.is_some() || !view.shown.is_empty() {
            heads.push(Head { at: Rect::new(left.x, y, left.w, title), words: "Within reach".to_string(), note: String::new(), column: LEFT, place: false });
            y += title;
        }
        let loose = y;
        // (the shown garments are their sections' heads, and not here)
        let mut rest: Vec<Near> = Vec::new();
        let mut things: Vec<ItemId> = Vec::new();
        for n in view.near.iter() {
            if view.shown_id(n.id).is_none() {
                rest.push(*n);
                things.push(n.item);
            }
        }
        let rows = pack_tiles(&things, VICINITY_COLUMNS, &mut places_of);
        for i in 0..places_of.len() {
            let (tx, ty, turned) = places_of[i];
            let n = rest[i];
            let (tw, th) = bag::shape(n.item, turned);
            let holds = view.opens(&n);
            tiles.push(Tile { spot: Spot::Near(n.id), item: n.item, count: n.count, turned: turned, holds: holds, known: n.known, full: n.cargo.len() > 0, head: false, used: 0, cells: 0, at: Rect::new(left.x + tx as i32 * c, y + ty as i32 * c, tw.min(VICINITY_COLUMNS) as i32 * c, th as i32 * c) });
        }
        y += rows.max(2) as i32 * c;
        let left_high = y - (left.y - scroll[0]);
        let ground = Rect::new(left.x, ground_top, left.w, (left.y + left.h - ground_top).max(y - ground_top));

        // what is worn
        let mut y = right.y - scroll[1];
        let worn: [u8; 5] = [TOP, VEST, LEGS, BACK, HANDS];
        for i in 0..worn.len() {
            let what = match view.thing(Cell::on(worn[i])) {
                Some(e) => e.item,
                None => continue,
            };
            let (cols, rows) = bag::grid(what);
            if cols == 0 {
                continue;
            }
            let mut used = 0u32;
            for e in view.list.iter() {
                if e.place == INSIDE + worn[i] {
                    let (ew, eh) = bag::shape(e.item, e.turned);
                    used += ew as u32 * eh as u32;
                }
            }
            heads.push(Head { at: Rect::new(right.x, y, right.w, title), words: item::def(what).name.to_string(), note: format!("{} of {}", used, cols as u32 * rows as u32), column: RIGHT, place: false });
            y += title;
            panes.push(Pane { place: INSIDE + worn[i], of: what, cols: cols, rows: rows, at: Rect::new(right.x, y, cols as i32 * c, rows as i32 * c), column: RIGHT });
            y += rows as i32 * c + c / 4;
        }
        let right_high = y - (right.y - scroll[1]);
        let y = right.y + right_high.min(right.h) + c / 4;
        let info = if wide { Rect::new(right.x, y, gear, (body_bottom - y).max(0)) } else { below };

        Layout {
            w: w,
            h: h,
            cell: c,
            text: text,
            small: small,
            title: title,
            panel: Rect::new(x0, top, total, bottom - top),
            views: [Rect::new(x0, top, total, bottom - top), left, right],
            titles: titles,
            figure: figure,
            info: info,
            foot: Rect::new(x0, body_bottom, total, foot_high),
            panes: panes,
            tiles: tiles,
            heads: heads,
            all: all,
            ground: ground,
            loose: loose,
            high: [0, left_high, right_high],
            keys: keys,
        }
    }

    // How far a column can be scrolled (0 the left, 1 the right).
    pub fn most(&self, k: usize) -> i32 {
        (self.high[k + 1] - self.views[k + 1].h).max(0)
    }

    pub fn pane(&self, place: u8) -> Option<Pane> {
        for p in self.panes.iter() {
            if p.place == place {
                return Some(*p);
            }
        }
        None
    }

    pub fn tile(&self, spot: Spot) -> Option<Tile> {
        for t in self.tiles.iter() {
            if t.spot == spot {
                return Some(*t);
            }
        }
        None
    }

    pub fn all_of(&self, place: u8) -> Option<Rect> {
        for a in self.all.iter() {
            if a.0 == place {
                return Some(a.1);
            }
        }
        None
    }

    pub fn column_of(&self, spot: Spot) -> u8 {
        match spot {
            Spot::Cell(c) => self.pane(c.place).map_or(MIDDLE, |p| p.column),
            Spot::Near(_) => LEFT,
            Spot::Found(_) => LEFT,
            Spot::All(_) => LEFT,
            Spot::Ground => LEFT,
            Spot::Key(_) => MIDDLE,
        }
    }

    // What a spot takes up on the screen (of a cell: what the thing that covers it takes), whether it is scrolled into view or not.
    pub fn rect_of(&self, view: &View, spot: Spot) -> Option<Rect> {
        match spot {
            Spot::Cell(cell) => {
                let p = self.pane(cell.place)?;
                if p.body() {
                    return Some(p.at);
                }
                if cell.x >= p.cols || cell.y >= p.rows {
                    return None;
                }
                // (a part takes one cell there, whatever its size)
                if p.place == FITTED {
                    return Some(p.cells(cell.x, cell.y, 1, 1));
                }
                if let Some(e) = view.thing(view.named(cell)) {
                    let (w, h) = bag::shape(e.item, e.turned);
                    return Some(p.cells(e.x, e.y, w, h));
                }
                Some(p.cells(cell.x, cell.y, 1, 1))
            }
            Spot::Near(_) => self.tile(spot).map(|t| t.at),
            Spot::Found(_) => self.tile(spot).map(|t| t.at),
            Spot::All(place) => self.all_of(place),
            Spot::Ground => Some(Rect::new(self.ground.x, self.ground.y, self.ground.w, self.title)),
            Spot::Key(k) => {
                if k < KEYS {
                    Some(self.keys[k])
                } else {
                    None
                }
            }
        }
    }

    // What is under (x, y). `carried`: something is on its way, and the ground and the hotbar take it.
    pub fn spot_at(&self, x: i32, y: i32, carried: bool) -> Option<Spot> {
        for i in 0..KEYS {
            if self.keys[i].has(x, y) {
                return Some(Spot::Key(i));
            }
        }
        for p in self.panes.iter() {
            if p.at.has(x, y) && (p.column == MIDDLE || self.views[p.column as usize].has(x, y)) {
                let side = p.at.w / p.cols.max(1) as i32;
                return Some(Spot::Cell(if p.body() { Cell::on(p.place) } else { Cell::new(p.place, ((x - p.at.x) / side) as u8, ((y - p.at.y) / side) as u8) }));
            }
        }
        if !self.views[1].has(x, y) {
            return None;
        }
        for a in self.all.iter() {
            if a.1.has(x, y) {
                return Some(Spot::All(a.0));
            }
        }
        for t in self.tiles.iter() {
            if t.at.has(x, y) {
                return Some(t.spot);
            }
        }
        if carried {
            return Some(Spot::Ground);
        }
        None
    }
}

fn take_all_of(view: &View, place: u8, out: &mut Vec<Action>) {
    if place == OF_CONTAINER {
        out.push(Action::TakeAll);
    } else if let Some(o) = view.shown_in(place) {
        out.push(Action::TakeLying(o.id));
    }
}

// The cell a held thing goes to when it is put down on `c`: the cell it is held by lands there; onto a stack of the same with room
// in it: onto that.
pub fn aim(view: &View, held: &Held, c: Cell) -> Cell {
    if c.place < PLACES || c.place == FITTED {
        return c;
    }
    let to = Cell::new(c.place, c.x.max(held.grab.0) - held.grab.0, c.y.max(held.grab.1) - held.grab.1);
    let under = view.named(c);
    if held.from != Spot::Cell(under) {
        if let Some(o) = view.thing(under) {
            if o.item == held.item && o.count < item::def(o.item).stack {
                return under;
            }
        }
    }
    to
}

// One's own things and keys, to try a move on.
fn own_of(view: &View) -> Bag {
    let mut list: Vec<Entry> = Vec::new();
    for e in view.list.iter() {
        list.push(*e);
    }
    Bag { list: list, hot: view.hot, round: view.round }
}

// The list of the shown garment whose grid a place is: it in the hands, its things in place INSIDE.
fn list_of(view: &View, place: u8) -> Option<Vec<Entry>> {
    let o = view.shown_in(place)?;
    bag::held_list(o.item, 1, o.cargo)
}

// What taking the part in `slot` off the gun in the hands to `to` would do.
fn off_verdict(view: &View, slot: u8, to: Dest) -> Verdict {
    let (w, smith) = match (view.gun_in_hands(), view.gun) {
        (Some(w), Some(s)) => (w, s),
        _ => return Verdict::No,
    };
    let (mut fitted, mut loaded, mut own) = (smith.fitted, smith.loaded, own_of(view));
    match fit::take_off(&mut fitted, &mut own, &mut loaded, w, slot as usize, to) {
        Done::Yes(_) => Verdict::Fits,
        _ => Verdict::No,
    }
}

// The same for the moves that are the gun's (survive_bag.rs, move_cells); None: this is none of them.
fn gun_verdict(view: &View, held: &Held, to: Cell) -> Option<Verdict> {
    let from = match held.from {
        Spot::Cell(c) => c,
        _ => return if to.place == FITTED { Some(Verdict::No) } else { None },
    };
    if from.place == FITTED {
        if to.place == FITTED || bag::lies(to.place).is_some() {
            return Some(Verdict::No);
        }
        return Some(off_verdict(view, from.x, Dest::Cell(to, held.turned)));
    }
    let for_the_gun = view.is_for_the_gun(from);
    if to.place == FITTED {
        if !for_the_gun || fit::slot_of(held.item) != Some(to.x as usize) {
            return Some(Verdict::No);
        }
    } else if to.place != HANDS || !for_the_gun {
        return None;
    }
    let (w, smith) = match (view.gun_in_hands(), view.gun) {
        (Some(w), Some(s)) => (w, s),
        _ => return Some(Verdict::No),
    };
    let (mut fitted, mut own) = (smith.fitted, own_of(view));
    let had = fit::slot_of(held.item).map_or(false, |k| fitted.on(w)[k].is_some());
    Some(match fit::put_on(&mut fitted, &mut own, w, from) {
        Done::Yes(_) => {
            if had {
                Verdict::Changes
            } else {
                Verdict::Fits
            }
        }
        _ => Verdict::No,
    })
}

// What moving `n` of a held thing to the cell `to` would do, by doing it on copies with the very functions that do it.
pub fn verdict(view: &View, held: &Held, to: Cell, n: u16) -> Verdict {
    if held.from == Spot::Cell(to) && held.turned == held.was {
        return Verdict::Fits;
    }
    if view.shared.is_some() {
        return invshared::verdict(view, held, to, n);
    }
    if let Some(v) = gun_verdict(view, held, to) {
        return v;
    }
    let mut own = own_of(view);
    let mut home = view.home;
    // the grid that it goes into, if that is a shown garment's
    let mut into = list_of(view, to.place);
    if bag::lies(to.place).is_some() && into.is_none() {
        return Verdict::No;
    }
    let taken = match &into {
        Some(l) => bag::index_in(l, there(to)).is_some(),
        None => bag::index_in(&own.list, to).is_some(),
    };
    let went = match held.from {
        Spot::Cell(from) => match list_of(view, from.place) {
            Some(mut l) => {
                if from.place == to.place {
                    bag::shift_in(&mut l, there(from), there(to), held.turned, n)
                } else {
                    let dst = if into.is_some() { there(to) } else { to };
                    bag::move_across(&mut own, Some(&mut l), there(from), into.as_mut(), dst, held.turned, n, &mut home).is_some()
                }
            }
            None if bag::lies(from.place).is_some() => false,
            None => {
                let dst = if into.is_some() { there(to) } else { to };
                bag::move_across(&mut own, None, from, into.as_mut(), dst, held.turned, n, &mut home).is_some()
            }
        },
        Spot::Near(id) => match view.near_of(id) {
            // (nothing goes into itself)
            Some(t) if view.shown_in(to.place).map_or(true, |o| o.id != id) => match bag::held_list(t.item, t.count, t.cargo) {
                Some(mut src) => {
                    let dst = if into.is_some() { there(to) } else { to };
                    bag::move_across(&mut own, Some(&mut src), Cell::on(HANDS), into.as_mut(), dst, held.turned, n, &mut home).is_some()
                }
                None => false,
            },
            _ => false,
        },
        Spot::Found(i) => match view.found {
            Some(f) if i < f.items.len() => {
                let mut src: Vec<Entry> = Vec::new();
                src.push(bag::loose(f.items[i].item, f.items[i].count));
                let dst = if into.is_some() { there(to) } else { to };
                bag::move_across(&mut own, Some(&mut src), Cell::on(HANDS), into.as_mut(), dst, held.turned, n, &mut home).is_some()
            }
            _ => false,
        },
        _ => false,
    };
    if !went {
        Verdict::No
    } else if taken && held.from != Spot::Cell(to) {
        Verdict::Changes
    } else {
        Verdict::Fits
    }
}

// What letting a held thing go on a key of the hotbar would do: a thing of one's own is bound there; one of the vicinity is taken
// first, and there may be no room for it.
pub fn key_verdict(view: &View, held: &Held) -> Verdict {
    if view.shared.is_some() {
        return invshared::key_verdict(view, held);
    }
    let (what, count, cargo) = match held.from {
        Spot::Near(id) => match view.near_of(id) {
            Some(t) => (t.item, t.count, t.cargo),
            None => return Verdict::No,
        },
        Spot::Found(_) => (held.item, held.count, &view.list[..0]),
        // (no key names what is on a gun)
        Spot::Cell(c) if c.place == FITTED => return Verdict::No,
        _ => return Verdict::Fits,
    };
    let mut list: Vec<Entry> = Vec::new();
    for e in view.list.iter() {
        list.push(*e);
    }
    let mut own = Bag { list: list, hot: view.hot, round: view.round };
    // (as survive_bag's take_garment and take_in do it)
    let went = if bag::is_clothing(what) {
        match bag::held_list(what, count, cargo) {
            Some(mut parted) => {
                parted[0].place = HANDS;
                own.change(&parted).is_some() || own.receive(&parted)
            }
            None => false,
        }
    } else {
        own.add(what, count) > 0
    };
    if went {
        Verdict::Fits
    } else {
        Verdict::No
    }
}

// What letting `n` of a held thing of one's own fall would do: it falls, in single player always.
pub fn drop_verdict(view: &View, held: &Held, n: u16) -> Verdict {
    if view.shared.is_some() {
        return invshared::drop_verdict(view, held, n);
    }
    // (an extended magazine stays on without room for its rounds)
    if let Spot::Cell(c) = held.from {
        if c.place == FITTED {
            return off_verdict(view, c.x, Dest::Ground);
        }
    }
    Verdict::Fits
}

// Where a held thing would go if it were let go of now.
#[derive(Clone, Copy, PartialEq)]
pub enum Goes {
    Cell(Cell),
    Key(usize),
    Ground,
}

pub struct Window {
    pub open: bool,
    pub px: i32, // the pointer
    pub py: i32,
    pub by_mouse: bool, // the pointer moved since the mark last moved by keys
    pub mark: Spot,
    mark_tile: usize, // which tile of the vicinity the mark was on, so that it stays by when that is gone
    pub drag: Option<Held>,
    pub carry: Option<Held>,
    press: (i32, i32),
    moved: bool, // the drag has left where it began
    pub scroll: [i32; 2],
    clicked_at: Option<Spot>,
    since_click: f32,
    prev_keys: u64,
    prev_buttons: u8,
    sent: Cell, // the last Select
}

impl Window {
    pub fn new() -> Window {
        Window { open: false, px: 0, py: 0, by_mouse: false, mark: Spot::Cell(Cell::on(HANDS)), mark_tile: 0, drag: None, carry: None, press: (0, 0), moved: false, scroll: [0, 0], clicked_at: None, since_click: 10.0, prev_keys: 0, prev_buttons: 0, sent: NOWHERE }
    }

    // The window is shut (or was never open): what is pressed now is not a press in it when it opens.
    pub fn shut(&mut self, input: &Input) {
        self.open = false;
        self.drag = None;
        self.carry = None;
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
    }

    pub fn layout(&self, view: &View, w: i32, h: i32, keys: [Rect; 9]) -> Layout {
        Layout::new(view, w, h, keys, self.scroll)
    }

    // The thing at a spot: what would be picked up there, by which of its cells. None: nothing.
    fn held_at(&self, view: &View, spot: Spot, at: Option<Cell>) -> Option<Held> {
        match spot {
            Spot::Cell(c) => {
                let named = view.named(c);
                let e = view.thing(named)?;
                let grab = match at {
                    Some(a) if a.place >= PLACES => (a.x.max(e.x) - e.x, a.y.max(e.y) - e.y),
                    _ => (0, 0),
                };
                Some(Held { from: Spot::Cell(named), item: e.item, count: e.count, turned: e.turned, was: e.turned, grab: grab })
            }
            Spot::Near(id) => {
                let t = view.near_of(id)?;
                Some(Held { from: spot, item: t.item, count: t.count, turned: false, was: false, grab: (0, 0) })
            }
            Spot::Found(i) => {
                let f = view.found?;
                if i >= f.items.len() {
                    return None;
                }
                Some(Held { from: spot, item: f.items[i].item, count: f.items[i].count, turned: false, was: false, grab: (0, 0) })
            }
            _ => None,
        }
    }

    // Is what is held still there?
    fn still(&self, view: &View, held: &Held) -> bool {
        match self.held_at(view, held.from, None) {
            Some(now) => now.item == held.item,
            None => false,
        }
    }

    // The mark stays on something that is there.
    fn settle(&mut self, view: &View, l: &Layout) {
        let carried = self.carry.is_some();
        match self.mark {
            Spot::Cell(_) => {
                if l.rect_of(view, self.mark).is_some() {
                    return;
                }
            }
            Spot::Near(_) => {
                for i in 0..view.near.len() {
                    if self.mark == Spot::Near(view.near[i].id) {
                        self.mark_tile = i;
                        return;
                    }
                }
                if view.near.len() > 0 {
                    let i = self.mark_tile.min(view.near.len() - 1);
                    self.mark = Spot::Near(view.near[i].id);
                    return;
                }
            }
            Spot::Found(i) => {
                if let Some(f) = view.found {
                    if i < f.items.len() {
                        return;
                    }
                    if f.items.len() > 0 {
                        self.mark = Spot::Found(f.items.len() - 1);
                        return;
                    }
                    self.mark = Spot::All(OF_CONTAINER);
                    return;
                }
            }
            Spot::All(place) => {
                if l.all_of(place).is_some() {
                    return;
                }
                // (a section that has been emptied has none: to its head; a crate's head is no thing, so there to its grid)
                if let Some(o) = view.shown_in(place) {
                    self.mark = if o.title.is_some() { Spot::Cell(Cell::new(place, 0, 0)) } else { Spot::Near(o.id) };
                    return;
                }
            }
            Spot::Ground => {
                if carried {
                    return;
                }
            }
            Spot::Key(_) => {
                if carried {
                    return;
                }
            }
        }
        self.mark = Spot::Cell(Cell::on(HANDS));
    }

    // Once a frame while the window is open: `w` x `h` the frame, `keys` the hotbar's keys on it.
    pub fn update(&mut self, input: &Input, view: &View, w: i32, h: i32, keys: [Rect; 9], out: &mut Vec<Action>) {
        let pressed = input.keys & !self.prev_keys;
        let down = input.buttons & BUTTON_LEFT != 0;
        let clicked = down && self.prev_buttons & BUTTON_LEFT == 0;
        let released = !down && self.prev_buttons & BUTTON_LEFT != 0;
        self.prev_keys = input.keys;
        self.prev_buttons = input.buttons;
        self.since_click += input.dt;
        if !self.open {
            // opening: the mark, and the pointer on it
            self.open = true;
            self.scroll = [0, 0];
            self.drag = None;
            self.carry = None;
            self.clicked_at = None;
            self.by_mouse = false;
            self.sent = NOWHERE;
            let l = self.layout(view, w, h, keys);
            self.mark = if view.found.map_or(false, |f| f.items.len() > 0) { Spot::Found(0) } else { Spot::Cell(view.mark) };
            self.settle(view, &l);
            self.reveal(view, &l);
            let l = self.layout(view, w, h, keys);
            let (x, y) = l.rect_of(view, self.mark).unwrap_or(l.panel).middle();
            self.px = x;
            self.py = y;
            self.tell(view, out);
            // what was held when it opened is not a click in it
            return;
        }
        let mut l = self.layout(view, w, h, keys);
        for k in 0..2 {
            if self.scroll[k] > l.most(k) {
                self.scroll[k] = l.most(k);
                l = self.layout(view, w, h, keys);
            }
        }
        self.settle(view, &l);
        if let Some(held) = self.drag {
            if !self.still(view, &held) {
                self.drag = None;
            }
        }
        if let Some(held) = self.carry {
            if !self.still(view, &held) {
                self.carry = None;
            }
        }
        if input.wheel != 0 {
            // the column under the pointer: away from the user is up
            let k = if l.views[2].x <= self.px { 1 } else { 0 };
            self.scroll[k] = (self.scroll[k] - input.wheel * l.cell).max(0).min(l.most(k));
            l = self.layout(view, w, h, keys);
        }
        if input.dx != 0 || input.dy != 0 {
            self.px = (self.px + input.dx).max(0).min(w - 1);
            self.py = (self.py + input.dy).max(0).min(h - 1);
            self.by_mouse = true;
            let (mx, my) = (self.px - self.press.0, self.py - self.press.1);
            if mx.abs() + my.abs() > l.cell / 3 {
                self.moved = true;
            }
            // the mark goes with the pointer, so that the keys mean what is shown as pointed at
            if self.drag.is_none() {
                if let Some(s) = l.spot_at(self.px, self.py, self.carry.is_some()) {
                    self.mark = s;
                }
            }
        }
        let carried = self.carry.filter(|_h| clicked);
        if let Some(held) = carried {
            // what M took up is put down where the click is; where it cannot go, and beside the window, it stays in the hand
            self.by_mouse = true;
            self.press = (self.px, self.py);
            self.moved = false;
            self.clicked_at = None;
            let target = l.spot_at(self.px, self.py, true);
            let half = input.keys & KEY_CTRL != 0;
            let n = if half { held.count / 2 + held.count % 2 } else { held.count };
            let would = match self.goes(view, &held, target, false) {
                Some(Goes::Cell(to)) => verdict(view, &held, to, n),
                Some(Goes::Key(_)) => key_verdict(view, &held),
                Some(Goes::Ground) => drop_verdict(view, &held, n),
                None => Verdict::No,
            };
            if would != Verdict::No {
                self.put(view, &held, target, false, half, out);
                self.carry = None;
            }
        } else if clicked {
            // The second click on a thing of the ground is known by where the pointer is, for the first has moved the ground's things
            // under it: a garment that is shown is taken (also one that the first click made a section of), and after a thing that it
            // took the second takes nothing else.
            let again = self.since_click <= DOUBLE_CLICK && (self.px - self.press.0).abs() + (self.py - self.press.1).abs() <= l.cell / 3;
            let second = match self.clicked_at {
                Some(Spot::Near(id)) if again => {
                    let shown = view.shown_id(id).is_some();
                    if shown {
                        out.push(Action::PickUp(id));
                    }
                    shown || view.near_of(id).is_none()
                }
                _ => false,
            };
            self.by_mouse = true;
            self.press = (self.px, self.py);
            self.moved = false;
            let spot = if second { None } else { l.spot_at(self.px, self.py, false) };
            if second {
                self.clicked_at = None;
            }
            match spot {
                Some(Spot::All(place)) => {
                    self.mark = Spot::All(place);
                    take_all_of(view, place, out);
                    self.clicked_at = None;
                }
                Some(Spot::Key(_)) => {}
                Some(spot) => {
                    self.mark = spot;
                    let cell = match spot {
                        Spot::Cell(c) => Some(c),
                        _ => None,
                    };
                    let held = self.held_at(view, spot, cell);
                    let thing = held.map_or(spot, |h| h.from);
                    if self.clicked_at == Some(thing) && self.since_click <= DOUBLE_CLICK {
                        self.twice(thing, out);
                        self.clicked_at = None;
                    } else {
                        self.clicked_at = Some(thing);
                        self.since_click = 0.0;
                        self.drag = held;
                    }
                }
                None => {}
            }
        }
        if released {
            if let Some(held) = self.drag {
                let target = l.spot_at(self.px, self.py, true);
                if !self.moved {
                    self.once(view, held.from, out);
                } else {
                    let half = input.keys & KEY_CTRL != 0;
                    let outside = !l.panel.has(self.px, self.py);
                    self.put(view, &held, target, outside, half, out);
                }
            }
            self.drag = None;
        }
        self.keys(input, pressed, view, &l, out);
        self.settle(view, &l);
        if pressed & (KEY_LEFT | KEY_RIGHT | KEY_UP | KEY_DOWN) != 0 {
            let l = self.layout(view, w, h, keys);
            self.reveal(view, &l);
        }
        self.tell(view, out);
    }

    // survive.rs is told the marked cell when it changes.
    fn tell(&mut self, view: &View, out: &mut Vec<Action>) {
        let cell = match self.mark {
            Spot::Cell(c) => view.named(c),
            _ => NOWHERE,
        };
        if cell != self.sent {
            self.sent = cell;
            out.push(Action::Select(cell));
        }
    }

    // A click that did not become a drag.
    fn once(&mut self, view: &View, from: Spot, out: &mut Vec<Action>) {
        match from {
            Spot::Found(i) => out.push(Action::Take(i)),
            Spot::Near(id) => {
                let holds = view.near_of(id).map_or(false, |t| view.opens(&t));
                let shown = view.shown_id(id).is_some();
                if holds && !shown {
                    out.push(Action::Open(id));
                } else if !holds {
                    out.push(Action::PickUp(id));
                }
            }
            // (one click takes a part off its gun)
            Spot::Cell(c) if c.place == FITTED => out.push(Action::Use(c)),
            _ => {}
        }
    }

    // The second click on the same thing.
    fn twice(&mut self, thing: Spot, out: &mut Vec<Action>) {
        match thing {
            Spot::Cell(c) => out.push(Action::Use(c)),
            Spot::Found(i) => out.push(Action::Take(i)),
            Spot::Near(id) => out.push(Action::PickUp(id)),
            _ => {}
        }
    }

    // Where what is held would be let go of at a spot (`outside`: of the window); None: nowhere, and nothing happens.
    pub fn goes(&self, view: &View, held: &Held, target: Option<Spot>, outside: bool) -> Option<Goes> {
        let own = match held.from {
            Spot::Cell(_) => true,
            _ => false,
        };
        match target {
            Some(Spot::Cell(c)) => Some(Goes::Cell(aim(view, held, c))),
            Some(Spot::Key(k)) => Some(Goes::Key(k)),
            // the vicinity is the ground: one's own things fall there, and what lies there stays
            Some(_) => {
                if own {
                    Some(Goes::Ground)
                } else {
                    None
                }
            }
            None => {
                if own && outside {
                    Some(Goes::Ground)
                } else {
                    None
                }
            }
        }
    }

    fn put(&mut self, view: &View, held: &Held, target: Option<Spot>, outside: bool, half: bool, out: &mut Vec<Action>) {
        let count = if half { held.count / 2 + held.count % 2 } else { held.count };
        match self.goes(view, held, target, outside) {
            Some(Goes::Cell(to)) => {
                if held.from == Spot::Cell(to) && held.turned == held.was {
                    return;
                }
                match held.from {
                    Spot::Cell(from) => out.push(Action::Move { from: from, to: to, turned: held.turned, count: count }),
                    Spot::Near(id) => out.push(Action::TakeGround { id: id, to: to, turned: held.turned, count: count }),
                    Spot::Found(i) => out.push(Action::TakeFound { index: i, to: to, turned: held.turned, count: count }),
                    _ => return,
                }
                self.mark = Spot::Cell(to);
                self.clicked_at = None;
            }
            Some(Goes::Key(k)) => match held.from {
                Spot::Cell(from) => out.push(Action::Bind(k, from)),
                Spot::Near(id) => out.push(Action::KeyGround { id: id, key: k }),
                Spot::Found(i) => out.push(Action::KeyFound { index: i, key: k }),
                _ => {}
            },
            Some(Goes::Ground) => {
                if let Spot::Cell(from) = held.from {
                    out.push(Action::DropPart(from, count));
                    self.clicked_at = None;
                }
            }
            None => {}
        }
    }

    // The arrows (and WASD), Enter, E, M, R and X.
    fn keys(&mut self, input: &Input, pressed: u64, view: &View, l: &Layout, out: &mut Vec<Action>) {
        let dx: i32 = if pressed & KEY_LEFT != 0 { -1 } else if pressed & KEY_RIGHT != 0 { 1 } else { 0 };
        let dy: i32 = if pressed & KEY_UP != 0 { -1 } else if pressed & KEY_DOWN != 0 { 1 } else { 0 };
        if dx != 0 || dy != 0 {
            self.by_mouse = false;
            self.step_mark(view, l, dx, if dx != 0 { 0 } else { dy });
        }
        if pressed & KEY_R != 0 {
            let on = if self.drag.is_some() { self.drag } else { self.carry };
            if let Some(mut h) = on {
                h.turned = !h.turned;
                h.grab = (h.grab.1, h.grab.0);
                if self.drag.is_some() {
                    self.drag = Some(h);
                    self.moved = true;
                } else {
                    self.carry = Some(h);
                }
            }
        }
        let half = input.keys & KEY_CTRL != 0;
        if pressed & KEY_M != 0 {
            match self.carry {
                Some(held) => {
                    let mark = self.mark;
                    self.put(view, &held, Some(mark), false, half, out);
                    self.carry = None;
                }
                None => {
                    self.carry = self.held_at(view, self.mark, None);
                }
            }
        }
        // E is the window's only without a container or a crate (with one it is loot's: take all, or close); with the mark in a section it takes all
        // of that one
        let loot = view.takes_by_e();
        let e = pressed & KEY_E != 0 && !loot;
        if pressed & KEY_RESTART != 0 || e {
            let section = if e && pressed & KEY_RESTART == 0 { self.section(view) } else { None };
            match self.carry {
                Some(held) => {
                    let mark = self.mark;
                    self.put(view, &held, Some(mark), false, half, out);
                    self.carry = None;
                }
                None if section.is_some() => {
                    if let Some(id) = section {
                        out.push(Action::TakeLying(id));
                    }
                }
                None => match self.mark {
                    Spot::Cell(c) => {
                        let named = view.named(c);
                        if view.thing(named).is_some() {
                            out.push(Action::Use(named));
                        }
                    }
                    // (by keys a shown garment is taken from its head by Enter, as by the second click)
                    Spot::Near(id) => {
                        if view.shown_id(id).is_some() {
                            out.push(Action::PickUp(id));
                        } else {
                            self.once(view, Spot::Near(id), out);
                        }
                    }
                    Spot::Found(i) => out.push(Action::Take(i)),
                    Spot::All(place) => take_all_of(view, place, out),
                    _ => {}
                },
            }
        }
        // survive.rs drops on X with the bag open; a container shows the bag without it being open
        if pressed & KEY_BRAKE != 0 && !view.bag_open {
            if let Spot::Cell(c) = self.mark {
                out.push(Action::Drop(view.named(c)));
            }
        }
    }

    // The shown garment whose section the mark is in: on its head, a cell of its grid, or its "take all".
    fn section(&self, view: &View) -> Option<u32> {
        match self.mark {
            Spot::Cell(c) => view.shown_in(c.place).map(|o| o.id),
            Spot::All(place) => view.shown_in(place).map(|o| o.id),
            Spot::Near(id) => view.shown_id(id).map(|o| o.id),
            _ => None,
        }
    }

    // The mark goes to the nearest other cell or thing that way.
    fn step_mark(&mut self, view: &View, l: &Layout, dx: i32, dy: i32) {
        let from = l.rect_of(view, self.mark).unwrap_or(l.panel);
        let own = l.column_of(self.mark);
        let (fx, fy) = from.middle();
        let mut best = 1 << 30;
        let mut to: Option<Spot> = None;
        {
            // how far a box is that way; what another column has scrolled out of sight is not there
            let mut look = |spot: Spot, r: Rect, column: u8| {
                let (x, y) = r.middle();
                if column != MIDDLE && column != own {
                    let v = l.views[column as usize];
                    if y < v.y || y >= v.y + v.h {
                        return;
                    }
                }
                let past = if dx > 0 { x >= from.x + from.w } else if dx < 0 { x < from.x } else if dy > 0 { y >= from.y + from.h } else { y < from.y };
                if !past {
                    return;
                }
                let along = (x - fx) * dx + (y - fy) * dy;
                let aside = ((x - fx) * dy).abs() + ((y - fy) * dx).abs();
                let score = along + 3 * aside;
                if score < best {
                    best = score;
                    to = Some(spot);
                }
            };
            for p in l.panes.iter() {
                if p.body() {
                    look(Spot::Cell(Cell::on(p.place)), p.at, p.column);
                    continue;
                }
                for y in 0..p.rows {
                    for x in 0..p.cols {
                        look(Spot::Cell(Cell::new(p.place, x, y)), p.cells(x, y, 1, 1), p.column);
                    }
                }
            }
            for t in l.tiles.iter() {
                look(t.spot, t.at, LEFT);
            }
            for a in l.all.iter() {
                look(Spot::All(a.0), a.1, LEFT);
            }
            if self.carry.is_some() {
                look(Spot::Ground, Rect::new(l.ground.x, l.ground.y, l.ground.w, l.title), LEFT);
                for k in 0..KEYS {
                    look(Spot::Key(k), l.keys[k], MIDDLE);
                }
            }
        }
        if let Some(s) = to {
            self.mark = s;
        }
    }

    // A column is scrolled until the mark shows.
    fn reveal(&mut self, view: &View, l: &Layout) {
        let column = l.column_of(self.mark);
        if column == MIDDLE {
            return;
        }
        if let Some(r) = l.rect_of(view, self.mark) {
            let k = column as usize - 1;
            let v = l.views[column as usize];
            // (with the title line over it)
            let (top, bottom) = (r.y - l.title, r.y + r.h);
            if bottom > v.y + v.h {
                self.scroll[k] += bottom - (v.y + v.h);
            }
            if top < v.y {
                self.scroll[k] -= v.y - top;
            }
            self.scroll[k] = self.scroll[k].max(0).min(l.most(k));
        }
    }
}
