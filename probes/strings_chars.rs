fn main() {
    let s = "  Hello, Wörld 42  ";
    let t = s.trim();
    println!("trim [{}]", t);
    println!("chars count {} bytes {}", t.chars().count(), t.len());
    let alpha: String = t.chars().filter(|c| c.is_alphabetic()).collect();
    println!("alpha {}", alpha);
    println!("upper {}", t.to_uppercase());
    let parts: Vec<&str> = "a,b,,c".split(',').collect();
    println!("split {:?}", parts);
    let nums: Vec<i32> = "1 2 3".split_whitespace().map(|p| p.parse::<i32>().unwrap()).collect();
    println!("parsed {:?}", nums);
    println!("parse bad is_err {:?}", "x1".parse::<i32>().is_err());
    let word = "hello";
    println!("slice {}", &word[1..3]);
    let bsum: u32 = word.bytes().map(|b| b as u32).sum();
    println!("bytes sum {}", bsum);
    let last2: Vec<char> = word.chars().rev().take(2).collect();
    println!("rev chars {:?}", last2);
    println!("is_digit {} is_alpha {}", '7'.is_ascii_digit(), 'é'.is_alphabetic());
    println!("contains {} starts {}", word.contains("ell"), word.starts_with('h'));
    println!("char to digit {:?}", '9'.to_digit(10));
    println!("replace {}", word.replace("l", "L"));
}
