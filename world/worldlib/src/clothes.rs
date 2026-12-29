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

// The outfit of who wears what `list` says, with the looks of `chosen`.
pub fn worn(list: &[Entry], chosen: &Outfit) -> Outfit {
    let mut o = *chosen;
    o.top = match at(list, TOP) {
        Some(item::JACKET) => people::TOP_JACKET,
        Some(item::HOODIE) => people::TOP_HOODIE,
        Some(_) => people::TOP_TEE,
        None => people::TOP_NONE,
    };
    o.vest = if at(list, VEST).is_some() { people::VEST_ON } else { people::VEST_NONE };
    o.pants = match at(list, LEGS) {
        Some(item::CARGO_PANTS) => people::PANTS_CARGO,
        Some(_) => {
            if chosen.pants == people::PANTS_CARGO || chosen.pants == people::PANTS_NONE {
                people::PANTS_JEANS
            } else {
                chosen.pants
            }
        }
        None => people::PANTS_NONE,
    };
    o.hat = match at(list, HEAD) {
        Some(item::CAP) => people::HAT_CAP,
        Some(item::BEANIE) => people::HAT_BEANIE,
        Some(item::BOONIE) => people::HAT_BOONIE,
        Some(item::HELMET) => people::HAT_HELMET,
        Some(item::BANDANA) => people::HAT_BANDANA,
        Some(item::SUNGLASSES) => people::HAT_SUNGLASSES,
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
