// statuepark - the way up to the sword memorial (worldgen::places::Park): the gate, the avenue, the water, the ruined walls and the hall of the flame,
// on five terraces, and the stairs between them. The statue is memorial.rs's.

use worldgen::places::Park;

use crate::landmarks::Patch;

pub fn add(p: &mut Patch, park: &Park) {
    let (x, y) = park.at.at((park.terraces[0].a0 + park.terraces[4].a1) * 0.5, 0.0);
    if !p.near(x, y, 4800.0) {
        return;
    }
}
