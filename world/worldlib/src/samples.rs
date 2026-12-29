// samples - one building of every kind there is to walk into, on lots of the sizes the world gives it, on level ground at the origin:
// for the tools that look at rooms without a world round them (roomcheck, furnishview).

use fang::batch::Batch;
use worldgen::airfield::{HANGAR_HU, HANGAR_HV};
use worldgen::civic::*;
use worldgen::outposts::{BASE, LAB, NUCLEAR, PRISON, WATCH};
use worldgen::skilift::{LODGE_D, LODGE_W};

use crate::housewalk::HouseWalk;
use crate::sites::{self, GATEHOUSE, STORE};
use crate::gfx::Pal;
use crate::town::{Frame, HouseSpec};

#[derive(Clone, Copy)]
pub struct Sample {
    pub name: &'static str,
    pub spec: HouseSpec,
}

// Is a room only gone through? The halls of the public buildings, the stairwells of the flats, the bunker's passages and the church's porch.
pub fn passage(kind: u8) -> bool {
    kind == crate::civic::SERVICE || kind == crate::flats::STAIRWELL || kind == crate::bunker::PASSAGE || kind == crate::church::PORCH
}

fn lot(civic: u8, n: u32, w: f64, d: f64, storeys: i32) -> HouseSpec {
    // (the lot names the house: its place is the seed of what is in it)
    let s = HouseSpec { civic: civic, lcx: n as f64 * 960.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: storeys, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: 0.0, door_side: 0 };
    if sites::of_sites(civic) { s } else { crate::civic::spec(s) }
}

// `houses`: so many homes of each size (they differ by their seed; a public building of one size is always the same, or nearly).
pub fn samples(houses: u32) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::new();
    let mut add = |name: &'static str, spec: HouseSpec| out.push(Sample { name: name, spec: spec });
    let homes: [(&'static str, i32, [(f64, f64); 3]); 4] = [
        ("bungalow", 1, [(520.0, 320.0), (570.0, 478.0), (619.0, 620.0)]),
        ("wide bungalow", 1, [(620.0, 320.0), (710.0, 478.0), (800.0, 620.0)]),
        ("two storeys", 2, [(520.0, 320.0), (660.0, 478.0), (800.0, 620.0)]),
        ("three storeys", 3, [(520.0, 320.0), (660.0, 478.0), (800.0, 620.0)]),
    ];
    for (name, storeys, sizes) in homes {
        for n in 0..houses {
            for (k, (w, d)) in sizes.iter().enumerate() {
                add(name, lot(0, n * 3 + k as u32, *w, *d, storeys));
            }
        }
    }
    for n in 0..4 {
        for (w, d) in [(512.0, 360.0), (620.0, 460.0), (800.0, 620.0)] {
            add("flats", lot(FLATS, n, w, d, 4));
            add("flats of a large town", lot(BLOCK, n, w, d, 4));
        }
        add("tower", lot(TOWER, n, 560.0 + n as f64 * 30.0, 460.0, 7));
    }
    let towns = [("police", POLICE), ("school", SCHOOL), ("fire station", FIRE), ("power station", POWER), ("shop", SHOP), ("diner", DINER), ("petrol station", FUEL)];
    for (name, civic) in towns {
        for (n, (w, d)) in [(512.0, 320.0), (512.0, 420.0), (620.0, 360.0), (680.0, 460.0), (740.0, 540.0), (800.0, 620.0)].iter().enumerate() {
            add(name, lot(civic, n as u32, *w, *d, 1));
        }
    }
    for (n, (w, d)) in [(420.0, 340.0), (470.0, 400.0), (560.0, 460.0)].iter().enumerate() {
        add("barn", lot(BARN, n as u32, *w, *d, 1));
    }
    for (n, (w, d)) in [(520.0, 480.0), (660.0, 544.0), (800.0, 620.0)].iter().enumerate() {
        add("church", lot(CHURCH, n as u32, *w, *d, 1));
    }
    let single = [
        ("barracks", BASE, 740.0, 400.0), ("prison", PRISON, 700.0, 460.0), ("prison", PRISON, 600.0, 400.0), ("laboratory", LAB, 780.0, 540.0), ("nuclear", NUCLEAR, 760.0, 400.0),
        ("lookout", WATCH, 200.0, 264.0), ("lodge", LODGE, LODGE_W, LODGE_D), ("harbour office", HARBOUR_OFFICE, 448.0, 384.0), ("warehouse", WAREHOUSE, 800.0, 544.0),
        ("fish hall", FISH_HALL, 704.0, 448.0), ("light keeper", LIGHT_KEEPER, 352.0, 352.0), ("freighter", FREIGHTER, 800.0, 320.0), ("lighthouse", LIGHTHOUSE, 240.0, 240.0),
        ("smokehouse", SMOKEHOUSE, 320.0, 320.0), ("boat shed", BOATSHED, 320.0, 448.0), ("ferry terminal", TERMINAL, 512.0, 352.0), ("transmitter", TRANSMITTER, 640.0, 448.0),
        ("bunker hut", BUNKER_SHED, worldgen::bunker::HUT_W, worldgen::bunker::HUT_D), ("bunker", BUNKER, worldgen::bunker::WIDE, worldgen::bunker::DEEP), ("guard house", GATEHOUSE, 240.0, 240.0), ("airfield store", STORE, 460.0, 640.0),
    ];
    for (n, (name, civic, w, d)) in single.iter().enumerate() {
        add(name, lot(*civic, n as u32, *w, *d, 1));
    }
    add("hangar", sites::hangar_spec(0.0, 0.0, 0.0, 1.0, HANGAR_HU, HANGAR_HV, 0.0));
    add("control tower", sites::control_spec(0.0, 0.0, 0.0, 1.0, crate::airfield::TOWER[crate::airfield::TOWER_CAB][2], 0.0));
    out
}

// What stands in an open house besides its furniture (town.rs, add_open_house).
pub fn fit(h: &mut HouseWalk) {
    crate::barn::fit(h);
    crate::lodge::fit(h);
    crate::civicrooms::fit(h);
    crate::wharf::fit(h);
}

// And what of that is drawn, in the world's own frame round the lot. (A barn's bales and loft are not.)
pub fn inside(b: &mut Batch, pal: &Pal, s: &HouseSpec) {
    let fr = Frame { x: 0.0, y: 0.0, fx: s.fx, fy: s.fy };
    if crate::lodge::is(s.civic) {
        crate::lodge::inside(b, &fr, pal, s);
    }
    crate::wharf::inside(b, &fr, pal, s);
    crate::civicrooms::inside(b, &fr, pal, s);
}
