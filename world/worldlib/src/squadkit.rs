// squadkit - what Squad's four take along (docs/design/squad.md, "What they carry"): before they go, each one's bag opens in survival's own inventory window, with the truck's
// stores beside it. The window knows one bag, the player's: so whoever is being equipped lends theirs to the player (`swap`), and gets it back when the window shuts or the
// next one's turn comes. What is in the bags when they set out is what they fight with: the weapon in the hands, what is fitted to it, grenades, bandages, a helmet, a vest.

use survival::bag::{Bag, Cell, Stack, HANDS, HEAD, VEST};
use survival::fit::Fitted;
use survival::item::{self, ItemId};
use survival::squad as rules;
use survival::weapon;

use crate::clothes;
use crate::game::Game;
use crate::people::Outfit;
use crate::squad::{Phase, Squad, Unit};
use crate::survive::{Action, Survival};
use crate::survive_loot::Container;

// The truck's stores, beside what the four have on them.
const STORES: [(ItemId, u16); 20] = [
    (item::SCOPE, 1),
    (item::RED_DOT, 1),
    (item::RED_DOT, 1),
    (item::SUPPRESSOR, 1),
    (item::SUPPRESSOR, 1),
    (item::FOREGRIP, 1),
    (item::FOREGRIP, 1),
    (item::SHOTGUN, 1),
    (item::GARAND, 1),
    (item::PISTOL, 1),
    (item::AMMO_762, 30),
    (item::AMMO_556, 30),
    (item::AMMO_9, 60),
    (item::AMMO_308, 20),
    (item::SHELLS, 16),
    (item::GRENADE, 1),
    (item::GRENADE, 1),
    (item::BANDAGE, 3),
    (item::HELMET, 1),
    (item::VEST, 1),
];

// What each of the four has on, so that it goes with how they look (squad.rs, looks_of).
pub fn clothes_of(who: usize) -> &'static [ItemId] {
    match who {
        rules::BRICK => &[item::TEE, item::CARGO_PANTS, item::VEST, item::FIELD_PACK],
        rules::MAGPIE => &[item::HOODIE, item::JEANS, item::BANDANA, item::DAYPACK],
        rules::DEACON => &[item::JACKET, item::JEANS, item::BOONIE],
        rules::STITCH => &[item::JACKET, item::CARGO_PANTS, item::HIKING_PACK],
        _ => &[item::TEE, item::JEANS],
    }
}

// A bag as one of ours has it at first.
fn packed(who: usize) -> Bag {
    let f = rules::SQUAD[who];
    let mut b = Bag::empty();
    for c in clothes_of(who).iter() {
        let _ = b.add(*c, 1);
    }
    if let Some(g) = f.gun {
        let _ = b.add(g, 1);
        let _ = b.add(f.rounds.0, f.rounds.1);
    }
    for _ in 0..f.grenades {
        let _ = b.add(item::GRENADE, 1);
    }
    let _ = b.add(item::BANDAGE, f.bandages as u16);
    b
}

// What they took along the last time, and what they left in the truck.
pub struct Packed {
    pub bags: Vec<(Bag, Fitted)>,
    pub stores: Vec<Stack>,
}

impl Packed {
    pub fn new() -> Packed {
        Packed { bags: Vec::new(), stores: STORES.iter().map(|s| Stack { item: s.0, count: s.1 }).collect() }
    }
}

// A look with only that changed which the clothes changed since the beginning: a coat stays a coat until something else is put on.
fn dressed(first: &Outfit, who: usize, bag: &Bag) -> Outfit {
    let (was, now) = (clothes::worn(&packed(who).list, first), clothes::worn(&bag.list, first));
    let mut o = *first;
    if now.top != was.top {
        o.top = now.top;
    }
    if now.vest != was.vest {
        o.vest = now.vest;
    }
    if now.pants != was.pants {
        o.pants = now.pants;
    }
    if now.hat != was.hat {
        o.hat = now.hat;
    }
    if now.pack != was.pack {
        o.pack = now.pack;
    }
    o
}

// How much of a wound a helmet and a vest let through.
pub fn guard(bag: &Bag) -> f64 {
    let on = |place: u8, what: ItemId| bag.get(Cell::on(place)).map_or(false, |e| e.item == what);
    1.0 - if on(HEAD, item::HELMET) { 0.12 } else { 0.0 } - if on(VEST, item::VEST) { 0.18 } else { 0.0 }
}

