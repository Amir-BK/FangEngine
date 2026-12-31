// thrill - checks of what is ours to make a life exciting, beside the director (director.rs): somebody on duty in every police
// station, searches that seldom end with nothing, and what a kill gives back.

use fang::host::{KEY_B, KEY_E, KEY_FIRE, KEY_G, KEY_Q};
use survival::bag::Stack;
use survival::foe;
use survival::item;
use survival::loot;
use survival::needs;
use survival::night;
use survival::senses::Mind;
use worldlib::doors::DoorAt;
use worldlib::character::Boom;
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// A car at speed goes through a fence, which is gone for good, also when its chunk is made again; the other cars of the street stay.
fn smashing(c: &mut Check, what: usize) {
    let lamp = what == 1;
    let names = ["fence", "street lamp", "tree", "shed"];
    let mut g = new_game();
    g.world.set_rich(true); // the towns have no fences without it
    for _n in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    // the nearest fence with room before it on one side
    let mut found = None;
    let mut best = 1.0e12;
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].obs.len() {
            let o = g.world.slots[i].obs[k];
            let d = (o.x - g.ch.x) * (o.x - g.ch.x) + (o.y - g.ch.y) * (o.y - g.ch.y);
            let heavy = worldlib::cardrive::is_heavy(&o);
            let trunk = o.kind == worldlib::obstacle::KIND_TRUNK;
            let fits = match what {
                0 => o.kind == worldlib::obstacle::KIND_FENCE && o.hu >= 35.0,
                1 => worldlib::cardrive::is_lamp(&o),
                2 => heavy && trunk,
                _ => heavy && !trunk,
            };
            if d >= best || !fits {
                continue;
            }
            for side in [1.0, -1.0] {
                let (nx, ny) = if lamp || what == 2 { (side, 0.0) } else { (o.uy * side, -o.ux * side) };
                let at = |far: f64| worldlib::cardrive::CarState { x: o.x + nx * far, y: o.y + ny * far, angle: fang::math::atan2(-ny as f32, -nx as f32) as f64, speed: 0.0, steer: 0.0 };
                let mut scratch = Vec::new();
                if d < best && !worldlib::cardrive::blocked(&at(240.0), &g.world, None, &mut scratch) && (what == 3 || !worldlib::cardrive::blocked(&at(170.0), &g.world, None, &mut scratch) && !worldlib::cardrive::blocked(&at(108.0), &g.world, None, &mut scratch)) {
                    best = d;
                    found = Some((o, at(240.0)));
                }
            }
        }
    }
    let (o, car) = match found {
        Some(f) => f,
        None => {
            c.line(false, &format!("there is a {} to drive through", names[what]));
            return;
        }
    };
    if what == 0 {
        // held by the handbrake with the throttle open it stays where it is
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, car.x, car.y, car.angle, 0, 0);
        }
        for _n in 0..150 {
            frame(&mut g, &input(fang::host::KEY_UP | fang::host::KEY_FIRE, 0));
        }
        let far = g.cars.as_ref().and_then(|c| c.driven).map(|d| (d.state.x - car.x).abs() + (d.state.y - car.y).abs()).unwrap_or(1.0e9);
        c.line(far < 1.0, &format!("throttle and handbrake together leave a car where it is: moved {:.1}", far));
    }
    if let Some(cars) = g.cars.as_mut() {
        cars.put_driven(&g.world, car.x, car.y, car.angle, 0, 0);
        if let Some(d) = cars.driven.as_mut() {
            d.state.speed = 500.0;
        }
    }
    let there = |g: &worldlib::game::Game| -> bool {
        let mut out = Vec::new();
        g.world.obstacles_near(o.x, o.y, 5.0, &mut out);
        out.iter().any(|q| q.kind == o.kind && (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01)
    };
    let before = there(&g);
    let mut smashed = 0;
    let mut slowest = 0.0f64;
    let mut speed = 0.0;
    let mut bits = 0;
    for n in 0..90 {
        let t = std::time::Instant::now();
        frame(&mut g, &input(fang::host::KEY_UP, 0));
        slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
        smashed += seen(&g, EventKind::Smash);
        bits = bits.max(survival(&g).debris.count());
        if n == 24 {
            speed = g.cars.as_ref().and_then(|c| c.driven).map(|d| d.state.speed).unwrap_or(0.0);
        }
    }
    let gone = !there(&g);
    println!("      a {} {:.0} units off: {} things broken, {} pieces, speed after {:.0}, the slowest frame {:.1} ms", names[what], best.sqrt(), smashed, bits, speed, slowest);
    c.line(before && smashed > 0 && bits >= 7 && gone && speed > 200.0, ["a car goes through a fence", "a fast car knocks a street lamp down", "and a tree", "and drives through a shed"][what]);
    // the chunk is made anew when the player comes back
    let (x, y) = (g.ch.x, g.ch.y);
    g.teleport(x + 9000.0, y, 0.0);
    frame(&mut g, &input(0, 0));
    g.teleport(car.x, car.y, 0.0);
    for _n in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    c.line(!there(&g), &format!("and the {} stays down", names[what]));
}

