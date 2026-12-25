// director - checks survive_director.rs (when it has been quiet, a band comes) and the cry of a zombie that has noticed the player.

use survival::foe;
use survival::senses::Mind;
use worldlib::game::Game;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check, DT};

struct Came {
    after: f32,    // seconds until the band was there; below 0: none came
    count: usize,  // by the event
    near: f64,     // the nearest of them to the player then
    in_view: bool, // the game's own test said so, asked again for each
}

// Nobody but what the director brings: the residents are taken out in every step.
fn wait(g: &mut Game, seconds: f32) -> Came {
    let mut came = Came { after: -1.0, count: 0, near: 1.0e9, in_view: false };
    for f in 0..((seconds / DT) as usize) {
        survival_mut(g).foes.list.retain(|z| !z.resident);
        frame(g, &input(0, 0));
        if seen(g, EventKind::Band) == 0 {
            continue;
        }
        came.after = (f as f32) * DT;
        let eye = [g.cam.x, g.cam.y, g.cam.alt];
        let mut scratch = Vec::new();
        for z in &survival(g).foes.list {
            if z.resident {
                continue;
            }
            came.count += 1;
            let (dx, dy) = (z.x - g.ch.x, z.y - g.ch.y);
            came.near = came.near.min((dx * dx + dy * dy).sqrt());
            let ahead = -dx * (fang::math::sin(g.cam.yaw) as f64) - dy * (fang::math::cos(g.cam.yaw) as f64);
            if ahead > 0.75 * (dx * dx + dy * dy).sqrt() && g.world.sight_blocked(eye, [z.x, z.y, z.z + 45.0], &mut scratch).is_none() {
                came.in_view = true;
            }
        }
        return came;
    }
    came
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    let quiet = wait(&mut g, 40.0);
    c.line(quiet.after < 0.0, "with the director off nobody comes for being quiet");

    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).drops.wait = 1.0e9; // no supply crate and its guards
    survival_mut(&mut g).director.opened = true;
    survival_mut(&mut g).stalk.wait = 1.0e9; // nor the one that follows (thrill.rs), which would bite who stands still here
    let first = wait(&mut g, 40.0);
    println!("      the first band: {} after {:.1} s, {} away", first.count, first.after, first.near as u32);
    c.line(first.after > 13.0 && first.after < 25.0 && first.count == 1, "after a quarter of a minute of calm one walker comes");
    c.line(first.near > 700.0 && !first.in_view, "from far off and not before your eyes");

    // while somebody is after the player nothing is added
    let mut more = 0;
    for _f in 0..600 {
        survival_mut(&mut g).foes.list.retain(|z| !z.resident);
        for z in survival_mut(&mut g).foes.list.iter_mut() {
            z.mind = Mind::Hunt;
            z.hunt = 10.0;
            z.speed = 0.0;
        }
        frame(&mut g, &input(0, 0));
        more += seen(&g, EventKind::Band);
    }
    c.line(more == 0 && survival(&g).director.calm == 0.0, "no other while it hunts");

    // it is gone: the next is a real band, and later ones are larger but bounded
    survival_mut(&mut g).foes.list.clear();
    let second = wait(&mut g, 80.0);
    println!("      the second: {} after {:.1} s", second.count, second.after);
    c.line(second.after > 20.0 && second.count >= 2, "the next band is of two or more, and not at once");
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).director.bands = 40;
    let late = wait(&mut g, 80.0);
    println!("      a late one: {} after {:.1} s", late.count, late.after);
    c.line(late.after > 0.0 && late.count >= 4 && late.count <= 7, "a late one is of up to seven");

    // a driver gets a crowd, farther off and out of sight, on the side the camera looks to
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).drops.wait = 1.0e9;
    let (x, y) = (g.ch.x, g.ch.y);
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, x, y, 0.0, 0, 0);
    }
    let crowd = wait(&mut g, 40.0);
    let mut before = 0;
    for z in &survival(&g).foes.list {
        let (dx, dy) = (z.x - g.ch.x, z.y - g.ch.y);
        let ahead = -dx * (fang::math::sin(g.cam.yaw) as f64) - dy * (fang::math::cos(g.cam.yaw) as f64);
        before += if !z.resident && ahead > 0.0 { 1 } else { 0 };
    }
    println!("      a driver's: {} after {:.1} s, {} away, {} of them ahead, in view {}", crowd.count, crowd.after, crowd.near as u32, before, crowd.in_view);
    c.line(crowd.after > 0.0 && crowd.count >= 5 && crowd.near > 900.0 && !crowd.in_view && before * 2 > crowd.count, "a driver meets a crowd that comes from ahead");

    horde(c);
    horde_is_due(c);
    opening(c);
    brute(c);
    siren(c);
    story(c);

    // a cry carries to one that has not seen the player
    let mut g = new_game();
    for _f in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).foes.list.clear();
    let mut told = false;
    let yaw = 0.0;
    survival_mut(&mut g).foes.spawn(foe::WALKER, x, y - 200.0, z, yaw + 3.1415927, Mind::Idle, false);
    survival_mut(&mut g).foes.spawn(foe::WALKER, x, y - 440.0, z, yaw, Mind::Idle, false);
    let far = survival(&g).foes.list[1].id;
    for _f in 0..180 {
        survival_mut(&mut g).foes.list.retain(|z| !z.resident);
        frame(&mut g, &input(0, 0));
        for z in &survival(&g).foes.list {
            told = told || (z.id == far && z.mind != Mind::Idle && z.mind != Mind::Wander);
        }
    }
    c.line(told, "the cry of one that noticed the player brings another");
}

