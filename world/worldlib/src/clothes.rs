// clothes - what the figure of single player wears is what is in the places on its body (docs/design/inventory.md). What was chosen in
// the launcher gives hair, skin and colours, and the pair of trousers that jeans are drawn as.

use survival::bag::{self, Entry, BACK, HEAD, LEGS, TOP, VEST};
use survival::item;

use crate::people::{self, Outfit};

fn at(list: &[Entry], place: u8) -> Option<item::ItemId> {
    match bag::index_in(list, bag::Cell::on(place)) {
        Some(i) => Some(list[i].item),
        None => None,
    }
}

// The outfit of who wears what `list` says, with the looks of `chosen`. There is no look without a top or trousers, and none of a vest
// over a top: a T-shirt, jeans and the vest look stand in.
pub fn worn(list: &[Entry], chosen: &Outfit) -> Outfit {
    let mut o = *chosen;
    o.top = match at(list, TOP) {
        Some(item::JACKET) => people::TOP_JACKET,
        Some(item::HOODIE) => people::TOP_HOODIE,
        _ => people::TOP_TEE,
    };
    if at(list, VEST).is_some() {
        o.top = people::TOP_VEST;
    }
    o.pants = match at(list, LEGS) {
        Some(item::CARGO_PANTS) => people::PANTS_CARGO,
        Some(_) => {
            if chosen.pants == people::PANTS_CARGO {
                people::PANTS_JEANS
            } else {
                chosen.pants
            }
        }
        None => people::PANTS_JEANS,
    };
    o.hat = match at(list, HEAD) {
        Some(item::CAP) => people::HAT_CAP,
        Some(item::BEANIE) => people::HAT_BEANIE,
        Some(item::BOONIE) => people::HAT_BOONIE,
        _ => people::HAT_NONE,
    };
    o.pack = match at(list, BACK) {
        Some(item::DAYPACK) => people::PACK_DAYPACK,
        Some(item::FIELD_PACK) => people::PACK_FIELD,
        Some(item::HIKING_PACK) => people::PACK_HIKING,
        Some(item::TACTICAL_PACK) => people::PACK_TACTICAL,
        _ => people::PACK_NONE,
    };
    o
}
