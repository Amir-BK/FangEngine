// stagecheck - the checks of scenes (docs/design/scenes.md): the reader of the file, the curve, the lens, a scene played without a picture,
// and the solid letters of titles.
// Run by tools/check-stage.sh, which gives it world/scenes/*.scene: each of them has to be readable.

use fang::math::{cos, sin};
use fang::batch::Batch;
use fang::color::Color;
use fang::host::Input;
use worldlib::game::Game;
use worldlib::letters::{text_batch, width};
use worldlib::stage::{Lens, M};
use worldlib::settle::{self, Block, Field};
use worldlib::stagefile;
use worldlib::stagepath::Path;

struct Tally {
    failures: u32,
}

impl Tally {
    fn line(&mut self, ok: bool, what: &str) {
        println!("{}  {}", if ok { "PASS" } else { "FAIL" }, what);
        if !ok {
            self.failures += 1;
        }
    }
}

const TRIAL: &str = "island film-one km 3
origin airfield
time 10:00
length 40
path strip -400 0, -150 0, 50 0 up 6, 200 0 up 40, 380 60 up 70
path road -60 0, 0 0, 30 6
path round 0 18, 12 18, 12 26, 0 26 closed
vehicle bird plane at -400 0
vehicle jeep suv at -60 0
vehicle van1 van at 60 10 face 90
person pilot in bird seat 0
person driver in jeep seat 0
person walker at 40 -14
person patrol at 0 18
person boards at 52 14
person doomed at 70 -14
person shooter at -20 14 gun rifle
at 0 bird drive strip speed 150 through
at 0 jeep drive road speed 40
at 0 driver leave
at 1 walker walk 52 -14
at 1 patrol walk round
at 1 boards board van1
at 4 shooter fire -20 40 up 1 for 3
at 20 boards leave
at 20 doomed die
shot 2 to 6 at 0 -20 up 3 look jeep lens 50
shot 6 to 9 ride jeep -7 0 2 look jeep lens 24 to 70
";

fn file(t: &mut Tally) {
    let ok = stagefile::read(TRIAL);
    t.line(ok.as_ref().map_or(false, |s| s.people.len() == 7 && s.vehicles.len() == 3 && s.shots.len() == 2 && s.length == 40.0), "a good file is read");
    // each bad line says its number, and they are all said at once
    let bad = "island a km 90\nperson ann at 0\nat 3 nobody walk 1 1\nshot 5 to 2 at 0 0\npath p 1 1\nvehicle v rocket at 0 0\nperson ann2 at 0 0 gun spoon\nhello\nat 1 ann2 drive p speed 3\n";
    match stagefile::read(bad) {
        Ok(_) => t.line(false, "a bad file is refused"),
        Err(e) => {
            for m in e.iter() {
                println!("      {}", m);
            }
            let each = (1..10).all(|n| e.iter().any(|m| m.contains(&format!("line {}:", n))));
            t.line(each, "every bad line is named");
        }
    }
    let twice = stagefile::read("person a at 0 0\nperson a at 1 1\n");
    t.line(twice.is_err(), "a name is there once");
    let over = stagefile::read("shot 0 to 4 at 0 0\nshot 3 to 6 at 0 0\n");
    t.line(over.is_err(), "shots do not overlap");
    t.line(stagefile::read("").is_ok(), "an empty file is no mistake");
    let kept = stagefile::read("weathering 20\n").map_or(None, |s| s.decay);
    let without = stagefile::read("").map_or(Some(1), |s| s.decay);
    t.line(kept == Some(20) && without.is_none() && stagefile::read("weathering 101\n").is_err(), "weathering: 0 to 100, and none without the line");
    for name in std::env::args().skip(1) {
        let read = std::fs::read_to_string(&name).map(|text| stagefile::read(&text));
        let ok = match &read {
            Ok(Ok(_)) => true,
            Ok(Err(e)) => {
                println!("      {}", e.join("; "));
                false
            }
            Err(_) => false,
        };
        t.line(ok, &format!("{} is read", name));
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])).sqrt()
}