// A car that something stands in, or that leans on a hydrant, gets away: by pushing it over or by being put on free ground.
fn stuck(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    for _n in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    let mut posts = 0;
    let mut away = 0;
    let mut worst = 0.0f64;
    let mut at: Vec<worldlib::obstacle::Obstacle> = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].obs.len() {
            let o = g.world.slots[i].obs[k];
            if (o.x - g.ch.x).abs() < 2500.0 && (o.y - g.ch.y).abs() < 2500.0 && o.kind == worldlib::obstacle::KIND_POLE && at.len() < 24 {
                at.push(o);
            }
        }
    }
    for i in 0..at.len() {
        let o = at[i];
        // (another car right behind it is not to be pushed over)
        let mut round = Vec::new();
        g.world.obstacles_near(o.x - 120.0, o.y, 240.0, &mut round);
        if round.iter().any(|q| q.kind == worldlib::obstacle::KIND_CAR) {
            continue;
        }
        // right in it, which nobody could drive out of
        if let Some(cars) = g.cars.as_mut() {
            cars.put_driven(&g.world, o.x - 40.0, o.y, 0.3, 0, 0);
        }
        posts += 1;
        for n in 0..240 {
            frame(&mut g, &input(fang::host::KEY_DOWN, 0));
            survival_mut(&mut g).needs.health = 100.0;
            let d = g.cars.as_ref().and_then(|c| c.driven).map(|d| ((d.state.x - o.x + 40.0) * (d.state.x - o.x + 40.0) + (d.state.y - o.y) * (d.state.y - o.y)).sqrt()).unwrap_or(0.0);
            if d > 90.0 {
                away += 1;
                worst = worst.max(n as f64 / 60.0);
                break;
            }
        }
    }
    println!("      {} cars set into posts, {} got away backwards, the last after {:.1} s", posts, away, worst);
    c.line(posts > 8 && away == posts, "a car never stays stuck on a post");
}

// V pushes who is in front away and lays the nearest down; it hurts nobody, costs stamina and has to wait before the next.
fn shoving(c: &mut Check) {
    let mut g = new_game();
    for _n in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let (x, y, z, yaw) = (g.ch.x, g.ch.y, g.ch.z, g.boom.yaw);
    let fx = -(fang::math::sin(yaw) as f64);
    let fy = -(fang::math::cos(yaw) as f64);
    let s = survival_mut(&mut g);
    s.drops.wait = 1.0e9;
    s.foes.list.clear();
    s.foes.spawn(foe::WALKER, x + fx * 40.0, y + fy * 40.0, z, yaw, Mind::Hunt, false);
    s.foes.spawn(foe::WALKER, x + fx * 60.0 - fy * 20.0, y + fy * 60.0 + fx * 20.0, z, yaw, Mind::Hunt, false);
    s.foes.spawn(foe::WALKER, x - fx * 68.0, y - fy * 68.0, z, yaw, Mind::Hunt, false);
    let hp: Vec<f64> = s.foes.list.iter().map(|q| q.hp).collect();
    let ids: Vec<u32> = s.foes.list.iter().map(|q| q.id).collect();
    let stamina = s.needs.stamina;
    frame(&mut g, &input(fang::host::KEY_V, 0));
    let shoves = seen(&g, EventKind::Shove);
    let s = survival(&g);
    let find = |id: u32| s.foes.list.iter().find(|q| q.id == id).copied();
    let mut fine = shoves == 1 && s.needs.stamina < stamina - 15.0;
    let mut told = String::new();
    for k in 0..3 {
        match find(ids[k]) {
            Some(q) => {
                let d = ((q.x - x) * (q.x - x) + (q.y - y) * (q.y - y)).sqrt();
                told = format!("{} [{:.0} off, knock {:.1}, reel {:.1}]", told, d, q.knock, q.stagger);
                fine = fine && q.hp >= hp[k] - 1.0e-9;
                fine = fine && if k == 0 { q.knock > 1.0 } else if k == 1 { q.knock <= 0.0 && q.stagger > 0.5 } else { q.knock <= 0.0 && q.stagger <= 0.0 };
            }
            None => fine = false,
        }
    }
    println!("      shoved:{}", told);
    c.line(fine, "a shove lays the nearest down, reels the next and leaves who is behind");
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(fang::host::KEY_V, 0));
    c.line(seen(&g, EventKind::Shove) == 0, "and the next has to wait");
}

