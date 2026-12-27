// siege - a crowd that knows where somebody is and cannot get at them (docs/design/destruction.md, "Sieges"): the ways into a house, what each costs
// one of them, how hard they press, what a wall bears of them, and how long one keeps to the way it has chosen. Ours, not ZombieGame's. Pure: which
// ways a house has, and who is at them, is worldlib's survive_foes.rs.
//
// And the course of a siege, in arcade: they gather, try the doors and windows, assault in waves with lulls between, and it ends (Course, at the
// end; who takes part and where they go is worldlib's survive_course.rs).

use crate::breaking;

// The ways in.
pub const NONE: u8 = 0;
pub const DOOR: u8 = 1;
pub const WINDOW: u8 = 2;
pub const HOLE: u8 = 3; // broken through a wall, one that is walked through
pub const WALL: u8 = 4; // a length of wall that is whole

// How many have room to strike at one: the front row.
pub fn room(way: u8) -> u32 {
    if way == DOOR {
        3
    } else if way == HOLE {
        2
    } else if way == WALL {
        4
    } else {
        1
    }
}

pub const BEAT: f64 = 100.0; // the way that each blow is worth that a way in still bears,
pub const CLIMB: f64 = 700.0; // that the climb through a window is: about what a walker walks meanwhile,
pub const WAITS: f64 = 400.0; // that each is who waits there behind the front row,
pub const WITHIN: f64 = 1.0; // and each in it: of two that are alike the emptier one is taken

// What a way in costs one that is not there yet, as so many units of way: `walk` is the way there and on to whom it is after, `blows` what it still
// bears, `there` how many have chosen it.
pub fn price(walk: f64, blows: f64, way: u8, there: u32) -> f64 {
    let row = room(way);
    let climb = if way == WINDOW { CLIMB } else { 0.0 };
    walk + BEAT * blows + climb + WAITS * (there.saturating_sub(row) as f64) + WITHIN * (there.min(row) as f64)
}

pub const PRESS: f64 = 0.15; // so much harder fall the blows on a place for each who pushes from behind the front row,
pub const PRESS_MOST: f64 = 2.0; // up to so much

pub fn press(behind: u32) -> f64 {
    (1.0 + PRESS * (behind as f64)).min(PRESS_MOST)
}

// What a piece of wall, or a length of fence or hedge, bears, in the blows of a walker; None: none of them gets through it.
pub fn wall_bears(stuff: u8, brute: bool) -> Option<f64> {
    if stuff == breaking::PLANKS || stuff == breaking::LEAVES {
        Some(4.0)
    } else if stuff == breaking::MESH {
        Some(8.0)
    } else if stuff == breaking::PARTITION {
        Some(12.0)
    } else if stuff == breaking::SIDING {
        Some(24.0)
    } else if stuff == breaking::RENDER {
        Some(36.0)
    } else if stuff == breaking::BRICK && brute {
        Some(72.0)
    } else {
        None
    }
}

pub const LENGTH: f64 = 80.0; // of wall that the front row has room at,
pub const LENGTHS: usize = 4; // and how many of them, the nearest, one thinks of

pub const NEAR: f64 = 110.0; // from the outer face of a way in: who is this near is at it,
pub const HELD: f64 = 6.0; // seconds without coming nearer after which one chooses again,
pub const NEARER: f64 = 6.0; // having to come so much nearer for it to count
pub const PATIENCE: f64 = 8.0; // seconds behind a front row after which one that is not needed chooses once more:
pub const NEEDED: u32 = 6; // so many behind it make nearly all the press

pub const CALL_FAR: f64 = 667.0; // where a way gives, those at the house who are this near (20 m)
pub const CALL_FOR: f64 = 20.0; // go to it, for so many seconds
pub const HOLLER: f64 = 600.0; // and one that beats on something is heard so far off by those with nothing better to do,
pub const HOLLER_EVERY: f64 = 10.0; // every so many seconds

// The way one has chosen into a house, and how it is getting on. The house is named by its lot, and the way by the face of the house it is in and
// where along it: the house is made again whenever a piece of it breaks, so no number of a door or a window would hold.
#[derive(Clone, Copy)]
pub struct Place {
    pub way: u8, // NONE: it has chosen none
    pub lot_x: f64,
    pub lot_y: f64,
    pub side: u8,
    pub at: f64,
    pub best: f64,    // the least way it has had to go to it,
    pub idle: f64,    // the seconds since it last came nearer,
    pub waited: f64,  // and those it has stood behind a full front row
    pub again: bool,  // it has chosen once more for that
    pub holler: f64,  // the seconds to its next call
}

impl Place {
    pub fn none() -> Place {
        Place { way: NONE, lot_x: 0.0, lot_y: 0.0, side: 0, at: 0.0, best: 0.0, idle: 0.0, waited: 0.0, again: false, holler: 0.0 }
    }

    // Is it the same way into the same house?
    pub fn same(&self, o: &Place) -> bool {
        self.way == o.way && self.same_house(o.lot_x, o.lot_y) && self.side == o.side && (self.at - o.at).abs() < 8.0
    }

    pub fn same_house(&self, lot_x: f64, lot_y: f64) -> bool {
        (self.lot_x - lot_x).abs() < 0.5 && (self.lot_y - lot_y).abs() < 0.5
    }

    // It has `to_go` to its place: has it come nearer lately? Seconds `dt` since it was last asked.
    pub fn held_up(&mut self, to_go: f64, dt: f64) -> bool {
        if to_go < self.best - NEARER {
            self.best = to_go;
            self.idle = 0.0;
        } else {
            self.idle += dt;
        }
        self.idle >= HELD
    }
}

