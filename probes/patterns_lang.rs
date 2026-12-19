#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Circle { r: f64 },
    Rect(f64, f64),
    Empty,
}

struct Meters(f64);
struct Pt {
    x: i32,
    y: i32,
}

const fn square(x: u32) -> u32 { x * x }
const SQ: u32 = square(7);
static GREETING: &str = "hey";

fn sum_slice(v: &[i32]) -> i32 {
    match v {
        [] => 0,
        [a] => *a,
        [a, b, rest @ ..] => a + b + sum_slice(rest),
    }
}

fn make_iter(n: u32) -> impl Iterator<Item = u32> {
    (0..n).map(|x| x * 3)
}

fn main() {
    let shapes = vec![Shape::Circle { r: 1.0 }, Shape::Rect(2.0, 3.0), Shape::Empty];
    for s in &shapes {
        let area = match s {
            Shape::Circle { r } => 3.0 * r * r,
            Shape::Rect(w, _) if *w > 10.0 => -1.0,
            Shape::Rect(w, h) => w * h,
            Shape::Empty => 0.0,
        };
        println!("area {:?} = {}", s, area);
    }
    let pt = Pt { x: 3, y: -4 };
    let Pt { x, y: py } = pt;
    println!("destructure {} {}", x, py);
    let nested = ((1, 2), [3, 4]);
    let ((a, _), [_, d]) = nested;
    println!("nested {} {}", a, d);
    println!("slice pats {} {} {}", sum_slice(&[]), sum_slice(&[5]), sum_slice(&[1, 2, 3, 4, 5]));
    let mut stack = vec![1, 2, 3];
    while let Some(top) = stack.pop() {
        print!("{} ", top);
    }
    println!();
    let mut found = (0, 0);
    'outer: for i in 0..10 {
        for j in 0..10 {
            if i * j == 42 {
                found = (i, j);
                break 'outer;
            }
        }
    }
    println!("labelled break {:?}", found);
    println!("const fn {} static {}", SQ, GREETING);
    let x = 5;
    let x = x * 2;
    {
        let x = "shadow";
        println!("inner {}", x);
    }
    println!("outer {}", x);
    let m = Meters(2.5);
    println!("tuple struct {}", m.0);
    println!("impl Trait {:?}", make_iter(4).collect::<Vec<u32>>());
    println!("matches! {} {}", matches!(shapes[1], Shape::Rect(_, _)), matches!(shapes[2], Shape::Circle { .. }));
}
