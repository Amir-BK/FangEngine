#[derive(Debug)]
struct Point {
    x: i32,
    y: i32,
}

#[derive(Debug)]
enum Tok {
    Num(i64),
    Word(String),
}

fn main() {
    let pi = 3.14159265_f64;
    println!("plain {} and {}", 42, "str");
    println!("debug {:?}", Point { x: 1, y: -2 });
    println!("pretty {:#?}", Point { x: 3, y: 4 });
    println!("float {:.3}", pi);
    println!("right [{:>8}]", "abc");
    println!("left  [{:<8}]", 12);
    println!("zero  [{:05}]", 42);
    println!("hex {:x} bin {:b}", 255, 5);
    println!("positional {0} {1} {0}", "a", 2);
    println!("inline {pi:.2}");
    let s = format!("{}-{:?}", 7, Tok::Word("hi".to_string()));
    println!("format! = {}", s);
    println!("enum debug {:?} {:?}", Tok::Num(5), Tok::Word("x".into()));
    let mut out = String::new();
    out.push_str("abc");
    out.push('d');
    let t = 12.to_string();
    out += &t;
    println!("built = {}", out);
    let joined = vec!["a", "b"].join(",");
    println!("joined {}", joined);
    eprintln!("this goes to stderr");
}