// A house that looks empty is not: somebody waits out of sight, then stirs and comes. Once for each house.
fn haunted(c: &mut Check, lies: bool) {
    let mut g = new_game();
    for _n in 0..240 {
        frame(&mut g, &input(0, 0));
    }
    // a free spot in the nearest house that is no police station
    let mut spot = (0.0, 0.0, 0.0);
    let mut best = 1.0e12;
    for i in 0..g.world.slots.len() {
        for h in &g.world.slots[i].open {
            let d = (h.cx - g.ch.x) * (h.cx - g.ch.x) + (h.cy - g.ch.y) * (h.cy - g.ch.y);
            if h.spec.civic == worldgen::civic::POLICE || d >= best {
                continue;
            }
            let z = h.floor_z(0);
            for n in 0..400 {
                let a = h.a0 + (h.a1 - h.a0) * (((n * 7) % 20) as f64 + 0.5) / 20.0;
                let f = h.f0 + (h.f1 - h.f0) * ((n / 20) as f64 + 0.5) / 20.0;
                let (x, y) = worldlib::housewalk::to_world(&h.spec, a, f);
                let (mut qx, mut qy) = (x, y);
                if !h.push(&mut qx, &mut qy, 14.0, z) && h.indoors(x, y, z + 30.0) && (g.world.stand(x, y, z) - z).abs() < 1.0 {
                    spot = (x, y, z);
                    best = d;
                    break;
                }
            }
        }
    }
    c.line(best < 1.0e12, "there is a house to go into");
    g.ch.place(spot.0, spot.1, 0.0);
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.wait = 1.0e9;
    survival_mut(&mut g).drops.wait = 1.0e9;
    let mut at = 0;
    survival_mut(&mut g).haunt.chance = if lies { 1.0 } else { 0.0 };
    let mut lay = false;
    let mut rose = 0;
    let mut went = 0;
    let mut stirred = 0;
    let mut hidden = true;
    let mut came = false;
    for n in 0..4200 {
        let s = survival_mut(&mut g);
        let who = s.haunt.who;
        // nobody else is about
        s.foes.list.retain(|z| !z.resident);
        s.needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
        if who.is_none() && survival(&g).haunt.who.is_some() {
            at = n;
            let eye = [g.cam.x, g.cam.y, g.cam.alt];
            let mut scratch = Vec::new();
            for z in &survival(&g).foes.list {
                if Some(z.id) == survival(&g).haunt.who && g.world.sight_blocked(eye, [z.x, z.y, z.z + 45.0], &mut scratch).is_none() {
                    hidden = false;
                }
            }
        }
        if seen(&g, EventKind::Stirs) > 0 {
            stirred = n;
        }
        if seen(&g, EventKind::Rises) > 0 {
            rose = n;
            stirred = n;
        }
        if lies && at > 0 && n == at + 240 {
            // it lies still; the player goes and stands by it
            let who = survival(&g).haunt.who;
            let body = survival(&g).foes.list.iter().find(|z| Some(z.id) == who).map(|z| (z.x, z.y, z.z, z.knock));
            if let Some((x, y, z, knock)) = body {
                lay = knock > 1000.0;
                for k in 0..16 {
                    let a = k as f32 * 0.3927;
                    let (qx, qy) = (x + 70.0 * fang::math::cos(a) as f64, y + 70.0 * fang::math::sin(a) as f64);
                    let mut scratch = Vec::new();
                    let clear = g.world.sight_blocked([qx, qy, z + 45.0], [x, y, z + 20.0], &mut scratch).is_none();
                    if went == 0 && clear && g.world.indoors(qx, qy, z + 30.0) {
                        g.ch.place(qx, qy, 0.0);
                        g.ch.z = z;
                        went = n;
                    }
                }
            }
        }
        for z in &survival(&g).foes.list {
            came = came || (stirred > 0 && z.alive() && (z.x - g.ch.x).abs() < 60.0 && (z.y - g.ch.y).abs() < 60.0 && (z.z - g.ch.z).abs() < 30.0);
        }
    }
    if lies {
        println!("      one that plays dead: lay {}, stood by after {:.1} s, up after {:.1} s, came {}", lay, went as f32 / 60.0, rose as f32 / 60.0, came);
        c.line(lay && went > 0 && rose > went && rose < went + 240 && came, "a body in a house gets up when the player has been near it");
        return;
    }
    println!("      indoors {}, somebody after {:.1} s, stirs after {:.1} s, came {}", survival(&g).player.indoors, at as f32 / 60.0, stirred as f32 / 60.0, came);
    c.line(survival(&g).haunt.count == 1 && at > 0 && at < 360 && hidden, "somebody is in a house that looked empty, out of sight");
    c.line(stirred > at + 500 && stirred < at + 1500, "and stirs after a while");
    c.line(came, "and comes");
}

