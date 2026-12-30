// island_map - a picture of an island and what is on it: island_map [NAME [KM]] writes island.ppm and prints its towns and the first hours' weather.

use std::io::Write;

use worldgen::land::{Kind, Land, Size};
use worldgen::weather::WORDS;

const SIDE: usize = 600;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name = if args.len() > 1 { args[1].clone() } else { "dead-signal".to_string() };
    let km = if args.len() > 2 { args[2].parse::<f64>().unwrap_or(3.0) } else { 3.0 };
    let mut land = Land::island(&name, km);

    let half = km * 1000.0 * 1.1;
    let step = 2.0 * half / (SIDE as f64);
    let mut picture = vec![0u8; SIDE * SIDE * 3];
    let mut top = 0.0f64;
    for j in 0..SIDE {
        let mut left = 0.0; // the height of the point to the west, for the light on the slopes
        for i in 0..SIDE {
            let x = -half + (i as f64 + 0.5) * step;
            let y = -half + (j as f64 + 0.5) * step;
            // far out there is only sea
            let c = if land.shore(x, y) < -60.0 {
                left = 0.0;
                [52.0, 88.0, 124.0]
            } else {
                let s = land.at(x, y);
                top = top.max(s.height);
                let light = (1.0 + (s.height - left) / step * 1.6).max(0.6).min(1.35);
                left = s.height;
                let ground = if s.water.is_some() {
                    [74.0, 118.0, 152.0]
                } else if s.road < 6.0 {
                    [196.0, 186.0, 160.0]
                } else if s.forest {
                    [74.0, 104.0, 66.0]
                } else if s.swamp {
                    [118.0, 126.0, 84.0]
                } else {
                    [142.0, 160.0, 98.0]
                };
                if s.water.is_some() { ground } else { [ground[0] * light, ground[1] * light, ground[2] * light] }
            };
            for k in 0..3 {
                picture[(j * SIDE + i) * 3 + k] = c[k].max(0.0).min(255.0) as u8;
            }
        }
    }
    // the roads again, as lines: some are narrower than a pixel
    for road in land.roads() {
        let c: [u8; 3] = match road.kind {
            Kind::Highway => [236, 196, 110],
            Kind::Country => [226, 216, 190],
            Kind::Gravel | Kind::Track => [176, 158, 124],
        };
        for n in 1..road.points.len() {
            line(&mut picture, road.points[n - 1], road.points[n], half, step, c);
        }
    }
    for r in land.runways() {
        line(&mut picture, r.a, r.b, half, step, [40, 40, 44]);
    }

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(format!("P6\n{} {}\n255\n", SIDE, SIDE).as_bytes());
    out.extend_from_slice(&picture);
    let written = std::fs::File::create("island.ppm").and_then(|mut f| f.write_all(&out));
    if written.is_err() {
        println!("island.ppm cannot be written here");
    }

    println!("{}: {} km, the highest point seen {:.0} m, {} roads, {} runways", name, km, top, land.roads().len(), land.runways().len());
    for p in land.places() {
        let size = match p.size {
            Size::Hamlet => "hamlet",
            Size::Village => "village",
            Size::Town => "town",
        };
        println!("{:>7} {:>7}  {:<7} {}", p.x.round(), p.y.round(), size, p.name);
    }
    for quarter in 0..8 {
        let (w, wind) = land.weather((quarter as f64) * 900.0);
        println!("after {:>3} min: {}, wind {:.2}", quarter * 15, WORDS[w.spell as usize], wind.strength);
    }
}

fn line(picture: &mut Vec<u8>, a: [f64; 2], b: [f64; 2], half: f64, step: f64, c: [u8; 3]) {
    let (ax, ay) = ((a[0] + half) / step, (a[1] + half) / step);
    let (bx, by) = ((b[0] + half) / step, (b[1] + half) / step);
    let n = ((bx - ax).abs().max((by - ay).abs()).ceil() as usize).max(1);
    for i in 0..n + 1 {
        let t = (i as f64) / (n as f64);
        let (x, y) = (ax + (bx - ax) * t, ay + (by - ay) * t);
        if x >= 0.0 && y >= 0.0 && x < SIDE as f64 && y < SIDE as f64 {
            let k = ((y as usize) * SIDE + (x as usize)) * 3;
            for q in 0..3 {
                picture[k + q] = c[q];
            }
        }
    }
}