fn path(t: &mut Tally) {
    let through = [[0.0, 0.0, 0.0], [1000.0, 0.0, 200.0], [1200.0, 900.0, 0.0], [-300.0, 1500.0, 50.0]];
    for closed in [false, true] {
        let p = Path::through(&through, closed);
        let long = p.length();
        let (mut least, mut most) = (1.0e9f64, 0.0f64);
        for i in 0..400 {
            let d = dist(p.at(long * i as f64 / 400.0), p.at(long * (i + 1) as f64 / 400.0));
            // (the end of a closed one is its beginning)
            least = least.min(d / (long / 400.0));
            most = most.max(d / (long / 400.0));
        }
        t.line(least > 0.97 && most < 1.006, &format!("a camera goes evenly along a path, closed {}: a step is {:.3} to {:.3} of the mean", closed, least, most));
        let worst = through.iter().map(|q| (0..2001).map(|i| dist(p.at(long * i as f64 / 2000.0), *q)).fold(1.0e9, f64::min)).fold(0.0, f64::max);
        t.line(worst < long / 2000.0, &format!("it goes through its points, closed {}", closed));
    }
    let line = Path::through(&[[0.0, 0.0, 0.0], [100.0, 0.0, 0.0]], false);
    t.line((line.length() - 100.0).abs() < 1.0e-6 && dist(line.at(25.0), [25.0, 0.0, 0.0]) < 0.01, "two points are a straight line");
    let same = Path::through(&[[5.0, 5.0, 0.0], [5.0, 5.0, 0.0]], false);
    t.line(same.length() == 0.0 && dist(same.at(3.0), [5.0, 5.0, 0.0]) == 0.0, "two equal points are a place");
}

fn lens(t: &mut Tally) {
    // the known angles of a full frame camera, across the picture
    for (mm, degrees) in [(24.0, 73.74), (35.0, 54.43), (50.0, 39.60), (200.0, 10.29)] {
        for aspect in [16.0f32 / 9.0, 2.39] {
            let l = Lens { mm: mm, blur: 0.0, focus: 0.0 };
            let up = l.fov_y(aspect);
            let across = 2.0 * fang::math::atan2(fang::math::tan(up * 0.5) * aspect, 1.0) * 57.29578;
            t.line((across - degrees).abs() < 0.05, &format!("a {} mm lens sees {:.2} degrees across at {:.2} to 1", mm, across, aspect));
        }
    }
}

fn start(text: &str) -> Game {
    start_in(text, false)
}

// `whole`: with the sea, the roads and the places of the island.
fn start_in(text: &str, whole: bool) -> Game {
    let scene = match stagefile::read(text) {
        Ok(s) => s,
        Err(e) => {
            println!("FAIL  {}", e.join("; "));
            std::process::exit(1);
        }
    };
    let mut g = Game::with_options(6, true, true, whole);
    g.stage_island(&scene);
    if whole {
        g.set_sea(true);
        g.set_roads(true);
        g.set_rivers(true);
        g.world.set_rich(true); // as it is filmed: gardens, street furniture, the tall woods
        g.world.set_forest(true);
    }
    g.npcs_on = true;
    g.enable_survival();
    if let Err(e) = g.begin_stage(scene) {
        println!("FAIL  {}", e);
        std::process::exit(1);
    }
    g
}

// What told_line says of a unit: metres of the scene, and the rest.
fn unit(line: &str, name: &str) -> (f64, f64, String) {
    for part in line.split("; ") {
        let w: Vec<&str> = part.split(' ').collect();
        if w.len() >= 3 && w[0] == name {
            return (w[1].parse().unwrap_or(1.0e9), w[2].parse().unwrap_or(1.0e9), w[3..].join(" "));
        }
    }
    (1.0e9, 1.0e9, String::new())
}

fn near(u: &(f64, f64, String), x: f64, y: f64, within: f64) -> bool {
    ((u.0 - x) * (u.0 - x) + (u.1 - y) * (u.1 - y)).sqrt() < within
}