// G throws a fire bottle: it breaks some way off, who stands there burns to death, also when he walks out of the flames, and the player
// does well to stay out of them.
fn burning(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    for _n in 0..30 {
        frame(&mut g, &input(0, 0));
    }
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).bag.clear();
    frame(&mut g, &input(KEY_G, 0));
    c.line(seen(&g, EventKind::Throws) == 0, "without a fire bottle G throws nothing");
    frame(&mut g, &input(0, 0));
    survival_mut(&mut g).bag.add(item::FIRE_BOTTLE, 2);
    frame(&mut g, &input(KEY_G, 0));
    let early = seen(&g, EventKind::Throws);
    frame(&mut g, &input(0, 0)); // (it flies when G is let go)
    let thrown = seen(&g, EventKind::Throws) + early * 10;
    let mut at = None;
    for _n in 0..300 {
        if at.is_none() {
            frame(&mut g, &input(0, 0));
            if seen(&g, EventKind::Bursts) > 0 {
                let f = survival(&g).fires.burning[0];
                at = Some((f.x, f.y, f.z));
            }
        }
    }
    let (x, y, z) = match at {
        Some(p) => p,
        None => {
            c.line(false, "a fire bottle breaks somewhere");
            return;
        }
    };
    let far = ((x - g.ch.x) * (x - g.ch.x) + (y - g.ch.y) * (y - g.ch.y)).sqrt();
    println!("      a fire bottle breaks {:.0} away", far);
    c.line(thrown == 1 && far > 200.0 && far < 1500.0 && survival(&g).bag.count(item::FIRE_BOTTLE) == 1, "a fire bottle breaks some way off");
    let s = survival_mut(&mut g);
    s.foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Hunt, false);
    s.foes.spawn(foe::BRUTE, x + 20.0, y, z, 0.0, Mind::Hunt, false);
    let kills = s.kills;
    let mut dead = 0.0;
    for n in 0..900 {
        survival_mut(&mut g).needs.health = 100.0;
        frame(&mut g, &input(0, 0));
        if dead == 0.0 && survival(&g).kills > kills {
            dead = (n as f64) / 60.0;
        }
    }
    let hp = survival(&g).foes.list.iter().filter(|q| q.kind == foe::BRUTE).map(|q| q.hp).sum::<f64>();
    println!("      a walker in it burns {:.1} s, a brute has {:.1} left", dead, hp);
    c.line(dead > 2.0 && dead < 5.5 && hp > 0.5 && hp < 5.0, "a walker burns to death, a brute not from one alone");
    c.line(survival(&g).fires.burning.is_empty(), "and the fire goes out");
    // the player in one
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).needs = needs::Needs::new();
    let (px, py, pz) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).set_fire(px, py, pz);
    for _n in 0..120 {
        frame(&mut g, &input(0, 0));
    }
    let health = survival(&g).needs.health;
    println!("      two seconds in a fire leave the player {:.0}", health);
    c.line(health < 85.0 && health > 60.0, "the player burns too");
    let lit = survival(&g).fires.player_burn;
    c.line(lit > 2.0, &format!("the player stays alight after stepping into fire ({:.1} s left)", lit));
    // moving away from the petrol pool: player continues burning and loses more health
    survival_mut(&mut g).fires.burning.clear();
    let before_after = survival(&g).needs.health;
    for _n in 0..90 {
        frame(&mut g, &input(0, 0));
    }
    let after_burn = survival(&g).needs.health;
    c.line(after_burn < before_after - 3.0, &format!("and keeps taking fire damage outside the flames ({:.0} -> {:.0})", before_after, after_burn));
    // lying prone extinguishes noticeably faster (stop, drop and roll)
    survival_mut(&mut g).fires.player_burn = worldlib::survive_fire::PLAYER_ALIGHT;
    survival_mut(&mut g).needs.health = 100.0;
    survival_mut(&mut g).lying = false;
    for _n in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let standing_left = survival(&g).fires.player_burn;
    survival_mut(&mut g).fires.player_burn = worldlib::survive_fire::PLAYER_ALIGHT;
    survival_mut(&mut g).needs.health = 100.0;
    survival_mut(&mut g).lying = true;
    for _n in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    let prone_left = survival(&g).fires.player_burn;
    survival_mut(&mut g).lying = false;
    c.line(prone_left < standing_left - 1.0, &format!("lying prone extinguishes faster ({:.1} s left vs {:.1} s standing)", prone_left, standing_left));
    // water puts out a burning player and hisses
    let mut sx = worldgen::island::shore_on_ray(&g.world.seed, 1.0, 0.0) - 200.0;
    g.world.stream((sx / 1000.0).floor() as i32, 0, 2, 0);
    while g.world.water_over(sx, 0.0) < 15.0 {
        sx += 10.0;
        g.world.stream((sx / 1000.0).floor() as i32, 0, 2, 0);
    }
    g.ch.place(sx, 0.0, 0.0);
    g.ch.z = g.world.footing(sx, 0.0);
    g.ch.ground(&g.world);
    for _n in 0..30 {
        frame(&mut g, &input(0, 0));
    }
    survival_mut(&mut g).fires.player_burn = worldlib::survive_fire::PLAYER_ALIGHT;
    let mut hissed = 0;
    for _n in 0..5 {
        frame(&mut g, &input(0, 0));
        hissed += seen(&g, EventKind::Hisses);
    }
    c.line(survival(&g).fires.player_burn == 0.0 && hissed >= 1, "water puts out a burning player with a hiss");
    // zombie-to-zombie spread and burning zombie igniting the player on bite
    g.teleport(px, py, 0.0);
    for _n in 0..20 {
        frame(&mut g, &input(0, 0));
    }
    let (fx, fy, fz) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).fires.burning.clear();
    survival_mut(&mut g).fires.player_burn = 0.0;
    survival_mut(&mut g).needs = needs::Needs::new();
    let z1 = survival_mut(&mut g).foes.spawn(foe::WALKER, fx + 20.0, fy, fz, 0.0, Mind::Idle, false);
    let z2 = survival_mut(&mut g).foes.spawn(foe::WALKER, fx + 35.0, fy, fz, 0.0, Mind::Idle, false);
    for q in survival_mut(&mut g).foes.list.iter_mut() {
        if q.id == z1 {
            q.burn = 4.0;
        }
    }
    frame(&mut g, &input(0, 0));
    let z2_burn = survival(&g).foes.list.iter().find(|q| q.id == z2).map_or(0.0, |q| q.burn);
    c.line(z2_burn > 1.0, &format!("a burning zombie ignites a touching zombie ({:.1} s)", z2_burn));
    // lit campfire ignites both a touching zombie and a touching player
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).fires.player_burn = 0.0;
    survival_mut(&mut g).craft.put_prop(worldlib::survive_craft::CraftProp { id: 0, kind: survival::craft::PROP_CAMPFIRE, x: fx + 18.0, y: fy, z: fz, yaw: 0.0, age: 0.0, hp: 1.0, on: true });
    let zc = survival_mut(&mut g).foes.spawn(foe::WALKER, fx + 40.0, fy, fz, 0.0, Mind::Idle, false);
    frame(&mut g, &input(0, 0));
    let camp_z = survival(&g).foes.list.iter().find(|q| q.id == zc).map_or(0.0, |q| q.burn);
    let camp_p = survival(&g).fires.player_burn;
    c.line(camp_z >= 3.5 && camp_p >= 3.0, &format!("a lit campfire ignites a touching zombie ({:.1} s) and player ({:.1} s)", camp_z, camp_p));
    // burning zombie bite ignites the player
    survival_mut(&mut g).craft.props.clear();
    survival_mut(&mut g).foes.list.clear();
    survival_mut(&mut g).fires.player_burn = 0.0;
    survival_mut(&mut g).needs = needs::Needs::new();
    let zb = survival_mut(&mut g).foes.spawn(foe::WALKER, fx + 25.0, fy, fz, 0.0, Mind::Hunt, true);
    for q in survival_mut(&mut g).foes.list.iter_mut() {
        if q.id == zb {
            q.burn = 5.0;
        }
    }
    let mut bite_lit = false;
    for _n in 0..180 {
        for q in survival_mut(&mut g).foes.list.iter_mut() {
            if q.id == zb && q.alive() {
                q.burn = q.burn.max(4.0);
            }
        }
        frame(&mut g, &input(0, 0));
        if survival(&g).fires.player_burn > 0.0 {
            bite_lit = true;
            break;
        }
    }
    c.line(bite_lit, "a burning zombie ignites the player when it bites");
}

