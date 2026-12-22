// The towns' dressing: each kind removed and placed, the wires of a pole, bushes kept out of what was removed.

use worldgen::colour::Look;
use worldgen::edits;
use worldgen::terrain::Ctx;
use worldlib::townprops::{self, Prop};
use worldlib::world::World;

use crate::same::{self, differ};
use crate::things::{self, Chunks};
use crate::trees::{line_of, lone};
use crate::Tally;

// Every field of two lists the same.
fn same_props(a: &[Prop], b: &[Prop]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for i in 0..a.len() {
        let (p, q) = (a[i], b[i]);
        if p.kind != q.kind || p.x != q.x || p.y != q.y || p.ux != q.ux || p.uy != q.uy || p.len != q.len || p.wid != q.wid || p.tint != q.tint || p.seed != q.seed {
            return false;
        }
    }
    true
}

// `list` without the props a removal of `kind` at (x, y), within r, names (a wire goes with either of its poles).
fn without(list: &[Prop], kind: u8, x: f64, y: f64, r: f64) -> Vec<Prop> {
    let near = |px: f64, py: f64| (px - x) * (px - x) + (py - y) * (py - y) <= r * r;
    let mut out = Vec::new();
    for i in 0..list.len() {
        let p = list[i];
        let goes = if p.kind == townprops::PROP_WIRE {
            (kind == edits::POLE || kind == edits::ALL) && (near(p.x, p.y) || near(p.x + p.ux * p.len, p.y + p.uy * p.len))
        } else {
            match things::prop_kind(p.kind) {
                Some(k) => (kind == k || kind == edits::ALL) && near(p.x, p.y),
                None => false,
            }
        };
        if !goes {
            out.push(p);
        }
    }
    out
}

fn removals(t: &mut Tally, w: &mut World, look: &Look, chunks: &mut Chunks) {
    let mut found = 0;
    let mut bad = String::new();
    let mut absent = String::new();
    for kind in edits::LAMP..edits::ALL {
        w.set_edits(edits::Edits::none());
        let thing = match lone(chunks, w, look, kind) {
            Some(v) => v,
            None => {
                absent.push_str(&format!(" {}", edits::KINDS[kind as usize]));
                continue;
            }
        };
        found += 1;
        let (cx, cy) = (edits::chunk_of(thing.x), edits::chunk_of(thing.y));
        let list = things::props_of(w, cx, cy);
        let a = same::print(w, look, cx, cy, true);
        same::edit(w, &line_of(edits::KINDS[kind as usize], &thing));
        let got = things::props_of(w, cx, cy);
        let b = same::print(w, look, cx, cy, true);
        let want = without(&list, kind, thing.x.round(), thing.y.round(), 12.0);
        let (lost, new) = differ(&a.tris, &b.tris);
        if !(want.len() < list.len() && same_props(&want, &got) && lost > 0 && new == 0 && differ(&a.obs, &b.obs).1 == 0 && a.cars == b.cars) {
            bad.push_str(&format!(" {}", edits::KINDS[kind as usize]));
        }
    }
    t.check(bad.len() == 0 && found >= 17, &format!("removals of {} kinds of dressing take those props and nothing else, and nothing appears{}{}{}{}", found, if bad.len() > 0 { "; wrong:" } else { "" }, bad, if absent.len() > 0 { "; none found of:" } else { "" }, absent));
}

// A pole whose wire comes from the chunk before: removing it takes the wire there, seen from either chunk's context.
fn wires(t: &mut Tally, w: &mut World) {
    w.set_edits(edits::Edits::none());
    for cy in -8..6 {
        for cx in -6..8 {
            let list = things::props_of(w, cx, cy);
            for i in 0..list.len() {
                let p = list[i];
                if p.kind != townprops::PROP_WIRE {
                    continue;
                }
                let (fx, fy) = (p.x + p.ux * p.len, p.y + p.uy * p.len);
                let (ex, ey) = (edits::chunk_of(fx), edits::chunk_of(fy));
                if ex == cx && ey == cy {
                    continue;
                }
                let there = things::props_of(w, ex, ey);
                if without(&there, edits::POLE, fx, fy, 12.0).len() == there.len() {
                    continue;
                }
                same::edit(w, &format!("remove pole {} {}\n", fx, fy));
                let here = things::props_of(w, cx, cy);
                let other = things::props_of(w, ex, ey);
                t.check(same_props(&here, &without(&list, edits::POLE, fx, fy, 12.0)) && here.len() < list.len(), "removing a pole takes the wire that ends at it from the next chunk");
                t.check(same_props(&other, &without(&there, edits::POLE, fx, fy, 12.0)) && other.len() < there.len(), "and the pole from its own");
                // the neighbour's context answers as the chunk's own
                let seed = w.seed;
                let ctx = Ctx::new(&seed, &mut w.cache, ex, ey);
                let mut asked = Vec::new();
                townprops::list_props(&ctx, cx, cy, &mut asked);
                t.check(same_props(&asked, &here), "a neighbour's context lists the edited chunk the same");
                // and from the chunk on the other side, the farthest from the removal
                let ctx = Ctx::new(&seed, &mut w.cache, 2 * cx - ex, 2 * cy - ey);
                townprops::list_props(&ctx, cx, cy, &mut asked);
                t.check(same_props(&asked, &here), "so does the context of the neighbour on the far side of the removal");
                return;
            }
        }
    }
    t.check(false, "a wire that crosses into the next chunk");
}