fn play(t: &mut Tally) {
    let mut g = start(TRIAL);
    let step = Input::idle(0.05);
    let mut told: Vec<String> = Vec::new();
    let mut fovs: Vec<f32> = Vec::new();
    let (mut rounds, mut far, mut worst) = (0u32, 0.0f64, 0.0f64);
    let mut last = (0.0, 0.0);
    for f in 0..(60 + 40 * 20) {
        let had = rifle(&g);
        g.update(&step);
        g.update_horde(&step);
        if rifle(&g) < had {
            rounds += 1;
        }
        if f < 60 {
            continue;
        }
        let line = match &g.stage {
            Some(s) => s.told_line(&g),
            None => String::new(),
        };
        let bird = unit(&line, "bird");
        if f > 61 {
            // nothing jumps: 150 km/h is 2.1 m in a step
            worst = worst.max(((bird.0 - last.0) * (bird.0 - last.0) + (bird.1 - last.1) * (bird.1 - last.1)).sqrt());
        }
        last = (bird.0, bird.1);
        let p = unit(&line, "patrol");
        far = far.max((p.0 - 6.0).abs().max((p.1 - 22.0).abs()));
        fovs.push(g.fov());
        told.push(line);
    }
    let at = |seconds: f64, name: &str| unit(&told[((seconds * 20.0) as usize).min(told.len() - 1)], name);
    t.line(near(&at(0.0, "walker"), 40.0, -14.0, 0.5), "a person stands where the file says");
    t.line(near(&at(39.0, "walker"), 52.0, -14.0, 1.2), "it walks to its place and stops there");
    let (a, b) = (at(3.0, "walker"), at(7.0, "walker"));
    let pace = (b.0 - a.0) / 4.0;
    t.line(pace > 1.0 && pace < 2.0, &format!("at the pace of a walk: {:.1} m/s", pace));
    t.line(near(&at(12.0, "jeep"), 30.0, 6.0, 0.3) && at(12.0, "jeep").2 == "0 km/h", "a car stops at the end of its path");
    let out = at(16.0, "driver");
    t.line(at(5.0, "driver").2 == "in jeep seat 0" && out.2.is_empty() && near(&out, 30.0, 6.0, 3.0), "who is to leave waits until the car stands");
    t.line(at(15.0, "boards").2 == "in van1 seat 0", "somebody gets into a car");
    t.line(at(25.0, "boards").2.is_empty() && near(&at(25.0, "boards"), 60.0, 10.0, 3.0), "and out again");
    t.line(far < 9.0 && !near(&at(20.0, "patrol"), at(28.0, "patrol").0, at(28.0, "patrol").1, 3.0), &format!("a patrol goes round and round, {:.1} m at most from the middle", far));
    t.line(at(39.0, "doomed").2 != "" && at(19.0, "doomed").2.is_empty(), "who is told to die does");
    t.line(rounds > 1, &format!("a rifle is fired {} times", rounds));
    t.line(at(39.0, "bird").0 > 380.0, "an aeroplane flies through the end of its path");
    t.line(worst < 2.4, &format!("and never jumps: {:.1} m in a step at most", worst));
    let cam = at(4.0, "camera");
    t.line(near(&cam, 0.0, -20.0, 0.1) && cam.2 == "up 3.0", "the camera is where its shot says");
    let (jeep, cam) = (at(8.0, "jeep"), at(8.0, "camera"));
    t.line(near(&cam, jeep.0, jeep.1, 8.0) && !near(&cam, jeep.0, jeep.1, 6.0), &format!("and rides with a car: {:.1} {:.1} from {:.1} {:.1}", cam.0, cam.1, jeep.0, jeep.1));
    t.line(fovs[125] > fovs[175], "the lens gets longer in a zoom");
    // the same again
    let mut h = start(TRIAL);
    let mut same = true;
    for f in 0..(60 + 12 * 20) {
        h.update(&step);
        h.update_horde(&step);
        if f >= 60 && f % 20 == 0 {
            same = same && h.stage.as_ref().map_or(false, |s| s.told_line(&h) == told[f - 60]);
        }
    }
    t.line(same, "the same file gives the same scene");
}

fn rifle(g: &Game) -> u32 {
    let mut n = 0;
    if let Some(s) = &g.survival {
        for p in s.npcs.list.iter() {
            n += p.hands.loaded.iter().map(|k| *k as u32).sum::<u32>();
        }
    }
    n
}

// A scene with somebody who plays: outside of the shots the eyes are his.
fn player(t: &mut Tally) {
    let mut g = start("island film-one km 3\norigin airfield\nlength 6\nplayer at 0 0 face 0 gun pistol\nshot 1 to 3 at 0 -20 up 3 look 0 0 lens 85\n");
    let step = Input::idle(0.05);
    let mut mine = Vec::new();
    for f in 0..(60 + 5 * 20) {
        g.update(&step);
        g.update_horde(&step);
        if f >= 60 {
            mine.push(g.char_mode);
        }
    }
    t.line(mine[10] && !mine[40] && mine[80], "a player has his eyes back after a shot");
    let there = g.stage.as_ref().map_or(false, |s| s.played()) && g.character_visible();
    t.line(there && M > 33.0, "and is there to be seen");
}

// Zombies are where the file says though the camera is far off, and those who fight them win.
fn zombies(t: &mut Tally) {
    let mut g = start("island film-one km 3\norigin airfield\nlength 30\nzombies 4 at 30 0 within 3\nperson ann at 0 0 gun rifle level elite\nat 10 ann fire zombies\nshot 0 to 9 at -900 0 up 40 look 0 0\nshot 9 to 30 at 0 -20 up 3 look 0 0\n");
    let step = Input::idle(0.05);
    let (mut before, mut least) = (0, 99);
    for f in 0..(60 + 30 * 20) {
        g.update(&step);
        g.update_horde(&step);
        let up = g.survival.as_ref().map_or(0, |s| s.foes.list.iter().filter(|z| z.alive()).count());
        if f == 60 + 9 * 20 {
            before = up;
        }
        least = least.min(up);
    }
    t.line(before == 4, "zombies stay in the scene while the camera is 900 m away");
    t.line(least == 0, &format!("and are shot when somebody fires at them: {} are left", least));
}