// B at a wardrobe: one that hunts and has not seen it comes and finds nobody; one that has seen it drags the player out.
// Bitten until nearly dead one gets a moment to run, but only one: who stands still dies all the same.
fn gasping(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    survival_mut(&mut g).seconds = 200.0;
    let (px, py) = (g.ch.x, g.ch.y);
    survival_mut(&mut g).foes.list.clear();
    for k in 0..3 {
        let a = k as f64 * 2.1;
        let (x, y) = (px + 60.0 * fang::math::cos(a as f32) as f64, py + 60.0 * fang::math::sin(a as f32) as f64);
        let z = g.world.footing(x, y);
        survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Hunt, true);
    }
    let mut last = -1.0;
    let mut longest = 0.0f64;
    let mut bites = 0;
    let mut died = -1.0;
    for n in 0..1800 {
        survival_mut(&mut g).foes.list.retain(|z| !z.resident);
        frame(&mut g, &input(0, 0));
        let now = n as f64 / 60.0;
        for e in survival(&g).events.iter() {
            if e.kind == EventKind::Hurt && e.amount > 5.0 {
                bites += 1;
                if last >= 0.0 {
                    longest = longest.max(now - last);
                }
                last = now;
            }
        }
        if survival(&g).dead {
            died = now;
            break;
        }
    }
    println!("      three walkers: dead after {:.1} s and {} bites, the longest pause {:.1} s", died, bites, longest);
    c.line(longest > 2.0 && died > 0.0 && died < 20.0 && bites >= 5, "nearly dead, one gets a moment to run, once");
}

// A blow on a door at the far end of the house one is in is told, however long the house; on one of a house as far off it is not.
fn far_door(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    g.world.set_rich(true);
    for _n in 0..240 {
        frame(&mut g, &input(0, 0));
    }
    // round the start, or wherever the next long houses are
    let mut tries = Vec::new();
    let (sx, sy) = (g.ch.x, g.ch.y);
    for w in 0..25 {
        if tries.len() >= 2 {
            break;
        }
        if w > 0 {
            g.teleport(sx + ((w % 5) as f64 - 2.0) * 3000.0, sy + ((w / 5) as f64 - 2.0) * 3000.0, 0.0);
            for _n in 0..240 {
                survival_mut(&mut g).foes.list.clear();
                survival_mut(&mut g).needs = needs::Needs::new();
                frame(&mut g, &input(0, 0));
            }
        }
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            for a in 0..h.doors.len() {
                for b in 0..h.doors.len() {
                    let p = g.world.door_place(DoorAt { slot: i, house: k, n: a });
                    let q = g.world.door_place(DoorAt { slot: i, house: k, n: b });
                    if (p.0 - q.0).abs().max((p.1 - q.1).abs()) > 560.0 && (p.2 - q.2).abs() < 20.0 && tries.len() < 40 {
                        let (dx, dy) = (h.cx - p.0, h.cy - p.1);
                        let d = (dx * dx + dy * dy).sqrt().max(1.0);
                        tries.push((p.0 + dx / d * 45.0, p.1 + dy / d * 45.0, p.2, DoorAt { slot: i, house: k, n: b }));
                    }
                }
            }
        }
    }
    }
    let mut inside = 0;
    let mut told = 0;
    let mut outside = 0;
    for n in 0..tries.len() {
        let (x, y, z, at) = tries[n];
        for turn in 0..2 {
            // inside, and as far off again in the open
            let q = g.world.door_place(at);
            let far = if turn == 0 { (x, y) } else { (x, q.1 + 1400.0) };
            survival_mut(&mut g).needs = needs::Needs::new();
            survival_mut(&mut g).foes.list.clear();
            g.ch.place(far.0, far.1, 0.0);
            if turn == 0 {
                g.ch.z = z;
            }
            for _k in 0..3 {
                survival_mut(&mut g).foes.list.clear();
                frame(&mut g, &input(0, 0));
            }
            survival_mut(&mut g).door_told = 0.0;
            survival_mut(&mut g).foes.knocks.push((at, 0.01));
            let within = survival(&g).player.indoors;
            frame(&mut g, &input(0, 0));
            let says = survival(&g).door_told > 0.0;
            if turn == 0 && within {
                inside += 1;
                if says {
                    told += 1;
                }
            }
            if turn == 1 && says {
                outside += 1;
            }
        }
    }
    println!("      {} far doors: from inside {} of {} told, from far off outside {}", tries.len(), told, inside, outside);
    c.line(inside >= 2 && told == inside && outside == 0, "a blow on the far door of one's own house is told");
}