// A first morning begins with two walkers in the road before the player, who has a bat at the feet; a later life does not.
fn opening(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).drops.wait = 1.0e9;
    let mut told = 0.0;
    let mut near = 1.0e9f64;
    let mut came = 0;
    for f in 0..1200 {
        frame(&mut g, &input(0, 0));
        if seen(&g, EventKind::Opening) > 0 {
            told = (f as f32) * DT;
            let ids = survival(&g).foes.list.iter().filter(|z| !z.resident && z.mind == Mind::Hunt).count();
            came = ids;
        }
        for z in &survival(&g).foes.list {
            if z.alive() && !z.resident {
                near = near.min(((z.x - g.ch.x) * (z.x - g.ch.x) + (z.y - g.ch.y) * (z.y - g.ch.y)).sqrt());
            }
        }
    }
    let bat = survival(&g).loot.ground.iter().filter(|q| q.stack.item == survival::item::BAT).map(|q| ((q.x - g.ch.x) * (q.x - g.ch.x) + (q.y - g.ch.y) * (q.y - g.ch.y)).sqrt()).fold(1.0e9, f64::min);
    println!("      the opening after {:.1} s: {} walkers, which came as near as {:.0}; the bat {:.0} away", told, came, near, bat);
    c.line(told > 0.0 && came >= 2 && near < 60.0 && bat < 110.0, "a first morning begins with two walkers and a bat at hand");
}

// A player who is never left alone at night meets the horde all the same.
fn horde_is_due(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).drops.wait = 1.0e9;
    survival_mut(&mut g).clock.set("21:00");
    frame(&mut g, &input(0, 0));
    let mut after = -1.0;
    for f in 0..((60.0 / DT) as usize) {
        survival_mut(&mut g).foes.list.retain(|z| !z.resident && !z.pack);
        survival_mut(&mut g).needs.health = 90.0;
        if survival(&g).foes.list.is_empty() {
            let (x, y, z) = (g.ch.x + 600.0, g.ch.y, g.ch.z);
            survival_mut(&mut g).foes.spawn(survival::foe::WALKER, x, y, z, 0.0, Mind::Hunt, false);
        }
        for q in survival_mut(&mut g).foes.list.iter_mut() {
            q.hunt = 60.0;
        }
        frame(&mut g, &input(0, 0));
        if seen(&g, EventKind::Horde) > 0 {
            after = (f as f32) * DT;
            break;
        }
    }
    println!("      with one always after the player the horde comes after {:.1} s", after);
    c.line(after > 25.0 && after < 45.0, "the night's horde waits for no calm for ever");
}