fn takes(u: &mut Unit, first: &Outfit, bag: &Bag, fitted: &Fitted) -> u8 {
    let held = bag.hand().map_or(weapon::FISTS, |e| weapon::of_item(Some(e.item)));
    let gun = |w: u8| weapon::def(w).gun;
    // (whoever has nothing to shoot with in the hands takes the first gun there is)
    let w = if gun(held) { held } else { bag.list.iter().map(|e| weapon::of_item(Some(e.item))).find(|w| gun(*w)).unwrap_or(held) };
    u.weapon = w;
    u.parts = fitted.on(w);
    u.guard = guard(bag);
    u.grenades = bag.count(item::GRENADE).min(99) as u8;
    u.bandages = bag.count(item::BANDAGE).min(99) as u8;
    u.look = dressed(first, u.who, bag);
    w
}

impl Squad {
    // The four dressed and armed, as the last time or for the first.
    pub(crate) fn equip(&mut self, s: &mut Survival) {
        for i in 0..self.units.len() {
            if !self.units[i].ours || self.units[i].who >= rules::CAPTIVE {
                continue;
            }
            let who = self.units[i].who;
            let (bag, fitted) = match self.packed.bags.get(who) {
                Some(b) => (b.0.copy(), b.1),
                None => (packed(who), Fitted::new()),
            };
            self.units[i].fitted = fitted;
            if let Some(k) = s.npcs.at(self.units[i].id) {
                s.npcs.list[k].bag = bag;
            }
            self.arms(s, i);
        }
    }

    // What is in the bag of this one goes for the fight.
    fn arms(&mut self, s: &mut Survival, i: usize) {
        let k = match s.npcs.at(self.units[i].id) {
            Some(k) => k,
            None => return,
        };
        let n = &mut s.npcs.list[k];
        let u = &mut self.units[i];
        let (first, fitted) = (u.first, u.fitted);
        let w = takes(u, &first, &n.bag, &fitted);
        n.hands = crate::survive_npchands::Hands::new();
        n.hands.weapon = w;
        n.hands.loaded[w as usize] = weapon::def(w).magazine;
        n.wears = Some(u.look);
        u.loaded = weapon::def(w).magazine;
        u.spare = if weapon::def(w).gun { n.bag.count(weapon::def(w).ammo) } else { 0 };
    }

    // The window's bag and that of this one change places.
    fn swap(&mut self, s: &mut Survival, i: usize) {
        if let Some(k) = s.npcs.at(self.units[i].id) {
            std::mem::swap(&mut s.bag, &mut s.npcs.list[k].bag);
        }
        std::mem::swap(&mut s.fitted, &mut self.units[i].fitted);
        s.hand_from = None;
        s.selected = Cell::on(HANDS);
    }

    // The window opens on this one's bag; None: it shuts.
    pub(crate) fn opens(&mut self, s: &mut Survival, who: Option<usize>) {
        if self.kit == who {
            return;
        }
        if let Some(i) = self.kit.take() {
            self.swap(s, i);
            self.arms(s, i);
        }
        if let Some(i) = who {
            self.swap(s, i);
            self.kit = who;
        }
        s.bag_open = who.is_some();
    }

    // Once a frame before they go: what the player asks of the window goes on in survival; here is only whose it is.
    pub(crate) fn equips(&mut self, s: &mut Survival) {
        let want = self.wants.take();
        let i = match (want, self.kit) {
            (Some(w), _) => w,
            (None, Some(i)) => Some(i),
            (None, None) => None,
        };
        // the stores stay where they are while one hands the window to the next
        let stores = match s.loot.container.take() {
            Some(c) if self.kit.is_some() => c.items,
            _ => std::mem::replace(&mut self.packed.stores, Vec::new()),
        };
        self.opens(s, i);
        if let Some(i) = self.kit {
            s.loot.container = Some(Container { title: "The truck", items: stores });
            s.loot.source = None;
            if std::mem::replace(&mut self.grabs, false) {
                s.act(Action::TakeAll);
            }
            let u = &mut self.units[i];
            let (first, fitted) = (u.first, s.fitted);
            let _ = takes(u, &first, &s.bag, &fitted);
        } else {
            self.packed.stores = stores;
        }
    }

    // They set out: what they have with them is remembered for the next time.
    pub(crate) fn sets_out(&mut self, s: &mut Survival) {
        self.wants = Some(None);
        self.equips(s);
        self.packed.bags.clear();
        for who in 0..rules::CAPTIVE {
            let u = self.units.iter().find(|u| u.ours && u.who == who);
            let bag = u.and_then(|u| s.npcs.at(u.id)).map_or(packed(who), |k| s.npcs.list[k].bag.copy());
            self.packed.bags.push((bag, u.map_or(Fitted::new(), |u| u.fitted)));
        }
        s.loot.ground.clear();
    }
}

impl Game {
    // Which of the four is being equipped, for the window's figure.
    pub fn squad_kit(&self) -> Option<&Unit> {
        let q = self.squad.as_ref().filter(|q| q.phase == Phase::Brief)?;
        q.units.get(q.kit?)
    }
}