// Out of every window near the start that one can stand before: one lands outside, on the ground, and from upstairs it hurts.
fn leaping(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    g.world.set_rich(true);
    for _n in 0..240 {
        frame(&mut g, &input(0, 0));
    }
    let mut places = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            for q in h.cuts.iter() {
                if q.door || q.side < 0 {
                    continue;
                }
                let out = if q.side == 0 || q.side == 2 { -1.0 } else { 1.0 };
                let v = if out < 0.0 { q.t1 + 26.0 } else { q.t0 - 26.0 };
                let u = (q.lo + q.hi) * 0.5;
                let local = |v: f64| if q.along_i { (u, v) } else { (v, u) };
                let (a, f) = local(v);
                let (oa, of) = local(v + out * 50.0);
                let (x, y) = worldlib::housewalk::to_world(&h.spec, a, f);
                let (ox, oy) = worldlib::housewalk::to_world(&h.spec, oa, of);
                if places.len() < 60 {
                    places.push((x, y, h.floor_z(q.floor), ox - x, oy - y, q.floor));
                }
            }
        }
    }
    let mut asked = 0;
    let mut stayed = 0;
    let mut took = 0;
    let mut out = 0;
    let mut upstairs = 0;
    let mut wrong = 0;
    let mut smashed = 0;
    for n in 0..places.len() {
        let (x, y, z, dx, dy, floor) = places[n];
        survival_mut(&mut g).needs = needs::Needs::new();
        survival_mut(&mut g).foes.list.clear();
        let yaw = fang::math::atan2(-dx as f32, -dy as f32);
        g.ch.place(x, y, yaw);
        g.ch.z = z;
        g.boom = Boom::new(yaw);
        for _k in 0..3 {
            survival_mut(&mut g).foes.list.clear();
            frame(&mut g, &input(0, 0));
        }
        let at = match survival(&g).leap_at {
            Some(l) => l,
            None => continue,
        };
        asked += 1;
        // B is for doors only, and E, tapped or held, takes what lies there, as anywhere, and leads nowhere
        survival_mut(&mut g).loot.ground.clear();
        survival_mut(&mut g).bag.clear();
        survival_mut(&mut g).drop_stack(Stack { item: item::NAILS, count: 1 }, x, y, z);
        for k in 0..70 {
            survival_mut(&mut g).foes.list.clear();
            frame(&mut g, &input(if k == 2 { KEY_B } else if k == 8 || k == 9 || (k >= 20 && k < 62) { KEY_E } else { 0 }, 0));
        }
        stayed += (survival(&g).leap.is_none() && survival(&g).player.indoors) as i32;
        took += survival(&g).loot.ground.is_empty() as i32;
        frame(&mut g, &input(KEY_FIRE, 0));
        smashed += survival(&g).events.iter().any(|e| e.kind == EventKind::Smash) as i32;
        for _k in 0..50 {
            survival_mut(&mut g).foes.list.clear();
            frame(&mut g, &input(0, 0));
        }
        let s = survival(&g);
        let lost = 100.0 - s.needs.health;
        let ground = (g.ch.z - g.world.footing(g.ch.x, g.ch.y)).abs() < 12.0;
        if s.leap.is_none() && !s.player.indoors && ground && !s.dead {
            out += 1;
        }
        if floor > 0 {
            upstairs += 1;
        }
        if (at.high() > 75.0) != (lost > 0.5) || lost > 40.0 {
            wrong += 1;
        }
    }
    println!("      {} windows, {} to get out of, {} of them upstairs; {} times out, {} times the wrong price", places.len(), asked, upstairs, out, wrong);
    c.line(asked > 10 && upstairs > 3 && out == asked && wrong == 0, "out of a window and onto the ground, at a price from upstairs");
    println!("      E there: stayed in {} times, took what lay there {} times", stayed, took);
    c.line(smashed == asked, &format!("the glass is heard each time ({} of {})", smashed, asked));
    c.line(stayed == asked && took * 10 >= asked * 9, "only with the jump key; E takes what lies there, and held it leads nowhere");
}

// The one that follows (survive_stalk.rs): comes from behind, slips away when it is looked at, comes for who looks away, and does not
// keep the bands off.
fn stalked(c: &mut Check) {
    let mut g = new_game();
    let s = survival_mut(&mut g);
    s.director.on = true;
    s.director.opened = true;
    s.director.wait = 1.0e9;
    s.drops.wait = 1.0e9;
    s.stalk.wait = 0.0;
    let mut far = 0.0;
    let mut came = 0;
    let mut bitten = false;
    let mut slunk = false;
    let mut after = 0.0;
    for n in 0..3600 {
        let s = survival_mut(&mut g);
        s.foes.list.retain(|z| !z.resident);
        s.needs.health = 100.0;
        let before = s.stalk.who;
        frame(&mut g, &input(0, 0));
        let (px, py) = (g.ch.x, g.ch.y);
        let s = survival(&g);
        if before == 0 && s.stalk.who != 0 {
            for z in s.foes.list.iter() {
                if z.id == s.stalk.who {
                    far = ((z.x - px) * (z.x - px) + (z.y - py) * (z.y - py)).sqrt();
                }
            }
        }
        if came == 0 && seen(&g, EventKind::StalkerComes) > 0 {
            came = 1;
            after = n as f64 / 60.0;
        }
        if s.needs.health < 100.0 {
            bitten = true;
        }
        if bitten && s.stalk.mood == worldlib::survive_stalk::Mood::Slinks {
            slunk = true;
            break;
        }
    }
    println!("      it appears {:.0} away, comes after {:.1} s", far, after);
    c.line(far > 700.0, "the one that follows appears far off");
    c.line(came == 1 && after > 5.0 && bitten && slunk, "it comes for who does not look round, bites and slips away");

    // looked at: it stands, then goes
    let mut stood = false;
    let mut went = false;
    for _n in 0..1800 {
        let s = survival_mut(&mut g);
        s.foes.list.retain(|z| !z.resident);
        s.needs.health = 100.0;
        let who = s.stalk.who;
        let mut at = None;
        for z in s.foes.list.iter() {
            if z.id == who {
                at = Some((z.x, z.y));
            }
        }
        if let Some((x, y)) = at {
            let yaw = fang::math::atan2((g.ch.x - x) as f32, (g.ch.y - y) as f32);
            g.boom = Boom::new(yaw);
        }
        frame(&mut g, &input(0, 0));
        if seen(&g, EventKind::Stalker) > 0 {
            stood = true;
        }
        if stood && survival(&g).stalk.mood == worldlib::survive_stalk::Mood::Slinks {
            went = true;
            break;
        }
    }
    c.line(stood && went, "seen, it stands and then slips away");

    // the bands come all the same while it hunts
    let mut band = false;
    let s = survival_mut(&mut g);
    s.director.wait = 5.0;
    s.director.calm = 0.0;
    for _n in 0..1800 {
        let s = survival_mut(&mut g);
        s.foes.list.retain(|z| !z.resident);
        s.needs.health = 100.0;
        let who = s.stalk.who;
        for z in s.foes.list.iter_mut() {
            if z.id == who {
                z.mind = Mind::Hunt;
                z.hunt = 10.0;
            }
        }
        frame(&mut g, &input(0, 0));
        if seen(&g, EventKind::Band) > 0 {
            band = true;
            break;
        }
    }
    c.line(band && survival(&g).stalk.who != 0, "it does not keep the bands off");

    // and it can be killed
    let (px, py) = (g.ch.x, g.ch.y);
    let who = survival(&g).stalk.who;
    for i in 0..survival(&g).foes.list.len() {
        if survival(&g).foes.list[i].id == who {
            if let Some(s) = &mut g.survival {
                s.hurt_zombie(&g.world, i, 100.0, false, px, py, 0.0, 0.0);
            }
        }
    }
    let mut kits = 0;
    for _n in 0..3 {
        frame(&mut g, &input(0, 0));
    }
    for q in survival(&g).loot.ground.iter() {
        if q.stack.item == item::MEDKIT {
            kits += 1;
        }
    }
    c.line(who != 0 && survival(&g).stalk.who == 0 && survival(&g).stalk.wait > 60.0 && kits == 1, "killed, it leaves a medkit, and the next is a while off");
}

