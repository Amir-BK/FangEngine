// survival - the rules of the survival game (docs/design/survival.md, inventory.md): items, the bag, needs, weapons, zombie kinds, senses, loot
// tables and the night, as pure functions and small structs of plain values. No world, no drawing, no clock, no hidden random
// numbers: whatever a rule needs is passed in. The glue that asks the world and owns the state is worldlib's survive*.rs.
// Lengths are the game units of ZombieGame and of the world (the figure is 60 tall), times are seconds.

pub mod bag;
pub mod ballistics;
pub mod plough;
pub mod blast;
pub mod blaze;
pub mod breaking;
pub mod building;
pub mod collapse;
pub mod craft;
pub mod crash;
pub mod door;
pub mod fauna;
pub mod fit;
pub mod foe;
pub mod framing;
pub mod item;
pub mod loot;
pub mod mode;
pub mod needs;
pub mod night;
pub mod npc;
pub mod npcaim;
pub mod npcio;
pub mod npcmind;
pub mod airlift; // the rules of Airlift
pub mod royale;
pub mod rush;
pub mod senses;
pub mod siege;
pub mod signal;
pub mod squad;
pub mod camp;
pub mod structure;
pub mod timber;
pub mod weapon;
