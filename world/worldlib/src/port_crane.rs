// port_crane - the portal crane on the quay, 25 m high: four legs on rails that a lorry drives between, a deck on them, a machine house with
// its counterweight, a cab of glass and a lattice jib to the sea with a load that never came down. What is thick is drawn from afar too.

use fang::batch::MAT_PLAIN;
use crate::mats::{MAT_CONCRETE, MAT_GLASS, MAT_SIDING};

use crate::deck::LIFT;
use crate::port::Kit;

const A: [f64; 2] = [80.0, 420.0]; // the rails, along `a`
const O: [f64; 2] = [-270.0, 150.0]; // and the legs along them
const MID: [f64; 2] = [250.0, -60.0];
const LEG: f64 = 18.0; // half a leg
const DECK: f64 = 300.0; // the underside of the portal's deck over the quay
const HOUSE: f64 = 372.0; // the machine house's floor
const FOOT: [f64; 2] = [330.0, 420.0]; // the jib's heel: a, height
const TIP: [f64; 2] = [1150.0, 828.0];

pub fn add(k: &mut Kit) {
    // (all of it goes to the chunk its middle is in: it hangs together)
    if !k.has(MID[0], MID[1]) {
        return;
    }
    let z = k.at.z + LIFT;
    let pal = k.p.pal;
    let paint = k.hue(0xc99a2c, 0x9e8a5a); // a yellow that has gone to mustard and rust
    let rust = k.hue(0x8a4a2a, 0x80584a);
    let dark = pal.hex(0x34302d);
    let white = k.hue(0xb9b7ac, 0x9a978c);
    let near = !k.p.far;
    // (in the richer look the rain has drawn rust down all of it)
    k.worn(MAT_PLAIN, MAT_CONCRETE, z - 150.0);
    for i in 0..2 {
        for j in 0..2 {
            let (a, o) = (A[i], O[j]);
            // the bogie on its wheels, and the leg on the bogie
            if near {
                k.cuboid(a - 18.0, a + 18.0, o - 48.0, o + 48.0, z + 8.0, z + 38.0, dark);
                k.cuboid(a - 8.0, a + 8.0, o - 42.0, o + 42.0, z, z + 10.0, rust);
            }
            k.cuboid(a - LEG, a + LEG, o - LEG, o + LEG, if near { z + 38.0 } else { z }, z + DECK, paint);
            k.block(a - 20.0, a + 20.0, o - 48.0, o + 48.0, z, z + 40.0, false);
            k.block(a - LEG, a + LEG, o - LEG, o + LEG, z, z + DECK, false);
        }
    }
    // braces in the sides that nobody drives through, above a lorry's height
    for o in O {
        k.bar([A[0], o, z + 150.0], [A[1], o, z + DECK - 6.0], 10.0, paint);
        k.bar([A[1], o, z + 150.0], [A[0], o, z + DECK - 6.0], 10.0, rust);
        if near {
            k.cuboid(A[0], A[1], o - 9.0, o + 9.0, z + 142.0, z + 160.0, paint);
        }
    }
    k.block(A[0], A[1], O[0] - 9.0, O[0] + 9.0, z + 142.0, z + DECK, true);
    k.block(A[0], A[1], O[1] - 9.0, O[1] + 9.0, z + 142.0, z + DECK, true);
    // the deck: girders round, plates on them
    k.worn(MAT_PLAIN, MAT_CONCRETE, z + 160.0);
    for a in A {
        k.cuboid(a - 22.0, a + 22.0, O[0] - 40.0, O[1] + 40.0, z + DECK, z + DECK + 34.0, paint);
    }
    for o in O {
        k.cuboid(A[0] + 22.0, A[1] - 22.0, o - 20.0, o + 20.0, z + DECK + 1.0, z + DECK + 32.0, rust);
    }
    k.cuboid(A[0] - 30.0, A[1] + 30.0, O[0] - 48.0, O[1] + 48.0, z + DECK + 34.0, z + DECK + 40.0, dark);
    k.block(A[0] - 30.0, A[1] + 30.0, O[0] - 48.0, O[1] + 48.0, z + DECK, z + DECK + 40.0, true);
    // the slewing column and the machine house, its counterweight landward
    let (ma, mo) = (MID[0], MID[1]);
    k.cuboid(ma - 55.0, ma + 55.0, mo - 55.0, mo + 55.0, z + DECK + 40.0, z + HOUSE, dark);
    k.worn(MAT_SIDING, MAT_SIDING, z + 250.0);
    k.cuboid(ma - 130.0, ma + 70.0, mo - 75.0, mo + 75.0, z + HOUSE, z + HOUSE + 118.0, white);
    k.worn(MAT_PLAIN, MAT_CONCRETE, z + 250.0);
    k.cuboid(ma - 138.0, ma + 76.0, mo - 82.0, mo + 82.0, z + HOUSE + 118.0, z + HOUSE + 128.0, rust);
    k.cuboid(ma - 200.0, ma - 130.0, mo - 70.0, mo + 70.0, z + HOUSE, z + HOUSE + 76.0, dark);
    k.block(ma - 200.0, ma + 76.0, mo - 82.0, mo + 82.0, z + HOUSE, z + HOUSE + 128.0, true);
    // the cab, out beside the jib's heel, glazed on three sides
    k.cuboid(ma + 70.0, ma + 150.0, mo + 30.0, mo + 100.0, z + HOUSE + 6.0, z + HOUSE + 28.0, paint);
    k.mat(MAT_GLASS);
    let glass = pal.glass;
    k.cuboid(ma + 74.0, ma + 146.0, mo + 34.0, mo + 96.0, z + HOUSE + 28.0, z + HOUSE + 74.0, glass);
    k.mat(MAT_PLAIN);
    k.cuboid(ma + 66.0, ma + 156.0, mo + 26.0, mo + 104.0, z + HOUSE + 74.0, z + HOUSE + 86.0, white);
    if near {
        for o in [mo + 33.0, mo + 97.0] {
            for a in [ma + 74.0, ma + 110.0, ma + 146.0] {
                k.cuboid(a - 2.0, a + 2.0, o - 2.0, o + 2.0, z + HOUSE + 28.0, z + HOUSE + 74.0, paint);
            }
        }
    }
    // the mast over the house and the ties that hold the jib
    let top = [ma - 30.0, mo, z + 700.0];
    for o in [mo - 52.0, mo + 52.0] {
        k.bar([ma - 110.0, o, z + HOUSE + 120.0], [top[0], mo, top[2]], 12.0, paint);
        k.bar([ma + 40.0, o, z + HOUSE + 120.0], [top[0], mo, top[2]], 12.0, paint);
    }
    let end = [TIP[0] - 40.0, mo, z + TIP[1] - 4.0];
    // (thinner than the jib's upper chord, which the first one meets: their sides are upright in one plane)
    k.bar(top, end, 8.0, dark);
    k.bar(top, [ma - 190.0, mo, z + HOUSE + 74.0], 8.0, dark);
    // the jib: two chords below and one above, drawn together at the tip
    let at = |t: f64, side: f64, up: f64| {
        let w = 52.0 * (1.0 - t) + 14.0 * t;
        [FOOT[0] + (TIP[0] - FOOT[0]) * t, mo + side * w, z + FOOT[1] + (TIP[1] - FOOT[1]) * t + up * (26.0 + 40.0 * (1.0 - (2.0 * t - 1.0) * (2.0 * t - 1.0)))]
    };
    let steps = 7;
    for n in 0..steps {
        let (t0, t1) = (n as f64 / steps as f64, (n + 1) as f64 / steps as f64);
        for side in [-1.0, 1.0] {
            k.bar(at(t0, side, 0.0), at(t1, side, 0.0), 11.0, paint);
        }
        k.bar(at(t0, 0.0, 1.0), at(t1, 0.0, 1.0), 10.0, paint);
        if k.p.detail {
            for side in [-1.0, 1.0] {
                k.bar(at(t0, side, 0.0), at(t1, 0.0, 1.0), 4.0, rust);
                k.bar(at(t0, 0.0, 1.0), at(t0, side, 0.0), 4.0, paint);
            }
        }
    }
    k.cuboid(TIP[0] - 24.0, TIP[0] + 16.0, mo - 18.0, mo + 18.0, z + TIP[1] - 14.0, z + TIP[1] + 22.0, dark);
    // where the jib goes, aeroplanes do not
    for n in 1..6 {
        let t = n as f64 / 6.0;
        let c = at(t, 0.0, 0.5);
        k.block(c[0] - 66.0, c[0] + 66.0, mo - 36.0, mo + 36.0, c[2] - 46.0, c[2] + 46.0, true);
    }
    // the rope, the hook and the crate that never came down
    let hang = z + 190.0;
    if near {
        k.cuboid(TIP[0] - 2.0, TIP[0] + 2.0, mo - 2.0, mo + 2.0, hang + 110.0, z + TIP[1] - 14.0, dark);
        k.cuboid(TIP[0] - 8.0, TIP[0] + 8.0, mo - 5.0, mo + 5.0, hang + 96.0, hang + 116.0, rust);
        for a in [-34.0, 34.0] {
            for o in [-34.0, 34.0] {
                k.bar([TIP[0], mo, hang + 98.0], [TIP[0] + a, mo + o, hang + 62.0], 1.6, dark);
            }
        }
    }
    let wood = k.hue(0x8d714c, 0x8a8476);
    k.worn(MAT_PLAIN, MAT_SIDING, hang - 100.0);
    k.cuboid(TIP[0] - 40.0, TIP[0] + 40.0, mo - 40.0, mo + 40.0, hang, hang + 62.0, wood);
    k.block(TIP[0] - 40.0, TIP[0] + 40.0, mo - 40.0, mo + 40.0, hang, hang + 62.0, true);
    k.mat(MAT_PLAIN);
    if k.p.detail {
        for h in [hang + 6.0, hang + 50.0] {
            k.cuboid(TIP[0] - 41.0, TIP[0] + 41.0, mo - 41.0, mo + 41.0, h, h + 6.0, wood.scaled(0.7));
        }
        // the ladder up the leg nearest the office, and the number
        for n in 0..10 {
            let h = z + 52.0 + (n as f64) * 26.0;
            k.cuboid(A[0] - LEG - 7.0, A[0] - LEG - 4.0, O[1] - 11.0, O[1] + 11.0, h, h + 3.0, dark);
        }
        for o in [O[1] - 13.0, O[1] + 11.0] {
            k.cuboid(A[0] - LEG - 8.0, A[0] - LEG - 3.0, o, o + 2.0, z + 45.0, z + DECK, dark);
        }
        // КРАН 2 on the side of the machine house, toward the street
        k.text(ma - 30.0, mo + 76.0, z + HOUSE + 60.0, 0.0, 1.0, &[13, 19, 3, 16, 1, 37], 34.0, dark);
    }
}