// The second band has a brute with it: it comes on, nobody shoves it over, and it leaves a gun.
// Q in a police car: the siren, a crowd within seconds, silence on foot; and ten kills in a row are worth a crate.
fn siren(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.opened = true;
    survival_mut(&mut g).drops.wait = 1.0e9;
    let (x, y) = (g.ch.x, g.ch.y);
    let mut crowd = [0, 0];
    let mut wails = [0, 0];
    for turn in 0..2 {
        if let Some(cars) = g.cars.as_mut() {
            // a sedan has none
            cars.put_driven(&g.world, x, y, 0.0, if turn == 0 { 0 } else { worldlib::carmodel::POLICE }, 0);
        }
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
        frame(&mut g, &input(fang::host::KEY_Q, 0));
        for _f in 0..((14.0 / DT) as usize) {
            survival_mut(&mut g).needs.health = 90.0;
            frame(&mut g, &input(0, 0));
            wails[turn] += seen(&g, EventKind::Siren);
            crowd[turn] = crowd[turn].max(survival(&g).foes.list.iter().filter(|z| z.mind == Mind::Hunt || z.mind == Mind::Chase).count());
        }
    }
    println!("      after 14 s in a sedan {} are coming, with the siren of a police car {}; wails {:?}", crowd[0], crowd[1], wails);
    c.line(wails[0] == 0 && wails[1] >= 5 && crowd[1] >= 14, "a police car's siren calls a crowd");
    let s = survival_mut(&mut g);
    s.kills += 10;
    frame(&mut g, &input(0, 0));
    c.line(seen(&g, EventKind::Reward) == 1 && !survival(&g).crate_free(), "ten kills in a row bring a crate");
    c.line(seen(&g, EventKind::Spoils) == 1, "and rounds from the bonnet, in a car");
    let s = survival_mut(&mut g);
    s.bag.clear();
    s.bag.add(survival::item::BANDAGE, 2);
    s.needs.bleeding = 2;
    s.needs.health = 40.0;
    frame(&mut g, &input(fang::host::KEY_1, 0));
    let s = survival(&g);
    println!("      bandaged at the wheel: bleeding {}, health {:.0}, {} left", s.needs.bleeding, s.needs.health, s.bag.count(survival::item::BANDAGE));
    c.line(s.needs.bleeding == 0 && s.needs.health > 50.0 && s.bag.count(survival::item::BANDAGE) == 1, "the bandage works at the wheel");
    if let Some(cars) = g.cars.as_mut() {
        cars.driven = None;
    }
    survival_mut(&mut g).director.on = false;
    frame(&mut g, &input(0, 0));
    let still = survival(&g).siren && !survival(&g).siren_aboard;
    let mut lone = 0;
    for _f in 0..((30.0 / DT) as usize) {
        survival_mut(&mut g).needs.health = 90.0;
        frame(&mut g, &input(0, 0));
        lone += seen(&g, EventKind::Siren);
    }
    c.line(still && lone >= 6 && !survival(&g).siren, "it wails on for a while in a car the player has left");
}

fn brute(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.opened = true;
    survival_mut(&mut g).director.bands = 1;
    survival_mut(&mut g).drops.wait = 1.0e9;
    let mut came = 0;
    let mut charges = 0;
    let mut near = 1.0e9f64;
    let mut steps = 0.0;
    for f in 0..((50.0 / DT) as usize) {
        survival_mut(&mut g).foes.list.retain(|z| z.kind == survival::foe::BRUTE);
        survival_mut(&mut g).needs.health = 90.0;
        frame(&mut g, &input(0, 0));
        came += seen(&g, EventKind::Brute);
        charges += seen(&g, EventKind::Charge);
        if let Some(z) = survival(&g).foes.list.first() {
            let d = ((z.x - g.ch.x) * (z.x - g.ch.x) + (z.y - g.ch.y) * (z.y - g.ch.y)).sqrt();
            if d < near {
                near = d;
                steps = (f as f32) * DT;
            }
        }
    }
    println!("      brutes that came: {}; it got as near as {:.0}, after {:.1} s; charges {}", came, near, steps, charges);
    c.line(charges > 0, "it charges");
    c.line(came == 1 && near < 70.0, "the second band has a brute with it, which finds the player");
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    let mut stood = false;
    let mut guns = 0;
    if let Some(s) = g.survival.as_mut() {
        if let Some(z) = s.foes.list.first_mut() {
            z.x = px;
            z.y = py - 45.0;
            z.z = pz;
        }
        s.needs.stamina = 100.0;
        s.shove(&g.world, 0.0);
        stood = !s.foes.list.is_empty() && s.foes.list[0].knock <= 0.0;
        for _n in 0..7 {
            s.hurt_zombie(&g.world, 0, 1.0, false, px, py, 0.0, 0.0);
        }
    }
    let mut told = 0;
    for _f in 0..5 {
        frame(&mut g, &input(0, 0));
        told += seen(&g, EventKind::BruteDown);
    }
    for q in &survival(&g).loot.ground {
        let by = (q.x - px).abs() < 90.0 && (q.y - py).abs() < 90.0;
        if by && (q.stack.item == survival::item::SHOTGUN || q.stack.item == survival::item::SHELLS) {
            guns += 1;
        }
    }
    println!("      shoved it {}, it fell {} times and left {} things; dead {}, zombies {}, still counted {}", if stood { "stood" } else { "fell" }, told, guns, survival(&g).dead, survival(&g).foes.list.len(), survival(&g).director.brutes.len());
    c.line(stood && told == 1 && guns == 2, "nobody shoves a brute over, and it leaves a shotgun and shells");
}

