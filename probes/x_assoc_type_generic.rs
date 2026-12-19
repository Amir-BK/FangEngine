use std::fmt::{self, Display};
use std::marker::PhantomData;

trait Container {
    type Item;
    fn first(&self) -> Option<&Self::Item>;
}

struct Wrap<T> {
    items: Vec<T>,
}

impl<T> Container for Wrap<T> {
    type Item = T;
    fn first(&self) -> Option<&T> {
        self.items.first()
    }
}

struct Labeled<T>(T);

impl<T: Display> Display for Labeled<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.0)
    }
}

struct Typed<U> {
    raw: u32,
    _m: PhantomData<U>,
}

fn main() {
    let w = Wrap { items: vec![4, 5] };
    println!("assoc first {:?}", w.first());
    println!("display {}", Labeled(3.5));
    let t: Typed<String> = Typed { raw: 9, _m: PhantomData };
    println!("phantom {}", t.raw);
}