// What people do on their way: they back off and shoot, stay low, strike, and nothing hurts who is `tough`; the horde comes when it is told, and a
// car goes through it.
fn action(t: &mut Tally) {
    let step = Input::idle(0.05);
    let mut g = start("island film-one km 3\norigin airfield\nlength 30\nzombies 6 at 24 0 within 3\nperson ann at 0 0 gun rifle level elite tough\nperson bo at 0 30 with machete tough\nat 0 zombies hunt ann\nat 0.5 ann walk -20 0 fire zombies\nat 0 bo hold low\nat 2 bo draw machete\nat 12 zombies hunt bo\nat 12 bo strike zombies\nshot 0 to 30 at 0 -20 up 3 look 0 0\n");
    let (mut backs, mut low, mut shots) = (true, 0.0f64, rifle(&g));
    let mut fired = 0;
    let mut least = 99;
    for f in 0..(60 + 30 * 20) {
        g.update(&step);
        g.update_horde(&step);
        if let Some(s) = &g.survival {
            let n = &s.npcs.list[0];
            if f > 60 + 40 && f < 60 + 80 {
                // (its steps against the way it looks)
                let (p, was) = (n.place(), n.before.place());
                let ahead = -(p[0] - was[0]) * (sin(n.look) as f64) - (p[1] - was[1]) * (cos(n.look) as f64);
                backs = backs && ahead < -0.5;
            }
            if f == 60 + 30 {
                low = s.npcs.list[1].crouch;
            }
            least = least.min(s.foes.list.iter().filter(|z| z.alive()).count());
        }
        let now = rifle(&g);
        fired += (now < shots) as u32;
        shots = now;
    }
    t.line(backs, "who is told to walk and fire backs off with the eyes on the mark");
    t.line(fired > 2, &format!("and shoots on the way: {} shots", fired));
    t.line(low > 0.9, "low is crouched");
    t.line(least == 0, &format!("the horde comes when it is told, and falls to a gun and a machete: {} left", least));
    let whole = g.survival.as_ref().map_or(false, |s| s.npcs.list.iter().all(|n| !n.dead && n.needs.health > 99.0));
    t.line(whole, "nothing hurts who is tough");
    let mut g = start("island film-one km 3\norigin airfield\nlength 12\nzombies 8 at 40 0 within 2\nvehicle v pickup at 0 0\npath ahd 0 0, 90 0\nat 0 v drive ahd speed 60 through\nshot 0 to 12 at 30 -20 up 3 look 30 0\n");
    let mut left = 99;
    for _ in 0..(60 + 10 * 20) {
        g.update(&step);
        g.update_horde(&step);
        left = g.survival.as_ref().map_or(99, |s| s.foes.list.iter().filter(|z| z.alive()).count());
    }
    t.line(left < 6, &format!("a car goes through a horde: {} of 8 are up", left));
    let bad = worldlib::stagefile::read("person ann at 0 0\nlength 5\nat 0 ann sprint 9 0 fire zombies\n");
    t.line(bad.is_err(), "who sprints cannot be told to fire");
}

