// tower - the radio tower on its hill (worldgen::places::Tower): the lattice, its lamp, and what stands in its yard. The hall beside it is a lot
// (wharf.rs, TRANSMITTER).

use worldgen::places::Tower;

use crate::landmarks::Patch;

pub fn add(p: &mut Patch, t: &Tower) {
    if !p.near(t.at.x, t.at.y, 1700.0) {
        return;
    }
}
