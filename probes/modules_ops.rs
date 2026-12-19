use geom::shapes::V2;
use std::ops::{Index, Neg};

mod geom {
    pub mod shapes {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct V2 {
            pub x: i32,
            pub y: i32,
        }

        impl std::ops::Add for V2 {
            type Output = V2;
            fn add(self, o: V2) -> V2 { V2 { x: self.x + o.x, y: self.y + o.y } }
        }

        impl std::ops::Mul<i32> for V2 {
            type Output = V2;
            fn mul(self, k: i32) -> V2 { V2 { x: self.x * k, y: self.y * k } }
        }

        impl std::ops::Neg for V2 {
            type Output = V2;
            fn neg(self) -> V2 { V2 { x: -self.x, y: -self.y } }
        }

        impl std::ops::AddAssign for V2 {
            fn add_assign(&mut self, o: V2) {
                self.x += o.x;
                self.y += o.y;
            }
        }

        impl std::fmt::Display for V2 {
            fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(f, "({}, {})", self.x, self.y)
            }
        }

        impl From<(i32, i32)> for V2 {
            fn from(t: (i32, i32)) -> V2 { V2 { x: t.0, y: t.1 } }
        }

        pub(crate) fn origin() -> V2 {
            V2 { x: 0, y: 0 }
        }
    }

    pub fn double_len(v: &[shapes::V2]) -> usize {
        v.len() * 2
    }
}

struct Grid {
    cells: Vec<i32>,
}

impl Index<usize> for Grid {
    type Output = i32;
    fn index(&self, i: usize) -> &i32 { &self.cells[i] }
}

struct Countdown(u32);

impl Iterator for Countdown {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        if self.0 == 0 {
            None
        } else {
            self.0 -= 1;
            Some(self.0 + 1)
        }
    }
}

fn main() {
    let a = V2 { x: 1, y: 2 };
    let b: V2 = (10, 20).into();
    let mut c = a + b * 2;
    println!("add/mul {}", c);
    c += V2::from((1, 1));
    println!("addassign {} neg {}", c, Neg::neg(c));
    println!("origin {}", geom::shapes::origin());
    println!("eq {} dbg {:?}", a == V2 { x: 1, y: 2 }, a);
    println!("double_len {}", geom::double_len(&[a, b]));
    let g = Grid { cells: vec![7, 8, 9] };
    println!("index {}", g[2]);
    let total: u32 = Countdown(4).sum();
    println!("countdown sum {}", total);
    let v: Vec<u32> = Countdown(3).collect();
    println!("countdown {:?}", v);
    for n in Countdown(2) {
        print!("[{}]", n);
    }
    println!();
}