// ---- the course of a siege -------------------------------------------------------------------------------------------------

pub const LEAST: usize = 6; // a horde or a pulse of the night's pack of fewer brings none

// The phases.
pub const GATHERING: u8 = 0; // they come up and stand round the house
pub const TESTING: u8 = 1; // one after another goes to try a door or a window
pub const ASSAULT: u8 = 2;
pub const LULL: u8 = 3; // they fall back to where they gathered

pub const GATHER_MOST: f64 = 90.0; // seconds that they wait for one another at the most
pub const GATHER_FROM: f64 = 330.0; // where they stand meanwhile: so far off the house's walls,
pub const GATHER_TO: f64 = 660.0; // up to this far
pub const SEEN_NEAR: f64 = 400.0; // who is seen from this near is waited for no longer
pub const TEST_FOR: f64 = 30.0;
pub const TRY_GAP: f64 = 6.0; // seconds between two who go up to try, or up to TRY_SPREAD more
pub const TRY_SPREAD: f64 = 2.0;
pub const TRY_FOR: f64 = 5.0; // one beats on its place for so long,
pub const TRY_MOST: f64 = 20.0; // and gives it up if it has not got to beat on it after this,
pub const NEARLY: f64 = 3.0; // and stays with it if it bears no more than so many blows
pub const LULL_FOR: f64 = 45.0;
pub const WAVES: u32 = 3;
pub const WAVE_TENTHS: u32 = 4; // an assault is over when so many tenths of those who began it are down,
pub const BROKEN_TENTHS: u32 = 7; // and the siege when so many of all who came are
pub const AWAY_MOST: f64 = 60.0; // who has been out of the house longer, and is hunted, has left it behind,
pub const LOST_AFTER: f64 = 90.0; // and nobody keeps at a house from which he slipped away unseen this long ago
pub const BRUTE_NIGHT: u32 = 3; // from this night on a brute is with an assault

// How many ways into the house an assault goes for, with so many up.
pub fn places(up: usize) -> usize {
    (up / 4).max(2).min(4)
}

// How it ends.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    Spent,  // the third assault has been beaten off
    Broken, // nearly all of them are down
    Dawn,
    Lost,   // the one they are after has slipped away
    Left,   // he has left the house, and they are after him
}

#[derive(Clone, Copy, PartialEq)]
pub enum Turn {
    Testing,
    Assault,
    Lull,
    Over(End),
}

// What the course is told each step.
#[derive(Clone, Copy)]
pub struct Seen {
    pub home: bool,    // the one they are after is in the house
    pub noticed: bool, // one of them sees or hears him
    pub loud: bool,    // a shot, a blast, or he is seen from near
    pub there: bool,   // all have come to where they gather
    pub came: u32,     // who has been part of it,
    pub down: u32,     // and of those have fallen
    pub began: u32,    // who was up when the assault that is on began,
    pub fallen: u32,   // and of those have fallen
    pub dawn: bool,
}

#[derive(Clone, Copy)]
pub struct Course {
    pub phase: u8,
    pub t: f64,         // seconds in this phase
    pub waves: u32,     // assaults that have begun
    pub away: f64,      // seconds he has been out of the house,
    pub unseen: f64,    // and of them since anybody saw or heard him,
    pub followed: bool, // and whether anybody has: then they are after him, and the course stands still
}

impl Course {
    pub fn new() -> Course {
        Course { phase: GATHERING, t: 0.0, waves: 0, away: 0.0, unseen: 0.0, followed: false }
    }

    // How long the lull still lasts.
    pub fn left(&self) -> f64 {
        if self.phase == LULL {
            (LULL_FOR - self.t).max(0.0)
        } else {
            0.0
        }
    }

    pub fn step(&mut self, dt: f64, seen: &Seen) -> Option<Turn> {
        if seen.dawn {
            return Some(Turn::Over(End::Dawn));
        }
        if seen.came > 0 && seen.down * 10 >= seen.came * BROKEN_TENTHS {
            return Some(Turn::Over(End::Broken));
        }
        if seen.home {
            self.away = 0.0;
            self.unseen = 0.0;
            self.followed = false;
        } else {
            self.away += dt;
            if seen.noticed {
                self.unseen = 0.0;
                self.followed = true;
            } else {
                self.unseen += dt;
            }
            if self.unseen >= LOST_AFTER {
                return Some(Turn::Over(End::Lost));
            }
            if self.followed {
                return if self.away > AWAY_MOST { Some(Turn::Over(End::Left)) } else { None };
            }
        }
        self.t += dt;
        let next = if self.phase == GATHERING {
            if seen.loud || seen.there || self.t >= GATHER_MOST { Some(Turn::Testing) } else { None }
        } else if self.phase == TESTING {
            if self.t >= TEST_FOR { Some(Turn::Assault) } else { None }
        } else if self.phase == LULL {
            if self.t >= LULL_FOR { Some(Turn::Assault) } else { None }
        } else if seen.fallen * 10 >= seen.began * WAVE_TENTHS {
            Some(if self.waves >= WAVES { Turn::Over(End::Spent) } else { Turn::Lull })
        } else {
            None
        };
        if let Some(turn) = next {
            self.t = 0.0;
            if turn == Turn::Testing {
                self.phase = TESTING;
            } else if turn == Turn::Assault {
                self.phase = ASSAULT;
                self.waves += 1;
            } else if turn == Turn::Lull {
                self.phase = LULL;
            }
        }
        next
    }
}
