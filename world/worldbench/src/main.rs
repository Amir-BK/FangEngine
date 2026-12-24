// worldbench - the height-field workload of the benchmark: 2000 x 2000 samples of the game's base altitude plus hill layer
// (value noise, only + - * / floor, so every implementation gives the same bits), and a checksum of the heights quantised to
// 1/64 of a unit. tools/bench/bench.sh times this against the original JavaScript doing the same samples.

use std::io::Write;

use worldgen::hash::Seed;
use worldgen::terrain::{altitude_raw, hills_raw};

const N: i32 = 2000;

fn main() {
    let seed = Seed::new("dead-signal");
    let sh = seed.sh;
    let mut sum: i64 = 0;
    for j in 0..N {
        let y = -30000.0 + (j as f64) * 37.5;
        for i in 0..N {
            let x = -30000.0 + (i as f64) * 37.5;
            let h = altitude_raw(sh, x, y) + hills_raw(sh, x, y, 1.0, 0.75);
            sum += (h * 64.0).floor() as i64;
        }
    }
    // decimal digits, no formatting machinery
    let mut digits = [0u8; 24];
    let mut n = 0usize;
    let mut v = sum;
    if v < 0 {
        v = 0 - v;
    }
    loop {
        digits[n] = 48 + ((v % 10) as u8);
        n += 1;
        v = v / 10;
        if v == 0 {
            break;
        }
    }
    let mut out: Vec<u8> = Vec::new();
    if sum < 0 {
        out.push(45);
    }
    while n > 0 {
        n -= 1;
        out.push(digits[n]);
    }
    out.push(10);
    let mut so = std::io::stdout();
    let _ = so.write_all(&out);
    let _ = so.flush();
}
