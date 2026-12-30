// What a zombie wears is what its body gives (people.rs, dead_gear): the table of it holds what the figures have faces for, every body holds just
// what is seen on it, and what was taken off one is not drawn on it any more.

use fang::anim::Skeleton;
use fang::host::KEY_E;
use fang::math::{cos, sin};
use survival::bag::{self, Cell, BACK};
use survival::item::{self, ItemId};
use survival::foe::{self, FoeKind};
use survival::senses::Mind;
use worldlib::onslaught::Figure;
use worldlib::people::{self, LOOK_FACE, LOOK_HAT, LOOK_LAYER, LOOK_PACK};
use worldlib::planar;
use worldlib::rigdata;
use worldlib::survive::Action;
use worldlib::survive_foes::gear_of;

use crate::harness::{frame, input, new_game, survival, survival_mut, Check};

const KINDS: [(FoeKind, &str); 5] = [(foe::WALKER, "walker"), (foe::FERAL, "feral"), (foe::POLICE, "police"), (foe::SOLDIER, "soldier"), (foe::BRUTE, "brute")];
const BITS: [u8; 4] = [LOOK_HAT, LOOK_PACK, LOOK_LAYER, LOOK_FACE];
const SUIT: usize = 7; // its tie is no gear
const BODIES: u32 = 4000;

pub fn run(c: &mut Check) {
    tables(c);
    bodies(c);
    taken(c);
}

// The faces that people.vert leaves out by a bit of the look carry it in their region: 40 to a slot, the slot of bit b is b - 1.
fn tables(c: &mut Check) {
    let skel = Skeleton::new(&rigdata::PARENTS, &rigdata::REST_POS, &rigdata::REST_ROT);
    let mut wrong = String::new();
    for which in 0..people::DEAD_FIGURES {
        let mesh = people::dead(&skel, which, 0);
        let gear = planar::gear(which);
        for k in 0..4 {
            let slot = k as u8 + 1;
            let there = mesh.verts.iter().any(|q| q.color[0] / 40 == slot);
            if gear[k].0 != BITS[k] || there != gear[k].1.is_some() && !(which == SUIT && BITS[k] == LOOK_LAYER) {
                wrong.push_str(&format!(" figure {} part {}", which, k));
            }
        }
    }
    c.line(wrong.is_empty(), &format!("what the figures of the dead have on is what can be taken off them{}", wrong));
}

fn wearable(what: ItemId) -> bool {
    bag::is_clothing(what)
}

fn bodies(c: &mut Check) {
    let g = new_game();
    let mut wrong = 0;
    let mut on: Vec<(u8, ItemId)> = Vec::new();
    for (kind, name) in KINDS {
        let mut n = [0u32; 4];
        for id in 1..=BODIES {
            gear_of(id, kind, &mut on);
            let holds = survival(&g).body_holds(id, kind);
            let worn: Vec<ItemId> = holds.iter().filter(|s| wearable(s.item)).map(|s| s.item).collect();
            // (a pack may be another one than most have)
            let found = on.iter().all(|(bit, what)| worn.iter().any(|w| w == what || *bit == LOOK_PACK && bag::slot(*w) == BACK));
            let last = on.iter().all(|(bit, _)| *bit != LOOK_PACK) || holds.last().map_or(false, |s| bag::slot(s.item) == BACK);
            if !found || worn.len() != on.len() || !last {
                wrong += 1;
            }
            for k in 0..4 {
                n[k] += on.iter().any(|(bit, _)| *bit == BITS[k]) as u32;
            }
        }
        let share = |k: usize| n[k] as f64 * 100.0 / BODIES as f64;
        println!("      of 100 {}: {:.1} with a hat, {:.1} with a pack, {:.1} with a vest, {:.1} with something on the face", name, share(0), share(1), share(2), share(3));
        if kind == foe::WALKER {
            c.line(share(1) > 5.0 && share(1) < 11.0 && share(2) < 15.0, "what gives room is rare on walkers");
        }
    }
    c.line(wrong == 0, &format!("a body holds just what is seen on it ({} of {} do not)", wrong, BODIES * 5));
}

// The figure of zombie `id` as the drawing gets it.
fn drawn(g: &worldlib::game::Game, id: u32) -> Option<Figure> {
    let mut figures: Vec<Figure> = Vec::new();
    survival(g).figures(&mut figures);
    figures.iter().find(|f| f.id == id).copied()
}

// A walker with a pack and a hat is killed and searched, its pack taken, and then the rest.
fn taken(c: &mut Check) {
    let mut g = new_game();
    for _i in 0..5 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    survival_mut(&mut g).loot.ground.clear();
    survival_mut(&mut g).bag.list.retain(|e| e.place != BACK);
    let (x, y, z, yaw) = (g.ch.x, g.ch.y, g.ch.z, g.ch.yaw);
    let mut on: Vec<(u8, ItemId)> = Vec::new();
    let mut id = 0;
    for _i in 0..2000 {
        survival_mut(&mut g).foes.list.clear();
        id = survival_mut(&mut g).foes.spawn(foe::WALKER, x - (sin(yaw) as f64) * 40.0, y - (cos(yaw) as f64) * 40.0, z, yaw, Mind::Idle, false);
        gear_of(id, foe::WALKER, &mut on);
        if on.iter().any(|q| q.0 == LOOK_PACK) && on.iter().any(|q| q.0 == LOOK_HAT) {
            break;
        }
    }
    let every = on.iter().fold(0, |a, q| a | q.0);
    let alive = drawn(&g, id).map(|f| f.taken);
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 1000.0, false, x, y, 0.0, 0.0);
    }
    for _i in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let dead = drawn(&g, id).map(|f| f.taken);
    frame(&mut g, &input(KEY_E, 0));
    for _i in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    let searched = drawn(&g, id).map(|f| f.taken);
    let at = survival(&g).loot.container.as_ref().and_then(|q| q.items.iter().position(|s| bag::slot(s.item) == BACK));
    c.line(alive == Some(0) && dead == Some(0) && searched == Some(0) && at.is_some(), "a searched body still wears its pack, which lies in the window");
    if let Some(i) = at {
        survival_mut(&mut g).take_from_container(i);
    }
    frame(&mut g, &input(0, 0));
    let worn = bag::index_in(&survival(&g).bag.list, Cell::on(BACK)).is_some();
    let bare = drawn(&g, id).map(|f| f.taken);
    c.line(worn && bare == Some(LOOK_PACK), "the pack is on the player's back, and off the body's");
    survival_mut(&mut g).act(Action::TakeAll);
    frame(&mut g, &input(0, 0));
    let left = drawn(&g, id).map(|f| f.taken);
    let look = people::bared([0, 0, every, 0], every);
    c.line(left == Some(every) && look[2] == people::LOOK_HAIR, "with everything taken nothing of it is drawn, and the hair that was under the hat is");
    let names: Vec<&str> = on.iter().map(|q| item::def(q.1).name).collect();
    println!("      it wore: {}", names.join(", "));
}