// The solid letters of titles (worldlib letters.rs): every glyph is closed, its front flat and nowhere doubled.
fn letters(t: &mut Tally) {
    const ALL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:;!?-+/&'\"()%";
    const DEEP: f32 = 0.3;
    let names = ["no glyph is empty, and its width is more than 0", "every triangle has an area and a normal of length 1", "it is closed: each edge is shared by two triangles, one each way", "its volume is more than 0", "seen along z the front is as large as the back", "the front is as large as the outline, within 2 %", "no two faces of the front lie on one another, and none looks back"];
    let mut bad: Vec<String> = Vec::new();
    for _ in names.iter() {
        bad.push(String::new());
    }
    for c in ALL.chars() {
        let text = c.to_string();
        let m = text_batch(&text, DEEP, Color::WHITE, Color::GRAY);
        let mut ok = [m.triangle_count() > 0 && width(&text) > 0.0, true, true, true, true, true, true];
        // corners at one place are one corner
        let mut same: Vec<u32> = Vec::new();
        for i in 0..m.positions.len() {
            let p = m.positions[i];
            let mut first = i;
            for j in 0..i {
                let q = m.positions[j];
                if q.x == p.x && q.y == p.y && q.z == p.z {
                    first = j;
                    break;
                }
            }
            same.push(first as u32);
        }
        let mut edges: Vec<(u32, u32)> = Vec::new();
        let (mut volume, mut front, mut back) = (0.0f32, 0.0f32, 0.0f32);
        let mut rear: Vec<(u32, u32)> = Vec::new(); // the edges of the back
        for k in 0..m.triangle_count() {
            let i = [m.indices[k * 3] as usize, m.indices[k * 3 + 1] as usize, m.indices[k * 3 + 2] as usize];
            let (a, b, d) = (m.positions[i[0]], m.positions[i[1]], m.positions[i[2]]);
            let n = (b - a).cross(d - a);
            let unit = m.normals[k].length();
            ok[1] = ok[1] && n.length() > 1.0e-7 && unit > 0.999 && unit < 1.001;
            volume += a.dot(b.cross(d)) / 6.0;
            if n.z > 0.0 {
                front += n.z * 0.5;
            } else {
                back -= n.z * 0.5;
            }
            let flat = a.z == -DEEP * 0.5 && b.z == a.z && d.z == a.z;
            ok[6] = ok[6] && (flat || n.z >= 0.0);
            for e in 0..3 {
                let edge = (same[i[e]], same[i[(e + 1) % 3]]);
                edges.push(edge);
                if flat {
                    rear.push(edge);
                }
            }
        }
        edges.sort_by(|a, b| a.cmp(b));
        for k in 0..edges.len() {
            let (a, b) = edges[k];
            let twice = k > 0 && edges[k - 1] == edges[k];
            ok[2] = ok[2] && a != b && !twice && edges.binary_search_by(|e| e.cmp(&(b, a))).is_ok();
        }
        ok[3] = volume > 0.0;
        ok[4] = front > 0.0 && (front - back).abs() < 0.001 * back;
        // the outline: the edges of the back that only one of its triangles has
        rear.sort_by(|a, b| a.cmp(b));
        let mut lines: Vec<[f32; 4]> = Vec::new();
        for (a, b) in rear.iter() {
            if rear.binary_search_by(|e| e.cmp(&(*b, *a))).is_err() {
                let (p, q) = (m.positions[*a as usize], m.positions[*b as usize]);
                lines.push([p.x, p.y, q.x, q.y]);
            }
        }
        let (area, doubled) = sample(&m, &lines);
        ok[5] = area > 0.0 && (front - area).abs() < 0.02 * area;
        ok[6] = ok[6] && doubled == 0;
        for i in 0..names.len() {
            if !ok[i] {
                bad[i].push(c);
            }
        }
    }
    for i in 0..names.len() {
        let wrong = if bad[i].is_empty() { String::new() } else { format!(": not {}", bad[i]) };
        t.line(bad[i].is_empty(), &format!("letters: {}{}", names[i], wrong));
    }
    // two letters that are moved together must not run into one another
    let mut into = String::new();
    for pair in "AT AV AW AY TA VA WA YA LT LV LW LY L' FA PA F. F, P. P, T. T, V. V, Y. Y, TO OT TC YO OY VO OV AC AG AO OA KO RT".split(' ') {
        let m = text_batch(pair, DEEP, Color::WHITE, Color::GRAY);
        if sample(&m, &[]).1 > 0 {
            into.push_str(pair);
            into.push(' ');
        }
    }
    t.line(into.is_empty(), &format!("letters: no kerned pair overlaps {}", into));
    let space = text_batch("  ", DEEP, Color::WHITE, Color::GRAY);
    t.line(space.triangle_count() == 0 && width("") == 0.0 && width("A A") > width("AA") && width("a~b") == width("A B"), "letters: a space, and what is not known, is room");
    let title = text_batch("Fang Engine", DEEP, Color::WHITE, Color::GRAY);
    let (mut lo, mut hi) = (0.0f32, 0.0f32);
    for p in title.positions.iter() {
        lo = lo.min(p.x);
        hi = hi.max(p.x);
    }
    let wide = width("FANG ENGINE");
    t.line((hi + lo).abs() < 0.001 && (hi - lo - wide).abs() < 0.001, &format!("letters: a line is centred and as wide as it says, {} triangles", title.triangle_count()));
}

// Looks at 200 by 200 places across the batch: the area inside `lines` (even and odd crossings), and at how many places
// more than one front face is seen.
fn sample(m: &Batch, lines: &[[f32; 4]]) -> (f32, u32) {
    const N: usize = 200;
    let (mut x0, mut x1, mut y0, mut y1) = (1.0e9f32, -1.0e9f32, 1.0e9f32, -1.0e9f32);
    for p in m.positions.iter() {
        x0 = x0.min(p.x);
        x1 = x1.max(p.x);
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
    }
    let (dx, dy) = ((x1 - x0) / N as f32, (y1 - y0) / N as f32);
    let mut seen: Vec<u8> = Vec::new();
    for _ in 0..N * N {
        seen.push(0);
    }
    let mut doubled = 0;
    for k in 0..m.triangle_count() {
        if m.normals[k].z <= 0.0 {
            continue;
        }
        let a = m.positions[m.indices[k * 3] as usize];
        let b = m.positions[m.indices[k * 3 + 1] as usize];
        let c = m.positions[m.indices[k * 3 + 2] as usize];
        let column = |x: f32| (((x - x0) / dx) as usize).min(N - 1);
        let row = |y: f32| (((y - y0) / dy) as usize).min(N - 1);
        for j in row(a.y.min(b.y).min(c.y))..row(a.y.max(b.y).max(c.y)) + 1 {
            for i in column(a.x.min(b.x).min(c.x))..column(a.x.max(b.x).max(c.x)) + 1 {
                let (x, y) = (x0 + (i as f32 + 0.5) * dx, y0 + (j as f32 + 0.5) * dy);
                let side = |p: fang::math::Vec3, q: fang::math::Vec3| (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x);
                if side(a, b) > 1.0e-6 && side(b, c) > 1.0e-6 && side(c, a) > 1.0e-6 {
                    if seen[j * N + i] == 1 {
                        doubled += 1;
                    }
                    seen[j * N + i] = seen[j * N + i].saturating_add(1);
                }
            }
        }
    }
    let mut inside = 0u32;
    for j in 0..N {
        let y = y0 + (j as f32 + 0.5) * dy;
        for i in 0..N {
            let x = x0 + (i as f32 + 0.5) * dx;
            let mut odd = false;
            for l in lines.iter() {
                if (l[1] > y) != (l[3] > y) && x < l[0] + (l[2] - l[0]) * (y - l[1]) / (l[3] - l[1]) {
                    odd = !odd;
                }
            }
            if odd {
                inside += 1;
            }
        }
    }
    (inside as f32 * dx * dy, doubled)
}

