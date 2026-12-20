// Checks the Rust port of organic-streets.js (examples/worldgen/src/organic_streets.rs) against the original: reads the
// cases of cases.txt, lays out each one and writes the same canonical text as dump.mjs does for the JavaScript.
// Usage: organic-check cases.txt out.txt
// (built from a folder holding main.rs and the two files side by side: Rattle does not take a #[path] out of the crate folder)
#[allow(dead_code)]
mod organic_rng;
#[allow(dead_code)]
mod organic_streets;

use organic_rng::make_rng;
use organic_streets::{class_from_name, class_name, layout_town_streets, Gate, Pt};

fn all_zero(b: &[u8], from: usize) -> bool {
    for i in from..b.len() {
        if b[i] != b'0' {
            return false;
        }
    }
    true
}

// toFixed(6) of JavaScript: no sign on a zero, and a value exactly halfway between two results (1794.7578125) goes up in
// magnitude, where Rust's `{:.6}` goes to the even one.
fn f(v: f64) -> String {
    if v.is_nan() {
        return String::from("NaN");
    }
    if !v.is_finite() {
        return String::from(if v > 0.0 { "Infinity" } else { "-Infinity" });
    }
    let a = v.abs();
    let exact = format!("{:.40}", a);
    let b = exact.as_bytes();
    let mut dot = 0;
    while b[dot] != b'.' {
        dot += 1;
    }
    let mut out: Vec<u8> = Vec::new();
    if b[dot + 7] == b'5' && all_zero(b, dot + 8) {
        // a tie: the digits up to the 6th decimal, plus one in the last place
        for i in 0..dot {
            out.push(b[i]);
        }
        for i in 1..7 {
            out.push(b[dot + i]);
        }
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, b'1');
                break;
            }
            i -= 1;
            if out[i] == b'9' {
                out[i] = b'0';
            } else {
                out[i] += 1;
                break;
            }
        }
        out.insert(out.len() - 6, b'.');
    } else {
        out = format!("{:.6}", a).into_bytes();
    }
    let mut s = String::new();
    if v < 0.0 {
        s.push('-');
    }
    s.push_str(&String::from_utf8(out).unwrap());
    s
}

struct Case {
    name: String,
    seed: String,
    limit: f64,
    urban: f64,
    spokes: i32,
    open_ends: bool,
    gates: Vec<Gate>,
    no_courts: Vec<Pt>,
}

fn num(w: &Vec<&str>, i: usize) -> f64 {
    w[i].parse::<f64>().unwrap()
}

fn parse_cases(text: &str) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.len() == 0 || t.starts_with('#') {
            continue;
        }
        let w: Vec<&str> = t.split_whitespace().collect();
        let mut i = 0;
        let name = String::from(w[i]);
        i += 1;
        let seed = String::from(w[i]);
        i += 1;
        let limit = num(&w, i);
        i += 1;
        let urban = num(&w, i);
        i += 1;
        let spokes = num(&w, i) as i32;
        i += 1;
        let open_ends = w[i] == "1";
        i += 1;
        let ng = num(&w, i) as usize;
        i += 1;
        let mut gates: Vec<Gate> = Vec::new();
        for _ in 0..ng {
            gates.push(Gate::new(num(&w, i), num(&w, i + 1), num(&w, i + 2), num(&w, i + 3), class_from_name(w[i + 4])));
            i += 5;
        }
        let nn = num(&w, i) as usize;
        i += 1;
        let mut no_courts: Vec<Pt> = Vec::new();
        for _ in 0..nn {
            no_courts.push(Pt { x: num(&w, i), y: num(&w, i + 1) });
            i += 2;
        }
        out.push(Case { name: name, seed: seed, limit: limit, urban: urban, spokes: spokes, open_ends: open_ends, gates: gates, no_courts: no_courts });
    }
    out
}

fn dump(c: &Case) -> String {
    let mut rng = make_rng(&c.seed, &["wfc-organic-roadnet"]);
    let net = layout_town_streets(&mut rng, &c.gates, c.limit, c.urban, c.spokes, c.open_ends, &c.no_courts);
    let mut o = String::new();
    o.push_str(&format!("case {}\n", c.name));
    o.push_str(&format!("gates {}\n", net.gates.len()));
    for (i, g) in net.gates.iter().enumerate() {
        o.push_str(&format!("gate {} {} {} {} {} {} {} {}\n", i, f(g.x), f(g.y), f(g.dx), f(g.dy), class_name(g.cls), f(g.a), if g.real { 1 } else { 0 }));
    }
    o.push_str(&format!("streets {}\n", net.streets.len()));
    for (i, s) in net.streets.iter().enumerate() {
        o.push_str(&format!(
            "street {} {} {} {} {} {} {} {} {} {} {}\n",
            i,
            class_name(s.cls),
            f(s.lo),
            f(s.hi),
            if s.dead { 1 } else { 0 },
            s.ends[0],
            s.ends[1],
            s.v,
            f(s.path.length),
            s.path.pts.len(),
            s.cuts.len()
        ));
        for p in s.path.pts.iter() {
            o.push_str(&format!("p {} {}\n", f(p.x), f(p.y)));
        }
        for k in s.cuts.iter() {
            o.push_str(&format!("cut {} {} {}\n", f(net.cuts[*k].s), f(net.cuts[*k].x), f(net.cuts[*k].y)));
        }
    }
    o.push_str(&format!("courts {}\n", net.courts.len()));
    for k in net.courts.iter() {
        o.push_str(&format!("court {} {}\n", f(k.x), f(k.y)));
    }
    o.push_str(&format!("segments {}\n", net.segments.len()));
    for s in net.segments.iter() {
        o.push_str(&format!("seg {} {} {} {} {} {}\n", f(s.x1), f(s.y1), f(s.x2), f(s.y2), f(s.w), class_name(s.cls)));
    }
    o.push_str(&format!("approaches {}\n", net.approaches.len()));
    for s in net.approaches.iter() {
        o.push_str(&format!("app {} {} {} {} {} {}\n", f(s.x1), f(s.y1), f(s.x2), f(s.y2), f(s.w), class_name(s.cls)));
    }
    o.push_str(&format!("frontages {}\n", net.frontages.len()));
    for s in net.frontages.iter() {
        o.push_str(&format!("frontage {} {} {} {} {} {} {} {}\n", f(s.x1), f(s.y1), f(s.x2), f(s.y2), f(s.w), class_name(s.cls), s.side, s.pts.len()));
        for p in s.pts.iter() {
            o.push_str(&format!("fp {} {}\n", f(p.x), f(p.y)));
        }
    }
    o.push_str(&format!("rng {}\n", f(rng.next())));
    o
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let cases = parse_cases(&text);
    let mut out = String::new();
    for c in cases.iter() {
        out.push_str(&dump(c));
    }
    std::fs::write(&args[2], out).unwrap();
}
