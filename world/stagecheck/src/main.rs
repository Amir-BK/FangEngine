// stagecheck - the checks of scenes (docs/design/scenes.md): the reader of the file, the curve, the lens, and a scene played without a picture.
// Run by tools/check-stage.sh, which gives it world/scenes/*.scene: each of them has to be readable.

use fang::host::Input;
use worldlib::game::Game;
use worldlib::stage::{Lens, M};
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
        t.line(least > 0.97 && most < 1.001, &format!("a camera goes evenly along a path, closed {}: a step is {:.3} to {:.3} of the mean", closed, least, most));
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
    let scene = match stagefile::read(text) {
        Ok(s) => s,
        Err(e) => {
            println!("FAIL  {}", e.join("; "));
            std::process::exit(1);
        }
    };
    let mut g = Game::with_options(6, true, true, false);
    g.stage_island(&scene);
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
    t.line(near(&cam, jeep.0, jeep.1, 8.0) && !near(&cam, jeep.0, jeep.1, 6.0), "and rides with a car");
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

fn main() {
    let mut t = Tally { failures: 0 };
    file(&mut t);
    path(&mut t);
    lens(&mut t);
    play(&mut t);
    player(&mut t);
    zombies(&mut t);
    if t.failures > 0 {
        println!("{} FAILED", t.failures);
        std::process::exit(1);
    }
    println!("ALL PASS");
}
