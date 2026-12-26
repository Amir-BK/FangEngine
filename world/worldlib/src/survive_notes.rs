// survive_notes - what people left behind: now and then a cupboard or drawer in a house has a note in it when it is first opened, two lines that the
// screen shows for a while, with what it was in. Some tell what happened here, some how to stay alive. No note comes twice before all have been found. Every other one
// is the next part of one story, which goes on from life to life; with its sixth part one finds what it speaks of.

use survival::bag::Stack;
use survival::item;

use crate::shelves::piece_word;
use crate::survive::Survival;
use crate::world::World;

const SHOWN: f64 = 6.0; // seconds
const EVERY: u32 = 4; // one drawer in so many has one, the second first
const STORY: u32 = 100; // the notes from this number on are the story
const GIVES: u32 = 6; // the part with which one finds the gun
// the one in the transmitter hall beside the radio tower, the first drawer opened there; it is none of the others
const HALL_NOTE: u32 = 200;
const AT_THE_SWITCH: (&str, &str) = ("The switch in the hall wakes all of them.", "It also wakes whoever is left. - the night shift");

const MISHA: [(&str, &str); 8] = [
    ("Dear teacher, Misha cannot come to school.", "His father says there is no school."),
    ("Misha, stay in your room until I am back.", "Do not open. Not even if it is my voice. - Papa"),
    ("Papa, you were at the door, but I did not open.", "You knocked until it was light. - Misha"),
    ("The boy next door writes letters to his father.", "I push bread under his door. He says thank you."),
    ("Papa, the lady does not bring bread any more.", "She knocks too, now. - Misha"),
    ("I am going to look for you, Papa.", "Your gun is too heavy for me. It is here. - Misha"),
    ("A boy walks among them. They do not touch him.", "He looks every one of them in the face."),
    ("I found you, Papa. You are slow now.", "I hold your hand so you do not get lost. - Misha"),
];

const NOTES: [(&str, &str); 19] = [
    ("Marta, we could not wait. The bridge is closed.", "Bar the door and stay upstairs. - Dad"),
    ("They do not see well. They HEAR.", "Walk softly, and keep the light off."),
    ("Day 3. Grandmother is in the back room.", "She has stopped knocking."),
    ("The militia left their guns when they ran.", "If you dare: the station, every cupboard."),
    ("Shopping: milk, candles, batteries.", "All crossed out. Under it: BANDAGES."),
    ("Nobody is coming with the crates to help us.", "They only want to know if we still open them."),
    ("One came up the stairs last night.", "I count them now. There are fourteen steps."),
    ("If you are bitten, tear up a shirt and bind it.", "It worked for Pavel. For two days."),
    ("To whoever takes my car: she pulls to the left.", "Do not stop for anybody."),
    ("Push them. They fall like drunks.", "Then run. Do not stay to look."),
    ("I hear Anna calling from the garden.", "Anna died on Tuesday."),
    ("They came all at once, from the river side.", "We thought it was singing."),
    ("One shot brings one of them.", "Two shots bring the street."),
    ("The fast ones are the young ones.", "God forgive me, I knew his name."),
    ("Barred both doors. Forgot the cellar.", ""),
    ("If the house is quiet, ask yourself why.", ""),
    ("It stands at the end of the street. Red eyes.", "It only comes when I look away."),
    ("They took the stairs, so I took the window.", "My ankle will heal. Better than Petya."),
    ("I sat in the wardrobe and held my breath.", "It walked past. It smelt of the river."),
];

const LINGERS: f64 = 1.5; // seconds a note stays when the window has been shut

impl Survival {
    // A piece of furniture that has just been opened for the first time may have a note in it.
    pub fn note_step(&mut self, world: &World, dt: f64) {
        self.note_left = (self.note_left - dt).max(0.0);
        // who shuts the window has read it
        if self.ui_open() {
            self.note_read = self.note_left > 0.0;
        } else if self.note_read {
            self.note_read = false;
            self.note_left = self.note_left.min(LINGERS);
        }
        let opened = self.drawer_new;
        self.drawer_new = false;
        if !opened || !self.player.indoors {
            return;
        }
        self.find_note(world);
    }

    // The next drawer is searched.
    pub fn find_note(&mut self, world: &World) {
        // (it is about the switch, which is dead in some modes)
        if self.signal.in_hall && self.mode.beacon && !self.signal.note_found {
            self.signal.note_found = true;
            self.note = HALL_NOTE;
            self.note_left = SHOWN;
            return;
        }
        self.drawers += 1;
        if self.drawers % EVERY != 2 {
            return;
        }
        self.note_left = SHOWN;
        let told = self.drawers / EVERY + 1; // this is so many-th note of this life
        if told % 2 == 1 && (self.story as usize) < MISHA.len() {
            self.story += 1;
            self.note = STORY + self.story;
            if self.story == GIVES {
                let (x, y, z) = (self.player.x, self.player.y, self.player.z);
                let z = world.stand(x, y, z);
                self.drop_stack(Stack { item: item::SHOTGUN, count: 1 }, x + 12.0, y, z);
                self.not_empty(item::SHOTGUN);
                self.drop_stack(Stack { item: item::SHELLS, count: 12 }, x - 12.0, y, z);
            }
            return;
        }
        // a walk through all of them, from another one in every life
        let n = NOTES.len() as u32;
        let k = told / 2;
        self.note = 1 + (self.seed.wrapping_mul(2654435761) % n + k * 5) % n;
    }

    // Where the note was, for the line over it.
    pub fn note_place(&self) -> String {
        format!("a note in the {}", piece_word(self.drawer_kind))
    }

    pub fn note_text(&self) -> (&'static str, &'static str) {
        if self.note == 0 {
            return ("", "");
        }
        if self.note == HALL_NOTE {
            return AT_THE_SWITCH;
        }
        if self.note > STORY {
            return MISHA[((self.note - STORY - 1) as usize) % MISHA.len()];
        }
        NOTES[((self.note - 1) as usize) % NOTES.len()]
    }
}