// The hour and the sky, a boat, a bicycle, somebody who jumps, letters, and what the console is asked for.
fn more(t: &mut Tally) {
    let mut g = start_in("island film-one km 3\norigin airfield\ntime 23:00\nweather clear\nlength 40\npath sail village 180 -40, village 190 20, village 170 60\npath over -500 0 up 420, 500 0 up 420\npath street -30 0, 0 0, 20 5, 30 25\nvehicle tub motorboat at village 180 -40\nvehicle an plane at -500 0 up 420\nvehicle bike bicycle at -30 0\nperson pat in tub seat 0\nperson joe in an seat 1\nperson rob in bike\ntext \"HELLO, WORLD\" at 0 0 up 2 high 4 from 1 to 9 rise 2\nat 0 an drive over speed 160 through\nat 0 bike drive street speed 45 through\nat 0 tub drive sail speed 30\nat 0 time 02:00 over 10\nat 2 weather storm\nat 2 joe jump open 250 to 0 0\nat 3 do place bench {10 0} turn {face 90}\nat 3 clouds 9\nshot 0 to 40 at 0 -20 up 3 look 0 0\n", true);
    let step = Input::idle(0.05);
    let (mut told, mut hours, mut asked): (Vec<String>, Vec<(f64, u32)>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    let mut lean = 0.0f64;
    let mut haste = 0.0f64;
    let day = g.survival.as_ref().map_or(0, |s| s.clock.day);
    for f in 0..(60 + 40 * 20) {
        g.update(&step);
        g.update_horde(&step);
        if f < 60 {
            continue;
        }
        let line = match g.stage.as_mut() {
            Some(s) => {
                asked.append(&mut s.wants);
                haste = haste.max(s.haste());
                for v in s.convoy.rolling.iter().filter(|v| v.kind == worldlib::fleet::BIKE) {
                    lean = lean.max(v.roll);
                }
                String::new()
            }
            None => String::new(),
        };
        told.push(g.stage.as_ref().map_or(line, |s| s.told_line(&g)));
        hours.push(g.survival.as_ref().map_or((0.0, 0), |s| (s.clock.hour, s.clock.day)));
    }
    let even = (1..200).all(|k| {
        let d = hours[k].0 - hours[k - 1].0;
        let d = if d < 0.0 { d + 24.0 } else { d };
        d >= 0.0 && d < 0.05
    });
    t.line(even && (hours[205].0 - 2.0).abs() < 0.02 && hours[205].1 == day + 1, &format!("the hour glides over midnight: {:.2} on the next day", hours[205].0));
    t.line(g.skies.as_ref().map_or(false, |s| s.word() == "storm" && s.rain > 0.9), "the weather becomes another");
    t.line(haste > 8.9, "the clouds go faster");
    let at = |seconds: usize, name: &str| unit(&told[seconds * 20], name);
    t.line(at(1, "joe").2 == "in an seat 1" && at(4, "joe").2 == "falls" && at(12, "joe").2 == "under its canopy", "somebody jumps, falls and opens a parachute");
    let end = told.iter().skip(80).position(|l| { let u = unit(l, "joe"); u.2.is_empty() && u.0 < 1.0e8 });
    t.line(end.map_or(true, |k| k > 120), "and is not down at once");
    t.line(at(12, "pat").2 == "in tub seat 0" && at(12, "tub").0.hypot(at(12, "tub").1) > 1.0 && at(7, "tub").2 == "30 km/h", "a boat sails its way with somebody in it");
    t.line(lean > 0.0 && lean < 0.2 && near(&at(6, "bike"), 30.0, 25.0, 45.0), &format!("a bicycle leans a little to the right in a turn to the right ({:.2})", lean));
    let w: Vec<&str> = asked.iter().flat_map(|l| l.split_whitespace()).collect();
    t.line(asked.len() == 1 && w.len() == 6 && w[0] == "place" && w[2].parse::<f64>().is_ok() && w[3].parse::<f64>().is_ok() && w[5].parse::<f64>().map_or(false, |d| d >= 0.0 && d < 360.0), &format!("the console is asked in its own units: {}", asked.join("; ")));
    t.line(g.stage.as_ref().map_or(false, |s| s.scene.texts.len() == 1 && s.scene.texts[0].text == "HELLO, WORLD"), "words in quotes are one, with their comma");
    for bad in ["text HELLO at 0 0", "at 1 do", "at 1 do place bench {1", "at 1 time 25:00", "origin nowhere", "person port at 0 0", "vehicle b bicycle at 0 0 paint 7"] {
        t.line(stagefile::read(bad).is_err(), &format!("refused: {}", bad));
    }
}

// `--camera FILE ...`: plays scenes without a picture, 50 frames a second, and says of each shot how low over the ground the camera comes and how
// much it trembles: how far a frame's place is from the smooth curve through the two before and the two after it, as it is drawn, in the
// worst half second.
fn cameras(t: &mut Tally) {
    for name in std::env::args().skip(2) {
        let text = match std::fs::read_to_string(&name) {
            Ok(s) => s,
            Err(_) => {
                t.line(false, &format!("{} is read", name));
                continue;
            }
        };
        let short = name.rsplit('/').next().unwrap_or("").to_string();
        let mut g = start_in(&text, true);
        watch(t, &mut g, &short);
    }
}

fn watch(t: &mut Tally, g: &mut Game, name: &str) {
    let step = Input::idle(0.02);
    let (shots, length) = g.stage.as_ref().map_or((Vec::new(), 0.0), |s| (s.scene.shots.clone(), s.scene.length));
    let mut seen: Vec<Vec<([f64; 3], [f64; 3], f64)>> = vec![Vec::new(); shots.len()];
    for _ in 0..(60 + (length * 50.0) as usize) {
        g.update(&step);
        g.update_horde(&step);
        let (time, way) = match g.stage.as_ref().and_then(|s| s.picture().map(|p| (s.time, p.1))) {
            Some(p) => p,
            None => continue,
        };
        if time <= 0.0 {
            continue;
        }
        if let Some(k) = shots.iter().position(|s| time >= s.from && time < s.to) {
            let at = [g.cam_pos.x as f64 * 100.0 + g.ox, g.cam_pos.z as f64 * 100.0 + g.oy, g.cam_pos.y as f64 * 100.0];
            let l = (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
            let over = at[2] - g.world.footing(at[0], at[1]).max(g.world.water(at[0], at[1]));
            seen[k].push((at, [way[0] / l, way[1] / l, way[2] / l], over));
        }
    }
    for (k, s) in seen.iter().enumerate() {
        let low = s.iter().map(|p| p.2).fold(1.0e9, f64::min) * 0.03;
        let (mut place, mut turn) = (0.0f64, 0.0f64);
        let mut each: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
        for i in 4..s.len() {
            for which in 0..2 {
                let mut d = 0.0;
                for c in 0..3 {
                    let v = |j: usize| if which == 0 { s[i - j].0[c] } else { s[i - j].1[c] };
                    let e = (v(4) - 4.0 * v(3) + 6.0 * v(2) - 4.0 * v(1) + v(0)) / 6.0;
                    d += e * e;
                }
                each[which].push(d);
            }
        }
        for (which, most) in [(0, &mut place), (1, &mut turn)] {
            for half in each[which].windows(25) {
                *most = most.max((half.iter().fold(0.0, |a: f64, x| a + x) / 25.0).sqrt());
            }
        }
        let (mm, bend) = (place * 30.0, turn * 57295.78);
        t.line(low > 0.1 && mm < 1.5 && bend < 15.0, &format!("{} shot {}: at the lowest {:.1} m over the ground, trembles {:.2} mm and {:.1} thousandths of a degree", name, k + 1, low, mm, bend));
    }
}

// `--things FILE X Y R`: what stands within R metres of a place of the scene: houses, and what a car can go through; in the scene's metres and degrees.
fn things() {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let n = |i: usize| a.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let text = std::fs::read_to_string(&a[0]).unwrap_or_default();
    let mut g = start_in(&text, true);
    for l in g.stage.as_ref().map_or(Vec::new(), |s| s.things(&mut g.world, n(1), n(2), n(3))) {
        println!("{}", l);
    }
    g.update(&Input::idle(0.02));
}

// Letters on uneven ground, a car through a fence, and an aircraft into a house.
fn harm(t: &mut Tally) {
    let mut hills = |x: f64, z: f64| 0.08 * x - 0.05 * z + 5.0 * fang::math::sin((x * 0.02) as f32) as f64;
    let field = Field::new([0.0, 0.0], 900.0, 12.0, &mut hills);
    let mut blocks: Vec<Block> = Vec::new();
    for i in 0..7 {
        blocks.push(Block { foot: [(i as f64 - 3.0) * 82.0, 0.0, 0.0], half: [36.0, 50.0, 18.0], right: [1.0, 0.0, 0.0], front: [0.0, 0.0, 1.0] });
    }
    let deep = blocks.iter().map(|b| settle::sunk(&settle::stand(b, &field), b.half, &field)).fold(-1.0e9, f64::max);
    t.line(deep < 1.5, &format!("a standing letter is not in the ground: {:.2} at most, of 100 high", deep));
    for loose in [0.0, 0.5] {
        let tracks = settle::drop(&blocks, &field, 250.0, loose, 0.14, 327.0, 7);
        if loose == 0.0 {
            let up = tracks.iter().filter(|k| settle::axes(k.poses[k.poses.len() - 1].turn)[1][1] > 0.8).count();
            t.line(up * 2 > blocks.len(), &format!("let go straight most stay on their feet: {} of {}", up, blocks.len()));
        }
        let same = settle::drop(&blocks, &field, 250.0, loose, 0.14, 327.0, 7);
        let (mut deep, mut high) = (-1.0e9f64, -1.0e9f64);
        for (k, b) in tracks.iter().zip(blocks.iter()) {
            let p = k.poses[k.poses.len() - 1];
            let in_it = settle::sunk(&p, b.half, &field);
            deep = deep.max(in_it);
            high = high.max(-in_it);
        }
        let seconds = tracks.iter().map(|k| k.poses.len()).max().unwrap_or(0) as f64 / 60.0;
        t.line(deep < 3.0 && high < 60.0 && seconds > 1.0 && seconds < 12.5, &format!("let go they come to rest on it, loose {}: {:.2} in it, {:.2} over it, after {:.1} s", loose, deep, high, seconds));
        let end = |v: &Vec<settle::Track>| v.iter().map(|k| k.poses[k.poses.len() - 1].at[0]).fold(0.0, |a: f64, x| a + x);
        t.line(end(&tracks) == end(&same), "and fall the same way each time");
    }
}

// An aircraft that comes down on its skids goes up there and then: not when its middle is in the ground. What is left lies on its belly.
fn crash(t: &mut Tally) {
    let mut g = start_in("island dead-signal km 10\norigin airfield\nweather clear\nlength 8\npath down 0 0 up 12, 20 0 up 6, 40 0 up 0.5, 60 0 up -6\nvehicle heli helicopter at 0 0 up 12\nat 0 heli drive down speed 40\nat 1 heli crash\nshot 0 to 8 at 20 -30 up 2 look 20 0\n", true);
    let step = Input::idle(0.02);
    let (mut struck, mut low, mut end) = (1.0e9f64, 1.0e9f64, 0.0f64);
    let mut before = 1.0e9f64;
    for f in 0..(60 + 8 * 50) {
        g.update(&step);
        g.update_horde(&step);
        if f < 60 {
            continue;
        }
        let (hits, at) = match &g.stage {
            Some(s) => (s.struck.len(), s.convoy.rolling.iter().find(|v| v.kind == worldlib::fleetair::HELICOPTER).map(|v| [v.x, v.y, v.z])),
            None => (0, None),
        };
        if let Some(p) = at {
            let over = (p[2] - g.world.footing(p[0], p[1])) / 33.33;
            if hits > 0 && struck > 1.0e8 {
                struck = before.min(over);
            }
            before = over;
            low = low.min(over);
            end = over;
        }
    }
    t.line(struck < 3.0 && struck > 0.8 && low > 0.2 && end < struck - 0.3, &format!("a helicopter goes up when its skids touch: its middle {:.2} m up, then {:.2} m, never under {:.2} m", struck, end, low));
}

fn main() {
    if std::env::args().nth(1).map_or(false, |a| a == "--things") {
        things();
        return;
    }
    if std::env::args().nth(1).map_or(false, |a| a == "--camera") {
        let mut t = Tally { failures: 0 };
        cameras(&mut t);
        std::process::exit(if t.failures > 0 { 1 } else { 0 });
    }
    let mut t = Tally { failures: 0 };
    file(&mut t);
    path(&mut t);
    lens(&mut t);
    play(&mut t);
    player(&mut t);
    zombies(&mut t);
    action(&mut t);
    more(&mut t);
    letters(&mut t);
    harm(&mut t);
    crash(&mut t);
    if t.failures > 0 {
        println!("{} FAILED", t.failures);
        std::process::exit(1);
    }
    println!("ALL PASS");
}
