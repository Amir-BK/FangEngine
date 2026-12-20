// Checks organic_rng's js_sin / js_cos / js_atan2 / js_hypot against results recorded from node (mathgen.mjs).
#[allow(dead_code)]
mod organic_rng;
use organic_rng::{js_atan2, js_cos, js_hypot, js_sin};
use std::fs;

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = fs::read_to_string(path).unwrap();
    let mut bad = [0usize; 4];
    let mut tot = [0usize; 4];
    let mut worst = [0f64; 4];
    for line in text.lines() {
        let p: Vec<&str> = line.split(' ').collect();
        let a = f64::from_bits(u64::from_str_radix(p[1], 16).unwrap());
        let b = f64::from_bits(u64::from_str_radix(p[2], 16).unwrap());
        let r = f64::from_bits(u64::from_str_radix(p[3], 16).unwrap());
        let (k, g) = match p[0] {
            "s" => (0, js_sin(a)),
            "c" => (1, js_cos(a)),
            "a" => (2, js_atan2(a, b)),
            _ => (3, js_hypot(a, b)),
        };
        tot[k] += 1;
        if g.to_bits() != r.to_bits() {
            bad[k] += 1;
            let d = (g - r).abs();
            if d > worst[k] {
                worst[k] = d;
            }
        }
    }
    let names = ["sin", "cos", "atan2", "hypot"];
    let mut any = false;
    for k in 0..4 {
        println!("{}: {} / {} differ, worst {:e}", names[k], bad[k], tot[k], worst[k]);
        if bad[k] > 0 {
            any = true;
        }
    }
    if any {
        std::process::exit(1);
    }
}
