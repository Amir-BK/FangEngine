// landing - what stands at the ferry's two landings (worldgen::places::Quay, FERRY and FERRY_ISLE) besides their floors (deck.rs) and the terminals
// (wharf.rs).

use worldgen::places::Quay;

use crate::landmarks::Patch;

pub fn add(p: &mut Patch, q: &Quay) {
    if !p.near(q.at.x, q.at.y, 3000.0) {
        return;
    }
}
