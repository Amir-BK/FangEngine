// What has been worked out about some worlds, for a program that makes many of them: the check programs start a game afresh for nearly
// every case, always on the same few islands, and an island's rivers and roads take seconds, its airfields half of one. A cache with a
// share in it (Cache::share) looks here first. All of it follows from the seed with its switches and from the town, and that is what it
// is found by; so a world is the same with it or without. The game has none.

use std::sync::{Arc, Mutex};

use crate::airfield::Airfield;
use crate::hash::Seed;
use crate::islerivers::IsleRivers;
use crate::isleroads::IsleRoads;
use crate::roads::Town;
use crate::signs::Signs;

const ISLES: usize = 6; // the oldest goes for another: each takes some megabytes

struct Isle {
    seed: Seed,
    organic: bool,
    air: bool,
    rivers: IsleRivers,
    roads: Option<(IsleRoads, Signs)>,
}

struct Fields {
    seed: Seed,
    organic: bool,
    of: Vec<(Town, Airfield)>,
}

pub struct Known {
    isles: Vec<Isle>,
    fields: Vec<Fields>,
}

pub type Share = Arc<Mutex<Known>>;

pub fn share() -> Share {
    Arc::new(Mutex::new(Known { isles: Vec::new(), fields: Vec::new() }))
}

impl Known {
    fn isle(&self, seed: &Seed, organic: bool, air: bool) -> Option<usize> {
        self.isles.iter().position(|i| i.seed == *seed && i.organic == organic && i.air == air)
    }

    pub fn rivers(&self, seed: &Seed, organic: bool, air: bool) -> Option<IsleRivers> {
        self.isle(seed, organic, air).map(|i| self.isles[i].rivers.clone())
    }

    pub fn keep_rivers(&mut self, seed: &Seed, organic: bool, air: bool, r: &IsleRivers) {
        if self.isle(seed, organic, air).is_none() {
            if self.isles.len() == ISLES {
                self.isles.remove(0);
            }
            self.isles.push(Isle { seed: *seed, organic: organic, air: air, rivers: r.clone(), roads: None });
        }
    }

    pub fn roads(&self, seed: &Seed, organic: bool, air: bool) -> Option<(IsleRoads, Signs)> {
        self.isle(seed, organic, air).and_then(|i| self.isles[i].roads.clone())
    }

    pub fn keep_roads(&mut self, seed: &Seed, organic: bool, air: bool, r: &IsleRoads, s: &Signs) {
        if let Some(i) = self.isle(seed, organic, air) {
            if self.isles[i].roads.is_none() {
                self.isles[i].roads = Some((r.clone(), s.clone()));
            }
        }
    }

    pub fn field(&self, seed: &Seed, organic: bool, t: &Town) -> Option<Airfield> {
        let f = self.fields.iter().find(|f| f.seed == *seed && f.organic == organic)?;
        f.of.iter().find(|e| e.0 == *t).map(|e| e.1)
    }

    pub fn keep_field(&mut self, seed: &Seed, organic: bool, t: &Town, a: &Airfield) {
        match self.fields.iter().position(|f| f.seed == *seed && f.organic == organic) {
            Some(i) => self.fields[i].of.push((*t, *a)),
            None => self.fields.push(Fields { seed: *seed, organic: organic, of: vec![(*t, *a)] }),
        }
    }
}
