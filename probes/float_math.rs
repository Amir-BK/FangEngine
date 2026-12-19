use std::f32::consts::PI;

fn main() {
    let x: f64 = 0.5;
    println!("f64 sin {:.6} cos {:.6} tan {:.6}", x.sin(), x.cos(), x.tan());
    println!("atan2 {:.6}", (1.0_f64).atan2(2.0));
    println!("exp {:.6} ln {:.6}", 1.0_f64.exp(), 10.0_f64.ln());
    println!("powf {:.4} powi {:.4}", 2.0_f64.powf(0.5), 2.0_f64.powi(10));
    println!("sqrt {:.6} abs {} floor {}", 2.0_f64.sqrt(), (-3.5_f64).abs(), (-3.5_f64).floor());
    println!("mul_add {:.4}", 2.0_f64.mul_add(3.0, 1.0));
    println!("hypot {:.4}", 3.0_f64.hypot(4.0));
    println!("clamp {} {}", 7.5_f64.clamp(0.0, 5.0), (-1.0_f64).clamp(0.0, 5.0));
    let p: f32 = PI;
    println!("pi f32 {:.5} deg {:.3}", p, p.to_degrees());
    println!("cos PI f32 {:.5}", PI.cos());
    let f: f32 = 1.0 / 3.0;
    println!("f32 third {:.5}", f);
    println!("f32 sin {:.5} hypot {:.5}", 0.25_f32.sin(), 3.0_f32.hypot(4.0));
    println!("powf f32 {:.5} sqrt f32 {:.5} ln f32 {:.5}", 2.0_f32.powf(1.5), 2.0_f32.sqrt(), 5.0_f32.ln());
}
