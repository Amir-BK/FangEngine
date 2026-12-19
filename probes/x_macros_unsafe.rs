macro_rules! square {
    ($x:expr) => {
        $x * $x
    };
}

fn main() {
    println!("macro {}", square!(7));
}
