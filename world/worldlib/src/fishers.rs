// fishers - what stands at the fishermen's place (worldgen::places::Quay, FISHERS) besides its jetties (deck.rs) and its sheds (wharf.rs).

use worldgen::places::Quay;

use crate::landmarks::Patch;

pub fn add(p: &mut Patch, q: &Quay) {
    if !p.near(q.at.x, q.at.y, 3000.0) {
        return;
    }
}