fn hiding(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = false;
    g.world.set_rich(true); // the houses are empty without it
    for _n in 0..240 {
        frame(&mut g, &input(0, 0));
    }
    // a wardrobe near the start, with room before it
    let mut place = None;
    let ccx = (g.ch.x / 1000.0).floor() as i32;
    let ccy = (g.ch.y / 1000.0).floor() as i32;
    for cy in (ccy - 1)..(ccy + 2) {
        for cx in (ccx - 1)..(ccx + 2) {
            if let Some(slot) = g.world.get(cx, cy) {
                for h in g.world.slots[slot].open.iter() {
                    if let Some(at) = worldlib::housewalk::find_plan(&g.world.plans, &h.spec) {
                        for p in g.world.plans[at].pieces.iter() {
                            if p.kind == worldgen::furnish::WARDROBE && p.floor < h.storeys && place.is_none() {
                                let (fx, fy) = worldgen::furnish::front_of(p.turn);
                                let (x, y) = worldlib::housewalk::to_world(&h.spec, h.a0 + p.x + fx * 40.0, h.f0 + p.y + fy * 40.0);
                                let (wx, wy) = worldlib::housewalk::to_world(&h.spec, h.a0 + p.x, h.f0 + p.y);
                                place = Some((x, y, h.floor_z(p.floor), wx, wy));
                            }
                        }
                    }
                }
            }
        }
    }
    let (x, y, z, wx, wy) = match place {
        Some(p) => p,
        None => {
            c.line(false, "there is a wardrobe near the start");
            return;
        }
    };
    println!("      a wardrobe at {:.0} {:.0}, floor {:.0}; before it {:.0} {:.0}", wx, wy, z, x, y);
    for turn in 0..2 {
        survival_mut(&mut g).needs = needs::Needs::new();
        let yaw = fang::math::atan2((x - wx) as f32, (y - wy) as f32);
        g.ch.place(x, y, yaw);
        g.ch.z = z;
        g.boom = worldlib::character::Boom::new(yaw);
        for _n in 0..5 {
            frame(&mut g, &input(0, 0));
        }
        let offered = survival(&g).hide_at.is_some();
        // somebody comes from the side the wardrobe looks to
        let (ux, uy) = ((x - wx) / 40.0, (y - wy) / 40.0);
        let foe = survival::foe::WALKER;
        let s = survival_mut(&mut g);
        s.foes.list.clear();
        let id = s.foes.spawn(foe, x + ux * 25.0, y + uy * 25.0, z, yaw, if turn == 0 { Mind::Hunt } else { Mind::Chase }, false);
        for q in s.foes.list.iter_mut() {
            q.sees = turn == 1 && q.id == id;
            q.stagger = 0.5;
        }
        frame(&mut g, &input(KEY_B, 0));
        let inside = survival(&g).hide.is_some();
        let mut dragged = 0;
        for _n in 0..600 {
            frame(&mut g, &input(0, 0));
            dragged += seen(&g, EventKind::Dragged);
        }
        let health = survival(&g).needs.health;
        println!("      hiding, {}: offered {}, inside {}, dragged out {}, health {:.0}", if turn == 0 { "unseen" } else { "seen" }, offered, inside, dragged, health);
        if turn == 0 {
            c.line(offered && inside && dragged == 0 && health > 99.0 && survival(&g).hide.is_some(), "in a wardrobe one is not found");
            frame(&mut g, &input(KEY_B, 0));
            c.line(survival(&g).hide.is_none() && (g.ch.x - x).abs() < 30.0, "and gets out of it again");
            // moved by the console from inside one: it is not pulled back
            survival_mut(&mut g).foes.list.clear();
            g.ch.place(x, y, yaw);
            g.ch.z = z;
            g.boom = Boom::new(yaw);
            for _n in 0..5 {
                frame(&mut g, &input(0, 0));
            }
            frame(&mut g, &input(KEY_B, 0));
            let inside = survival(&g).hide.is_some();
            g.teleport(x + 3000.0, y, 0.0);
            let to = (g.ch.x, g.ch.y);
            for _n in 0..5 {
                frame(&mut g, &input(0, 0));
            }
            println!("      moved out of a wardrobe: inside {}, still {}, {:.0} {:.0} from {:.0} {:.0}", inside, survival(&g).hide.is_some(), g.ch.x, g.ch.y, to.0, to.1);
            c.line(inside && survival(&g).hide.is_none() && (g.ch.x - to.0).abs() + (g.ch.y - to.1).abs() < 5.0, "and who is moved out of it stays moved");
            g.teleport(x, y, 0.0);
        } else {
            c.line(inside && dragged == 1 && health < 99.0, "unless somebody has seen it");
        }
    }
}

