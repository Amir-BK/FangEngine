trait Shape {
    const SIDES: u32;
    fn area(&self) -> f64;
    fn describe(&self) -> String {
        format!("shape with {} sides, area {:.2}", Self::SIDES, self.area())
    }
}

struct Square(f64);
struct Tri {
    b: f64,
    h: f64,
}

impl Shape for Square {
    const SIDES: u32 = 4;
    fn area(&self) -> f64 { self.0 * self.0 }
}

impl Shape for Tri {
    const SIDES: u32 = 3;
    fn area(&self) -> f64 { 0.5 * self.b * self.h }
    fn describe(&self) -> String { format!("triangle area {:.1}", self.area()) }
}

fn total_area<T: Shape>(items: &[T]) -> f64 {
    items.iter().map(|s| s.area()).sum()
}

struct Pair<T> {
    a: T,
    b: T,
}

impl<T: PartialOrd + Copy> Pair<T> {
    fn larger(&self) -> T {
        if self.a > self.b { self.a } else { self.b }
    }
}

fn biggest<T: PartialOrd + Copy>(xs: &[T]) -> T {
    let mut m = xs[0];
    for &x in xs {
        if x > m { m = x; }
    }
    m
}

fn show<T>(x: T) -> String where T: std::fmt::Debug {
    format!("<{:?}>", x)
}

fn main() {
    let sq = [Square(2.0), Square(3.0)];
    println!("{}", sq[0].describe());
    let t = Tri { b: 4.0, h: 3.0 };
    println!("{}", t.describe());
    println!("total square area = {:.1}", total_area(&sq));
    println!("consts {} {}", Square::SIDES, Tri::SIDES);
    let p = Pair { a: 3, b: 9 };
    println!("pair larger = {}", p.larger());
    println!("biggest f64 = {:.2}", biggest(&[1.5, 7.25, 3.0]));
    println!("biggest i32 = {}", biggest(&[4, -2, 8, 1]));
    println!("show = {}", show("hi"));
}
