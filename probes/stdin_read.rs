use std::io;

fn main() {
    let mut total: i64 = 0;
    let mut lines = 0;
    loop {
        let mut line = String::new();
        let n = io::stdin().read_line(&mut line).expect("read");
        if n == 0 {
            break;
        }
        lines += 1;
        let t = line.trim();
        match t.parse::<i64>() {
            Ok(v) => total += v,
            Err(_) => println!("skip '{}'", t),
        }
    }
    println!("lines {} total {}", lines, total);
}
