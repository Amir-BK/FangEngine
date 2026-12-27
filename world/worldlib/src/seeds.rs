// seeds - the worlds that the game has, by number and by name.

pub const SEEDS: [&str; 6] = ["dead-signal", "ashfall", "mirelands", "cinder-fork", "salt-flats", "greenwater"];

// The name of a world by World::seed_idx: a round of battle royale has an island of its own (royale.rs).
pub fn seed_name(idx: usize) -> &'static str {
    if idx < SEEDS.len() { SEEDS[idx] } else { "round" }
}

// The number of a seed of the game by its name.
pub fn seed_index(name: &str) -> Option<usize> {
    for i in 0..SEEDS.len() {
        if SEEDS[i] == name {
            return Some(i);
        }
    }
    None
}