pub fn run(t: &mut Tally) {
    let look = Look::new();
    let mut w = things::world_for(0, false, false);
    let mut chunks = Chunks::new();
    removals(t, &mut w, &look, &mut chunks);
    wires(t, &mut w);

    // everything of a town's gardens round one place: no bush, fence or anything else comes where it stood
    w.set_edits(edits::Edits::none());
    let shed = lone(&mut chunks, &mut w, &look, edits::SHED);
    let at = match shed {
        Some(v) => v,
        None => {
            t.check(false, "a shed near the start town");
            return;
        }
    };
    let (cx, cy) = (edits::chunk_of(at.x), edits::chunk_of(at.y));
    let a = same::print(&mut w, &look, cx, cy, true);
    let af = same::print(&mut w, &look, cx, cy, false);
    let mut lines = String::new();
    for kind in ["fence", "hedge", "path", "drive", "shed", "shrub", "table", "veg", "soil"] {
        lines.push_str(&format!("remove {} {} {} within 600\n", kind, at.x.round(), at.y.round()));
    }
    same::edit(&mut w, &lines);
    let b = same::print(&mut w, &look, cx, cy, true);
    let bf = same::print(&mut w, &look, cx, cy, false);
    let (lost, new) = differ(&a.tris, &b.tris);
    t.check(lost > 100 && new == 0, &format!("gardens cleared within 600: {} triangles less, none new (no bush in their place)", lost));
    let (lost, new) = differ(&af.tris, &bf.tris);
    t.check(lost > 0 && new == 0 && differ(&af.obs, &bf.obs).1 == 0, "the far variant loses the sheds there");

    // one of each placed
    w.set_edits(edits::Edits::none());
    let list = things::props_of(&mut w, cx, cy);
    let names = ["lamp", "mailbox", "bin", "bench", "hydrant", "sign", "shed", "table", "shrub"];
    let kinds = [townprops::PROP_LAMP, townprops::PROP_MAILBOX, townprops::PROP_BIN, townprops::PROP_BENCH, townprops::PROP_HYDRANT, townprops::PROP_SIGN, townprops::PROP_SHED, townprops::PROP_TABLE, townprops::PROP_SHRUB];
    let mut lines = String::new();
    for k in 0..9 {
        lines.push_str(&format!("place {} {} {} turn 90\n", names[k], (cx as f64) * 1000.0 + 100.0 + 100.0 * (k as f64), (cy as f64) * 1000.0 + 450.0));
    }
    same::edit(&mut w, &lines);
    let got = things::props_of(&mut w, cx, cy);
    let mut right = got.len() == list.len() + 9 && same_props(&list, &got[..list.len()]);
    if right {
        for k in 0..9 {
            let p = got[list.len() + k];
            // turned 90 degrees it faces south: along u, or for a shed its door's side
            let (dx, dy) = if p.kind == townprops::PROP_SHED { (-p.uy, p.ux) } else { (p.ux, p.uy) };
            right = right && p.kind == kinds[k] && dy > 0.999 && dx.abs() < 0.001;
        }
    }
    t.check(right, "nine placed things follow the chunk's own dressing, facing as the file says");
    let b = same::print(&mut w, &look, cx, cy, true);
    let bf = same::print(&mut w, &look, cx, cy, false);
    let (lost, new) = differ(&a.tris, &b.tris);
    let (olost, onew) = differ(&a.obs, &b.obs);
    t.check(lost == 0 && new > 0 && olost == 0 && onew == 9 && differ(&a.lamps, &b.lamps) == (0, 1) && a.cars == b.cars, &format!("they add {} triangles, nine obstacles and a lamp's light, and take nothing", new));
    let (lost, new) = differ(&af.tris, &bf.tris);
    t.check(lost == 0 && new > 0 && differ(&af.lamps, &bf.lamps) == (0, 1), "far off only the placed shed and the lamp's light");

    // the plain look has no dressing, placed or not
    w.set_rich(false);
    let p = same::print(&mut w, &look, cx, cy, true);
    w.set_edits(edits::Edits::none());
    let q = same::print(&mut w, &look, cx, cy, true);
    t.check(p.tris == q.tris && p.obs == q.obs, "without the richer look the placed dressing is not there");
}
