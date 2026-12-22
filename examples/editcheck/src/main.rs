fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = if args.len() > 1 { std::fs::read_to_string(&args[1]).unwrap_or(String::new()) } else { String::from("world a grid\nremove tree 1.5 2\nplace car sedan nan 2\n") };
    match worldgen::edits::parse(&text) {
        Ok(e) => println!("{} {}", e.world, e.removals.len()),
        Err(list) => {
            for m in list.iter() {
                eprintln!("{}", m);
            }
            std::process::exit(2);
        }
    }
}
