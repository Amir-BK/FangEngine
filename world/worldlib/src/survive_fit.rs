// survive_fit - what is fitted to the guns in the game (docs/design/arms.md, "What is fitted"); the rules are survival::fit's. Owner: the fight
// slice.

use survival::fit::{self, Tuned};

use crate::survive::Survival;

impl Survival {
    // The gun in the hands (or any other kind) as it is now.
    pub fn tuned(&self, w: u8) -> Tuned {
        fit::plain(w)
    }
}
