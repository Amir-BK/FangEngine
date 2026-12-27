// Parked cars: removed and placed on the list, and in the game's ring of cars, where one the player took stays taken.

use worldgen::colour::Look;
use worldgen::edits;
use worldlib::cars::Cars;
use worldlib::obstacle::KIND_CAR;
use worldlib::parkedcars::{Parked, MAX_PER_CHUNK};
use worldlib::world::World;

use crate::same::{self, differ};
use crate::things;
use crate::Tally;

fn same_car(a: &Parked, b: &Parked) -> bool {
    a.x == b.x && a.y == b.y && a.angle == b.angle && a.style == b.style && a.paint == b.paint && a.look == b.look && a.n == b.n
}

// The cars that stand in the chunk, as the game puts them into its obstacles.
fn standing(w: &mut World, cars: &mut Cars, cx: i32, cy: i32) -> usize {
    w.stream(cx, cy, 3, 0);
    for _i in 0..40 {
        cars.stream(w, cx, cy);
    }
    let mut n = 0;
    if let Some(i) = w.get(cx, cy) {
        for o in w.slots[i].obs.iter() {
            if o.kind == KIND_CAR {
                n += 1;
            }
        }
    }
    n
}

// Does a car stand at (x, y) in the chunk?
fn stands_at(w: &World, cx: i32, cy: i32, x: f64, y: f64) -> bool {
    if let Some(i) = w.get(cx, cy) {
        for o in w.slots[i].obs.iter() {
            if o.kind == KIND_CAR && (o.x - x).abs() < 1.0 && (o.y - y).abs() < 1.0 {
                return true;
            }
        }
    }
    false
}

pub fn run(t: &mut Tally) {
    let look = Look::new();
    let mut w = things::world_for(0, false, false);
    // the chunk near the start with the most parked cars, two at least
    let (mut cx, mut cy) = (0, 0);
    let mut list: Vec<Parked> = Vec::new();
    for y in -8..6 {
        for x in -6..8 {
            let c = things::cars_of(&mut w, x, y);
            if c.len() > list.len() {
                list = c;
                cx = x;
                cy = y;
            }
        }
    }
    if list.len() < 2 {
        t.check(false, "a chunk with two parked cars near the start town");
        return;
    }
    let a = same::print(&mut w, &look, cx, cy, true);
    let gone = list[0];
    same::edit(&mut w, &format!("remove car {} {}\n", gone.x.round(), gone.y.round()));
    let got = things::cars_of(&mut w, cx, cy);
    let mut rest = got.len() + 1 == list.len();
    for i in 0..got.len() {
        rest = rest && same_car(&got[i], &list[i + 1]);
    }
    let b = same::print(&mut w, &look, cx, cy, true);
    t.check(rest && a.tris == b.tris && a.obs == b.obs && a.props == b.props, &format!("remove car: the other {} stay as they were, none takes its place, the land is the same", got.len()));

    // placed cars follow, past the limit of a chunk
    let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    same::edit(&mut w, &format!("place car pickup {} {} turn 90 paint 2\nplace car sedan {} {} paint 7\n", ox + 300.0, oy + 300.0, ox + 600.0, oy + 300.0));
    let got = things::cars_of(&mut w, cx, cy);
    let mut right = got.len() == list.len() + 2;
    if right {
        for i in 0..list.len() {
            right = right && same_car(&got[i], &list[i]);
        }
        let p = got[list.len()];
        let q = got[list.len() + 1];
        right = right && p.style == 1 && p.paint == 2 && (p.angle - 1.5707963267948966).abs() < 1.0e-9 && p.n >= MAX_PER_CHUNK as i32 && q.style == 0 && q.paint == 7 && q.angle == 0.0 && q.n >= MAX_PER_CHUNK as i32 && q.n != p.n;
    }
    t.check(right, "two placed cars follow the chunk's own, with their style, paint and heading");
    let n = same::print(&mut w, &look, cx + 1, cy, true);
    w.set_edits(edits::Edits::none());
    let m = same::print(&mut w, &look, cx + 1, cy, true);
    t.check(differ(&n.cars, &m.cars) == (0, 0), "the next chunk's cars are the same");

    // in the game: the player takes one, then an edit takes another
    let mut cars = Cars::new();
    let all = list.len();
    let start = standing(&mut w, &mut cars, cx, cy);
    let taken = list[all - 1];
    let other = list[0];
    let mut boarded = false;
    if let Some((_d, i, k)) = cars.in_reach(&w, [taken.x, taken.y, w.footing(taken.x, taken.y)]) {
        cars.board(&mut w, i, k, 0.0, (taken.x, taken.y, 500.0));
        boarded = cars.driving();
    }
    let after = standing(&mut w, &mut cars, cx, cy);
    t.check(start == all && boarded && after == all - 1, &format!("in the game: {} cars stand in the chunk, the player takes one", start));
    same::edit(&mut w, &format!("remove car {} {}\nplace car sedan {} {}\n", other.x.round(), other.y.round(), ox + 500.0, oy + 500.0));
    let edited = standing(&mut w, &mut cars, cx, cy);
    let placed = stands_at(&w, cx, cy, ox + 500.0, oy + 500.0);
    t.check(edited == all - 1 && placed && !stands_at(&w, cx, cy, taken.x, taken.y) && !stands_at(&w, cx, cy, other.x, other.y), "with another removed and one placed: the placed one stands, the taken and the removed ones do not");
    w.set_edits(edits::Edits::none());
    let without = standing(&mut w, &mut cars, cx, cy);
    t.check(without == all - 1 && !stands_at(&w, cx, cy, taken.x, taken.y) && stands_at(&w, cx, cy, other.x, other.y), "without the edits the removed one is back and the taken one is still taken");
}
