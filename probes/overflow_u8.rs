fn main() {
    let base: u8 = 250 + std::env::args().count() as u8;
    println!("before {}", base);
    let r = base + 3;
    println!("after {}", r);
}
