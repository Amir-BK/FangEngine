use std::ops::{Add, Neg, Sub, SubAssign};

#[derive(Debug, Clone, Copy, PartialEq)]
struct V(i32, i32);

impl Neg for V {
    type Output = V;
    fn neg(self) -> V { V(-self.0, -self.1) }
}

impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V { V(self.0 + o.0, self.1 + o.1) }
}

impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V { V(self.0 - o.0, self.1 - o.1) }
}

impl SubAssign for V {
    fn sub_assign(&mut self, o: V) { self.0 -= o.0; self.1 -= o.1; }
}

fn main() {
    let a = V(1, -2);
    let mut b = -a;
    println!("unary neg {:?}", b);
    b -= V(1, 1);
    println!("sub_assign {:?}", b);
    println!("sub {:?} add {:?}", a - b, a + b);
    println!("cast {} {} {}", 300i32 as u8, -1i32 as u32, 3.99f64 as i32);
    println!("u8 as char {}", 66u8 as char);
    println!("to_degrees f64 {:.4}", std::f64::consts::PI.to_degrees());
    let n: i32 = -7;
    println!("rem {} div {} abs {}", n % 3, n / 2, n.abs());
    let bits = 0b1011u8 | 0x10;
    println!("bitops {} {} {}", bits, bits & 0x3, bits ^ 0xff);
    println!("shift {} {}", 1u32 << 5, 256u32 >> 4);
    println!("bool ops {} {}", true && !false, false || true);
}
