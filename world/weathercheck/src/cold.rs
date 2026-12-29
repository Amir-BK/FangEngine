// When breath is to be seen (worldlib's Skies::chill, Motion::exhale): in snow, while snow lies and on the white summits, not in mild weather; and that it
// comes with the chest: a part of the time, quicker after a sprint, none from the dead or while the breath is held.

use worldgen::colour::snow_of;
use worldgen::hash::Seed;
use worldlib::character::Character;
use worldlib::skies::Skies;

use crate::{Tally, NAMES};

// Breaths out in a minute, and the share of the time something comes.
fn minute(ch: &mut Character) -> (u32, f32) {
    let (mut breaths, mut some, mut was) = (0u32, 0u32, false);
    for _ in 0..3600 {
        ch.animate(1.0 / 60.0);
        let out = ch.exhale().is_some();
        if out && !was {
            breaths += 1;
        }
        some += out as u32;
        was = out;
    }
    (breaths, some as f32 / 3600.0)
}

pub fn check(tal: &mut Tally) {
    let seed = Seed::new(NAMES[0]);
    let low = |word: &str| Skies::start(&seed, word).map_or(-1.0, |s| s.chill(300.0));
    let mild = [low("clear"), low("windy"), low("rain"), low("storm")];
    let cold = [low("snow"), low("blizzard")];
    tal.check("cold in snow only", mild.iter().all(|c| *c == 0.0) && cold.iter().all(|c| *c > 0.99), &format!("{:?} in mild weather, {:?} in snow and blizzard", mild, cold));

    // the snow stops: it stays cold as long as some lies, and no longer
    let mut s = Skies::new(&seed);
    s.set("blizzard");
    for _ in 0..900 {
        s.step(1.0, 0.0, 0.0);
    }
    s.set("clear");
    for _ in 0..30 {
        s.step(1.0, 0.0, 0.0);
    }
    let soon = s.chill(300.0);
    let mut after = 30;
    while s.chill(300.0) > 0.0 && after < 20000 {
        s.step(1.0, 0.0, 0.0);
        after += 1;
    }
    tal.check("cold while snow lies", soon > 0.5 && after < 20000 && s.cover < 0.01, &format!("{:.2} half a minute after it stopped, mild again after {} s", soon, after));

    let s = Skies::new(&seed);
    let line = snow_of(&seed).line;
    tal.check("cold on white summits", s.chill(line) == 1.0 && s.chill(line * 0.5) == 0.0, &format!("from {:.0} units up in clear weather", line));

    let mut ch = Character::new();
    ch.motion.survival = true;
    let calm = minute(&mut ch);
    ch.speed = 300.0;
    minute(&mut ch);
    let spent = minute(&mut ch);
    ch.motion.hush = 1.0;
    let held = minute(&mut ch);
    ch.motion.hush = 0.0;
    ch.motion.dead = true;
    let dead = minute(&mut ch);
    let ok = calm.0 >= 15 && calm.0 <= 18 && spent.0 >= 43 && spent.0 <= 47 && calm.1 > 0.4 && calm.1 < 0.55 && held.0 == 0 && dead.0 == 0;
    tal.check("breath comes with the chest", ok, &format!("{} a minute at rest ({:.0} % of the time), {} after a sprint, {} held, {} dead", calm.0, calm.1 * 100.0, spent.0, held.0, dead.0));
}
