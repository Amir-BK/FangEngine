fn divide(a: i32, b: i32) -> Result<i32, String> {
    if b == 0 {
        return Err(format!("div {} by zero", a));
    }
    Ok(a / b)
}

fn compute(a: i32, b: i32, c: i32) -> Result<i32, String> {
    let x = divide(a, b)?;
    let y = divide(x, c)?;
    Ok(x + y)
}

fn first_even(v: &[i32]) -> Option<i32> {
    v.iter().copied().find(|x| x % 2 == 0)
}

fn lookup(v: &[i32], i: usize) -> Option<i32> {
    v.get(i).copied()
}

fn pick(v: &[i32]) -> Result<i32, String> {
    let e = first_even(v).ok_or("no even".to_string())?;
    Ok(e * 10)
}

fn classify(n: i32) -> &'static str {
    match n {
        x if x < 0 => "neg",
        0 => "zero",
        x if x % 2 == 0 => "even",
        _ => "odd",
    }
}

fn describe(o: Option<i32>) -> String {
    let Some(v) = o else {
        return "nothing".to_string();
    };
    format!("got {}", v)
}

fn ifelse(o: Option<i32>) -> i32 {
    if let Some(v) = o { v } else { -1 }
}

fn main() {
    println!("compute ok {:?}", compute(20, 2, 5));
    println!("compute err {:?}", compute(1, 0, 5));
    println!("compute err2 {:?}", compute(20, 2, 0));
    println!("first_even {:?}", first_even(&[1, 3, 6, 8]));
    println!("map {:?}", first_even(&[1, 3]).map(|x| x + 1));
    println!("unwrap_or {}", lookup(&[4, 5], 9).unwrap_or(-7));
    println!("and_then {:?}", lookup(&[4, 5], 1).and_then(|x| if x > 4 { Some(x * 100) } else { None }));
    println!("pick {:?} / {:?}", pick(&[2]), pick(&[3]));
    for n in [-5, 0, 4, 7] {
        println!("classify {} {}", n, classify(n));
    }
    println!("{} {}", describe(None), describe(Some(3)));
    println!("ifelse {} {}", ifelse(Some(8)), ifelse(None));
}