// A supply crate comes down by day, somebody stands guard, and E opens it: a gun and its rounds. Then the next is due, farther off.
fn supplies(c: &mut Check) {
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.wait = 1.0e9;
    let mut came = 0;
    let mut landed = 0;
    let mut at = 0;
    for n in 0..1800 {
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
        came += seen(&g, EventKind::CrateComes);
        landed += seen(&g, EventKind::CrateLanded);
        if landed > 0 && at == 0 {
            at = n;
        }
    }
    let k = match survival(&g).drops.lying {
        Some(k) => k,
        None => {
            c.line(false, "a supply crate comes down in the first half minute");
            return;
        }
    };
    let far = ((k.x - g.ch.x) * (k.x - g.ch.x) + (k.y - g.ch.y) * (k.y - g.ch.y)).sqrt();
    let mut near = 0;
    for z in &survival(&g).foes.list {
        if z.alive() && !z.resident && (z.x - k.x).abs() < 1500.0 && (z.y - k.y).abs() < 1500.0 {
            near += 1;
        }
    }
    println!("      a crate {:.0} units off, down after {} s, {} guards still to come, {} zombies by it", far, at / 60, k.guards, near);
    c.line(came == 1 && landed == 1 && far > 1150.0 && far < 1650.0 && k.guards == 0 && near >= 2, "a supply crate comes down in the first half minute, guarded");
    // beside it, with nobody about
    g.teleport(k.x, k.y + 45.0, 0.0);
    for _n in 0..200 {
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
    }
    g.ch.place(k.x, k.y + 45.0, 0.0);
    g.boom = Boom::new(0.0);
    survival_mut(&mut g).foes.list.clear();
    frame(&mut g, &input(0, 0));
    let words = survival(&g).use_prompt();
    for n in 0..170 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(if n == 0 { KEY_E } else { 0 }, 0));
    }
    let open = match &survival(&g).loot.container {
        Some(w) => w.title == "supply crate" && w.items.iter().any(|t| t.item == item::SMG) && w.items.iter().any(|t| t.item == item::AMMO_9),
        None => false,
    };
    println!("      beside it: {:?}", words);
    c.line(words == Some("Search supply crate".to_string()) && open, "E opens it: a submachine gun and rounds");
    let s = survival(&g);
    c.line(s.drops.count == 1 && s.drops.lying.map(|k| k.open) == Some(true) && s.drops.wait > 30.0, "an open crate waits for the next");
    // by night none sets out
    let mut g = new_game();
    survival_mut(&mut g).director.on = true;
    survival_mut(&mut g).director.wait = 1.0e9;
    survival_mut(&mut g).clock.hour = 21.0;
    for _n in 0..1200 {
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
    }
    c.line(survival(&g).drops.count == 0, "none comes by night");
}

pub fn run(c: &mut Check) {
    // the station near the start, once its rooms are there
    let mut g = new_game();
    for _f in 0..240 {
        survival_mut(&mut g).needs = needs::Needs::new();
        frame(&mut g, &input(0, 0));
    }
    let mut stations = 0;
    let mut manned = 0;
    for i in 0..g.world.slots.len() {
        for h in &g.world.slots[i].open {
            if h.spec.civic != worldgen::civic::POLICE {
                continue;
            }
            stations += 1;
            let mut there = 0;
            for z in &survival(&g).foes.list {
                if z.resident && z.kind == foe::POLICE && z.lot_x == h.spec.lcx && z.lot_y == h.spec.lcy {
                    there += 1;
                    if !h.indoors(z.x, z.y, z.z + 30.0) {
                        there += 100; // it came out, or was put in the wrong place
                    }
                }
            }
            println!("      a police station: {} police zombie on its ground floor", there);
            if there == 1 {
                manned += 1;
            }
        }
    }
    c.line(stations > 0 && manned == stations, "somebody is on duty in the police station by the start");

    c.line(loot::in_pocket(0) == Some(item::AMMO_9) && loot::in_pocket(39) == Some(item::CHOCOLATE) && loot::in_pocket(40).is_none(), "four bodies in ten have something in a pocket");

    supplies(c);
    hiding(c);
    stalked(c);
    leaping(c);
    gasping(c);
    far_door(c);
    burning(c);
    haunted(c, false);
    haunted(c, true);
    for what in 0..4 {
        smashing(c, what);
    }
    shoving(c);
    stuck(c);

    // Q puts the torch out and on again, once a press
    let mut g = new_game();
    let lit = survival(&g).torch;
    for _k in 0..5 {
        frame(&mut g, &input(KEY_Q, 0));
    }
    let out = !survival(&g).torch && seen(&g, EventKind::Torch) == 0;
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_Q, 0));
    c.line(lit && out && survival(&g).torch && seen(&g, EventKind::Torch) == 1, "Q puts the torch out, and on again");
    c.line(night::TORCH_SIGHT > night::NIGHT_SIGHT && night::TORCH_SIGHT < 1.0, "a torch is seen farther than the dark, not as far as by day");

    // a kill gives stamina back, a wound does not, and never above the full
    let mut g = new_game();
    survival_mut(&mut g).foes.list.clear();
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).foes.spawn(foe::WALKER, x, y - 150.0, z, 0.0, Mind::Idle, false);
    survival_mut(&mut g).needs.stamina = 40.0;
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 1.0, false, x, y, 0.1, 0.0);
    }
    let wounded = survival(&g).needs.stamina;
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 5.0, false, x, y, 0.1, 0.0);
    }
    let after = survival(&g).needs.stamina;
    c.line(wounded == 40.0 && after == 40.0 + needs::KILL_STAMINA && survival(&g).kills == 1 && seen(&g, EventKind::Headshot) == 0, "a kill gives stamina back, a wound does not");
}
