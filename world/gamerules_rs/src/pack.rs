//! An inventory: one list of all that somebody wears and carries. An entry says in which place it lies and in which cell (its upper left one). Since no
//! two overlap, place, x and y name an entry. A garment's things are in place INSIDE + its own; a garment that lies on the ground is a list of its own,
//! the garment first, with its things in place INSIDE.

// Made from world/gamerules/src/pack.rt by tools/strip.sh: change that file, not this one.

use crate::things::{grid, kind, size, slot, stack, BACK, HANDS, HOLSTER, INSIDE, LEGS, PLACES, SECOND, SHOULDER, SIDE, TOP, VEST};

#[derive(Clone, Copy)]
pub struct Entry {
    pub item: u8,
    pub count: u16,
    pub place: u8,
    pub x: u8,
    pub y: u8,
    /// A quarter round: as wide as it was high.
    pub turned: bool,
}

/// The cells it takes, wide and high.
pub fn shape(item: u8, turned: bool) -> (u8, u8) {
    let (w, h) = size(item);
    if turned { (h, w) } else { (w, h) }
}

/// The entry whose upper left cell that is.
pub fn at(list: &[Entry], place: u8, x: u8, y: u8) -> Option<usize> {
    let mut i = 0;
    while i < list.len() {
        let e = list[i];
        if e.place == place && e.x == x && e.y == y {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The grid of a place: of the garment that is worn or held there. A garment that lies in a grid gives no room: there is no deeper nesting.
pub fn grid_of(list: &[Entry], place: u8) -> (u8, u8) {
    if place < INSIDE || place >= INSIDE + PLACES {
        return (0, 0);
    }
    match at(list, place - INSIDE, 0, 0) {
        Some(i) => grid(list[i].item),
        None => (0, 0),
    }
}

/// Is there anything inside what is in this place on the body?
pub fn filled(list: &[Entry], place: u8) -> bool {
    if place >= PLACES {
        return false;
    }
    let mut i = 0;
    while i < list.len() {
        if list[i].place == place + INSIDE {
            return true;
        }
        i += 1;
    }
    false
}

/// Do a and b, each from a cell on and that long, have a cell in common?
fn meet(a: u8, a_long: u8, b: u8, b_long: u8) -> bool {
    if a <= b { b - a < a_long } else { a - b < b_long }
}

/// Could it lie there? The place takes such a thing, it is inside the grid, and on nothing but the entry `but`.
pub fn room(list: &[Entry], item: u8, place: u8, x: u8, y: u8, turned: bool, but: Option<usize>) -> bool {
    let (w, h) = shape(item, turned);
    if place < INSIDE {
        if place >= PLACES || x != 0 || y != 0 || turned || (place != HANDS && slot(item) != kind(place)) {
            return false;
        }
    } else {
        let (wide, high) = grid_of(list, place);
        if w > wide || h > high || x > wide - w || y > high - h {
            return false;
        }
    }
    let skip = match but {
        Some(i) => i,
        None => list.len(),
    };
    let mut i = 0;
    while i < list.len() {
        let e = list[i];
        if i != skip && e.place == place {
            if place < INSIDE {
                return false;
            }
            let (ew, eh) = shape(e.item, e.turned);
            if meet(x, w, e.x, ew) && meet(y, h, e.y, eh) {
                return false;
            }
        }
        i += 1;
    }
    true
}

/// Is the list in order: is every entry something that lies where it may, and no two in each other's way? (What comes from a save or over a line
/// is not known to be.)
pub fn neat(list: &[Entry]) -> bool {
    let mut i = 0;
    while i < list.len() {
        let e = list[i];
        if e.count == 0 || !room(list, e.item, e.place, e.x, e.y, e.turned, Some(i)) {
            return false;
        }
        i += 1;
    }
    true
}

/// Is it what a garment with things in it is, as `part` gives it: the garment first, in the hands, its things behind it in place INSIDE, and all of
/// it in order?
pub fn loose(list: &[Entry]) -> bool {
    if list.len() == 0 {
        return true;
    }
    if list[0].place != HANDS {
        return false;
    }
    let mut i = 1;
    while i < list.len() {
        if list[i].place != INSIDE {
            return false;
        }
        i += 1;
    }
    neat(list)
}

/// The first free cells of a place for it, as it is or turned: (x, y, turned).
pub fn spot_in(list: &[Entry], item: u8, place: u8) -> Option<(u8, u8, bool)> {
    if place < INSIDE {
        return if room(list, item, place, 0, 0, false, None) { Some((0, 0, false)) } else { None };
    }
    let (wide, high) = grid_of(list, place);
    let mut y = 0;
    while y < high {
        let mut x = 0;
        while x < wide {
            if room(list, item, place, x, y, false, None) {
                return Some((x, y, false));
            }
            if room(list, item, place, x, y, true, None) {
                return Some((x, y, true));
            }
            x += 1;
        }
        y += 1;
    }
    None
}

/// Where a new thing goes: what is worn first (so that weapons are in their own places), then the grids from top to back, then the hands.
/// Clothes are not put on by themselves.
pub fn spot(list: &[Entry], item: u8) -> Option<Entry> {
    let order = [SHOULDER, SECOND, HOLSTER, SIDE, TOP + INSIDE, VEST + INSIDE, LEGS + INSIDE, BACK + INSIDE, HANDS];
    let mut i = 0;
    while i < 9 {
        let place = order[i];
        if let Some((x, y, turned)) = spot_in(list, item, place) {
            return Some(Entry { item, count: 1, place, x, y, turned });
        }
        i += 1;
    }
    None
}

pub fn count(list: &[Entry], item: u8) -> u64 {
    let mut n: u64 = 0;
    let mut i = 0;
    while i < list.len() {
        if list[i].item == item {
            n = n.saturating_add(list[i].count as u64);
        }
        i += 1;
    }
    n
}

/// Puts up to `n` of an item in: onto its stacks, then into free cells. Answers how many went in.
pub fn add(list: &mut Vec<Entry>, item: u8, n: u16) -> u16 {
    let most = stack(item);
    let mut left = n;
    let mut i = 0;
    while i < list.len() {
        let e = list[i];
        if e.item == item && e.count < most && left > 0 {
            let k = if left < most - e.count { left } else { most - e.count };
            list[i] = Entry { item: e.item, count: e.count + k, place: e.place, x: e.x, y: e.y, turned: e.turned };
            left -= k;
        }
        i += 1;
    }
    while left > 0 {
        let e = match spot(list, item) {
            Some(e) => e,
            None => return n - left,
        };
        let k = if left < most { left } else { most };
        list.push(Entry { item, count: k, place: e.place, x: e.x, y: e.y, turned: e.turned });
        left -= k;
    }
    n
}

/// Takes up to `n` out of one entry. Answers how many. One that is empty then is gone; a garment with things in it is left alone (`part` takes it).
pub fn take(list: &mut Vec<Entry>, i: usize, n: u16) -> u16 {
    if i >= list.len() {
        return 0;
    }
    let e = list[i];
    if filled(list, e.place) {
        return 0;
    }
    if n < e.count {
        list[i] = Entry { item: e.item, count: e.count - n, place: e.place, x: e.x, y: e.y, turned: e.turned };
        return n;
    }
    let _ = list.remove(i);
    e.count
}

/// Takes up to `n` of an item out, wherever it is, the last entries first. Answers how many.
pub fn spend(list: &mut Vec<Entry>, item: u8, n: u16) -> u16 {
    let mut left = n;
    let mut i = list.len();
    while i > 0 && left > 0 {
        i -= 1;
        if list[i].item == item {
            left -= take(list, i, left);
        }
    }
    n - left
}

/// Moves `n` of an entry to another cell: onto a stack of the same item as many as fit, else into free cells. A garment takes its things along to another
/// place on the body, and goes into no grid while it has any. False: nothing was done.
pub fn shift(list: &mut Vec<Entry>, i: usize, n: u16, place: u8, x: u8, y: u8, turned: bool) -> bool {
    if i >= list.len() {
        return false;
    }
    let e = list[i];
    if n == 0 || n > e.count {
        return false;
    }
    if let Some(j) = at(list, place, x, y) {
        let b = list[j];
        let most = stack(e.item);
        if j != i && b.item == e.item && b.count < most {
            if filled(list, e.place) {
                return false;
            }
            let k = if n < most - b.count { n } else { most - b.count };
            list[j] = Entry { item: b.item, count: b.count + k, place: b.place, x: b.x, y: b.y, turned: b.turned };
            if k < e.count {
                list[i] = Entry { item: e.item, count: e.count - k, place: e.place, x: e.x, y: e.y, turned: e.turned };
            } else {
                let _ = list.remove(i);
            }
            return true;
        }
    }
    if n < e.count {
        if !room(list, e.item, place, x, y, turned, None) {
            return false;
        }
        list[i] = Entry { item: e.item, count: e.count - n, place: e.place, x: e.x, y: e.y, turned: e.turned };
        list.push(Entry { item: e.item, count: n, place, x, y, turned });
        return true;
    }
    let full = filled(list, e.place);
    // (not into its own pockets)
    if (e.place < PLACES && place == e.place + INSIDE) || (full && place >= PLACES) || !room(list, e.item, place, x, y, turned, Some(i)) {
        return false;
    }
    list[i] = Entry { item: e.item, count: e.count, place, x, y, turned };
    if full && place != e.place {
        relabel(list, e.place + INSIDE, place + INSIDE);
    }
    true
}

/// All that is in the place `from` is in `to` from now on.
fn relabel(list: &mut Vec<Entry>, from: u8, to: u8) {
    let mut i = 0;
    while i < list.len() {
        let e = list[i];
        if e.place == from {
            list[i] = Entry { item: e.item, count: e.count, place: to, x: e.x, y: e.y, turned: e.turned };
        }
        i += 1;
    }
}

/// An entry leaves with all that is in it: it comes first, as if in the hands, its things behind it in place INSIDE. Empty: there is no such entry.
pub fn part(list: &mut Vec<Entry>, i: usize) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    if i >= list.len() {
        return out;
    }
    let e = list.remove(i);
    out.push(Entry { item: e.item, count: e.count, place: HANDS, x: 0, y: 0, turned: false });
    if e.place < PLACES {
        let inside = e.place + INSIDE;
        let mut kept: Vec<Entry> = Vec::new();
        let mut j = 0;
        while j < list.len() {
            let t = list[j];
            if t.place == inside {
                out.push(Entry { item: t.item, count: t.count, place: INSIDE, x: t.x, y: t.y, turned: t.turned });
            } else {
                kept.push(t);
            }
            j += 1;
        }
        *list = kept;
    }
    out
}

/// What `part` gave comes in, to that cell. One with things in it only goes on the body. False: nothing was done.
pub fn join(list: &mut Vec<Entry>, parted: &[Entry], place: u8, x: u8, y: u8, turned: bool) -> bool {
    if parted.len() == 0 {
        return false;
    }
    if (parted.len() > 1 && place >= PLACES) || !room(list, parted[0].item, place, x, y, turned, None) {
        return false;
    }
    let e = parted[0];
    list.push(Entry { item: e.item, count: e.count, place, x, y, turned });
    let mut i = 1;
    while i < parted.len() {
        let t = parted[i];
        list.push(Entry { item: t.item, count: t.count, place: if place < PLACES { place + INSIDE } else { INSIDE }, x: t.x, y: t.y, turned: t.turned });
        i += 1;
    }
    true
}