// Misha's story is told in order, goes on in the next life, and its sixth part comes with the gun.
fn story(c: &mut Check) {
    let mut g = new_game();
    let mut parts = 0;
    let mut gun_at = 0;
    let mut told = true;
    for n in 0..80 {
        if n == 5 {
            survival_mut(&mut g).drawers = 0;
        }
        let before = survival(&g).story;
        if let Some(s) = g.survival.as_mut() {
            s.find_note(&g.world);
        }
        let s = survival(&g);
        if s.story != before {
            parts += 1;
            told = told && s.story == before + 1 && s.note_text().0.len() > 0;
            if gun_at == 0 && s.loot.ground.iter().any(|q| q.stack.item == survival::item::SHOTGUN) {
                gun_at = s.story;
            }
        }
    }
    println!("      80 drawers: {} parts of the story, the gun with part {}", parts, gun_at);
    c.line(told && parts == 8 && gun_at == 6, "the story is told in order, and its gun is there");
}

// The night has its horde: many walkers from one side, told once they are there, out of sight. Felled, they leave a crate.
fn horde(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).drops.wait = 1.0e9;
    survival_mut(&mut g).clock.set("21:00");
    frame(&mut g, &input(0, 0));
    let mut after = -1.0;
    for f in 0..((60.0 / DT) as usize) {
        // only the horde is of interest: not the residents, nor the night's own pack
        survival_mut(&mut g).foes.list.retain(|z| !z.resident && !z.pack);
        frame(&mut g, &input(0, 0));
        if seen(&g, EventKind::Horde) > 0 {
            after = (f as f32) * DT;
            break;
        }
    }
    let ids = survival(&g).director.members.clone();
    let (px, py) = (g.ch.x, g.ch.y);
    let mut near = 1.0e9f64;
    let mut side = (0.0, 0.0);
    for z in &survival(&g).foes.list {
        if ids.iter().any(|q| *q == z.id) {
            let d = ((z.x - px) * (z.x - px) + (z.y - py) * (z.y - py)).sqrt();
            near = near.min(d);
            side = (side.0 + (z.x - px) / d, side.1 + (z.y - py) / d);
        }
    }
    let one = (side.0 * side.0 + side.1 * side.1).sqrt() / (ids.len().max(1) as f64);
    println!("      the night's horde: {} after {:.1} s, the nearest {:.0} away, {:.2} of one mind about the side", ids.len(), after, near, one);
    c.line(after > 0.0 && ids.len() >= 6 && ids.len() < 10 && near > 700.0 && one > 0.6, "a night has a horde, smaller than one by day, from one side");
    // they come, all by themselves
    for _f in 0..600 {
        survival_mut(&mut g).foes.list.retain(|z| !z.resident && !z.pack);
        survival_mut(&mut g).needs.health = 60.0;
        frame(&mut g, &input(0, 0));
    }
    let mut now = 1.0e9f64;
    for z in &survival(&g).foes.list {
        now = now.min(((z.x - px) * (z.x - px) + (z.y - py) * (z.y - py)).sqrt());
    }
    let mut broken = 0;
    let mut winds = 0;
    for f in 0..400 {
        survival_mut(&mut g).foes.list.retain(|z| !z.resident && !z.pack);
        survival_mut(&mut g).needs.health = 60.0;
        if f % 10 == 0 {
            let at = survival(&g).foes.list.iter().position(|z| z.alive() && ids.iter().any(|q| *q == z.id));
            if let Some(i) = at {
                let g = &mut g;
                if let Some(s) = g.survival.as_mut() {
                    s.hurt_zombie(&g.world, i, 100.0, false, px, py, 0.0, 0.0);
                }
            }
        }
        frame(&mut g, &input(0, 0));
        broken += seen(&g, EventKind::HordeBroken);
        winds += seen(&g, EventKind::SecondWind);
    }
    println!("      ten seconds later the nearest is {:.0} away; broken {} times, second wind {} times", now, broken, winds);
    c.line(now < near - 200.0, "it closes in");
    c.line(broken == 1 && winds >= 2 && survival(&g).drops.lying.is_some(), "felled it is broken once, and a crate comes");
}
