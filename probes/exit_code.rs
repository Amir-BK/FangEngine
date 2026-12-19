fn main() {
    println!("before exit");
    eprintln!("err line");
    std::process::exit(3);
}
