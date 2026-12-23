// survive_notes - what people left behind: now and then a searched drawer in a house has a note in it, two lines that the screen shows
// for a while. Some tell what happened here, some how to stay alive. No note comes twice before all have been found. Ours, not
// ZombieGame's.

use crate::survive::{EventKind, Survival};

const SHOWN: f64 = 9.0; // seconds
const FIRST: u32 = 1; // the first drawer has one,
const EVERY: u32 = 2; // and then every second

const NOTES: [(&str, &str); 16] = [
    ("Marta, we could not wait. The bridge is closed.", "Bar the door and stay upstairs. - Dad"),
    ("They do not see well. They HEAR.", "Walk softly, and keep the light off."),
    ("Day 3. Grandmother is in the back room.", "She has stopped knocking."),
    ("The militia left their guns when they ran.", "If you dare: the station, every cupboard."),
    ("Shopping: milk, candles, batteries.", "All crossed out. Under it: BANDAGES."),
    ("Nobody is coming with the crates to help us.", "They only want to know if we still open them."),
    ("One came up the stairs last night.", "I count them now. There are eleven steps."),
    ("If you are bitten, tear up a shirt and bind it.", "It worked for Pavel. For two days."),
    ("To whoever takes my car: she pulls to the left.", "Do not stop for anybody."),
    ("Push them. They fall like drunks.", "Then run. Do not stay to look."),
    ("I hear Anna calling from the garden.", "Anna died on Tuesday."),
    ("They came all at once, from the river side.", "We thought it was singing."),
    ("Dear teacher, Misha cannot come to school.", "His father says there is no school."),
    ("The fast ones are the young ones.", "God forgive me, I knew his name."),
    ("Barred both doors. Forgot the cellar.", ""),
    ("If the house is quiet, ask yourself why.", ""),
];

impl Survival {
    // A search that has just ended may have turned up a note.
    pub fn note_step(&mut self, dt: f64) {
        self.note_left = (self.note_left - dt).max(0.0);
        let done = self.events.iter().any(|e| e.kind == EventKind::SearchDone);
        if !done || !self.player.indoors || !self.searched_furniture() {
            return;
        }
        self.drawers += 1;
        if self.drawers < FIRST || (self.drawers - FIRST) % EVERY != 0 {
            return;
        }
        // a walk through all of them, from another one in every life
        let n = NOTES.len() as u32;
        let k = (self.drawers - FIRST) / EVERY;
        self.note = 1 + (self.seed.wrapping_mul(2654435761) % n + k * 5) % n;
        self.note_left = SHOWN;
    }

    pub fn note_text(&self) -> (&'static str, &'static str) {
        if self.note == 0 {
            return ("", "");
        }
        NOTES[((self.note - 1) as usize) % NOTES.len()]
    }
}
