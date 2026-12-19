use std::fmt::Write;

fn main() {
    let text = "alpha\nbeta\n\ngamma";
    for (i, line) in text.lines().enumerate() {
        println!("line {} [{}]", i, line);
    }
    for (i, c) in "héllo".char_indices() {
        if c == 'l' { println!("l at byte {}", i); }
    }
    println!("strip {:?}", "v1.2".strip_prefix("v"));
    let width = 7;
    println!("dyn width [{:>width$}]", 42);
    println!("dyn prec [{:.*}]", 2, 1.23456);
    println!("sci {:e}", 1234.5_f64);
    println!("plus {:+} {:+}", 5, -5);
    println!("f64 debug {:?} {:?}", 1.0_f64, 0.1_f64 + 0.2);
    println!("nan {} inf {}", f64::NAN, f64::INFINITY);
    let mut buf = String::new();
    write!(buf, "x={} ", 1).unwrap();
    writeln!(buf, "y={}", 2).unwrap();
    print!("{}", buf);
    let s = String::from("hello world");
    println!("as_str {} to_owned {}", s.as_str(), "lit".to_owned());
    println!("char from {} {}", char::from(65u8), 97u8 as char);
    println!("from_str_radix {:?}", i64::from_str_radix("ff", 16));
    println!("try_from {:?} {:?}", u8::try_from(300i32).is_err(), i32::try_from(7u64));
    println!("i128 {}", 170141183460469231731687303715884105727i128 / 3);
    println!("abs_diff {} pow {}", 3u32.abs_diff(10), 3i64.pow(4));
    println!("usize max {}", usize::MAX > 0);
}
