// Checks hrc::Solver against its own definition: the fluence must equal half the derivative of the energy by each cell's
// emission (finite differences), and light must be reciprocal (a lit cell at p lights q as much as one at q lights p).
mod hrc;

fn main() {
    let h = 16usize;
    let w = 16usize;
    let mut s = hrc::Solver::new(h, w);
    let mut seed: u32 = 12345;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        ((seed >> 8) as f32) / 16777216.0
    };
    let mut e = vec![0.0f32; h * w * 3];
    let mut op = vec![0.0f32; h * w];
    for i in 0..(h * w) {
        let r = next();
        if r < 0.1 {
            op[i] = 1.0;
        } else if r < 0.2 {
            op[i] = 0.3;
        }
        if next() < 0.15 {
            e[i * 3] = next();
        }
    }
    let mut g = vec![0.0f32; h * w * 3];
    s.solve(&e, &op, &mut g);
    let mut worst = 0.0f64;
    let mut biggest = 0.0f64;
    let mut scratch = vec![0.0f32; h * w * 3];
    for i in 0..(h * w) {
        let keep = e[i * 3];
        let d = 0.25f32;
        e[i * 3] = keep + d;
        s.solve(&e, &op, &mut scratch);
        let up = s.energy();
        e[i * 3] = keep - d;
        s.solve(&e, &op, &mut scratch);
        let down = s.energy();
        e[i * 3] = keep;
        let fd = (up - down) / (2.0 * (d as f64)) * 0.5;
        let diff = (fd - (g[i * 3] as f64)).abs();
        if diff > worst {
            worst = diff;
        }
        if fd.abs() > biggest {
            biggest = fd.abs();
        }
    }
    println!("cells {} largest fluence {:.5} worst difference from finite differences {:.7}", h * w, biggest, worst);
    // reciprocity in empty space
    let zero = vec![0.0f32; h * w];
    let p = 3 * w + 2;
    let q = 11 * w + 9;
    let mut ea = vec![0.0f32; h * w * 3];
    ea[p * 3] = 1.0;
    let mut ga = vec![0.0f32; h * w * 3];
    s.solve(&ea, &zero, &mut ga);
    let mut eb = vec![0.0f32; h * w * 3];
    eb[q * 3] = 1.0;
    let mut gb = vec![0.0f32; h * w * 3];
    s.solve(&eb, &zero, &mut gb);
    println!("reciprocity: p lights q {:.7}, q lights p {:.7}", ga[q * 3], gb[p * 3]);
    if worst < 1.0e-3 * biggest.max(1.0) && (ga[q * 3] - gb[p * 3]).abs() < 1.0e-6 && ga[q * 3] > 0.0 {
        println!("OK");
    } else {
        println!("FAILED");
        std::process::exit(1);
    }
}
