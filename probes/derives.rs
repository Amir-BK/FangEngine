use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
struct Id {
    n: u32,
    tag: u8,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct Config {
    name: String,
    level: i32,
    on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Color {
    Red,
    Green,
    Blue,
}

fn main() {
    let a = Id { n: 1, tag: 2 };
    let b = a;
    println!("copy: {:?} {:?} eq={}", a, b, a == b);
    let c = Id { n: 1, tag: 3 };
    println!("ord: {} {:?}", a < c, a.cmp(&c));
    let mut ids = vec![c, a, Id { n: 0, tag: 9 }];
    ids.sort();
    println!("sorted: {:?}", ids);
    let d = Config::default();
    println!("default: {:?}", d);
    let e = Config { name: "x".to_string(), ..d.clone() };
    println!("clone: {:?} eq={}", e.clone(), e == d);
    println!("defaults id: {:?}", Id::default());
    let mut set = HashSet::new();
    set.insert(a);
    set.insert(b);
    set.insert(c);
    println!("hash set len = {}", set.len());
    println!("color max = {:?}", Color::Red.max(Color::Blue));
    println!("partial_cmp = {:?}", Color::Green.partial_cmp(&Color::Red));
    println!("color eq {}", Color::Red == Color::Red);
}
