// port - what stands at the port (worldgen::places::Quay, PORT) besides its floors (deck.rs) and its houses (wharf.rs).

use worldgen::places::Quay;

use crate::landmarks::Patch;

pub fn add(p: &mut Patch, q: &Quay) {
    if !p.near(q.at.x, q.at.y, 5000.0) {
        return;
    }
}
