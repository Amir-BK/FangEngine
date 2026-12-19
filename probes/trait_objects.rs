trait Animal {
    fn name(&self) -> String;
    fn speak(&self) -> String {
        format!("{} makes a sound", self.name())
    }
}

struct Dog;
struct Cat {
    lives: u8,
}

impl Animal for Dog {
    fn name(&self) -> String { "Dog".to_string() }
    fn speak(&self) -> String { "Woof".to_string() }
}

impl Animal for Cat {
    fn name(&self) -> String { format!("Cat{}", self.lives) }
}

fn loud(a: &dyn Animal) -> String {
    a.speak().to_uppercase()
}

fn make(kind: u8) -> Box<dyn Animal> {
    if kind == 0 { Box::new(Dog) } else { Box::new(Cat { lives: 9 }) }
}

fn main() {
    let b: Box<dyn Animal> = Box::new(Dog);
    println!("box: {}", b.speak());
    let c = Cat { lives: 7 };
    println!("ref: {}", loud(&c));
    let zoo: Vec<Box<dyn Animal>> = vec![make(0), make(1), Box::new(Cat { lives: 2 })];
    for a in zoo.iter() {
        println!("zoo: {} / {}", a.name(), a.speak());
    }
    let names: Vec<String> = zoo.iter().map(|a| a.name()).collect();
    println!("names = {:?}", names);
}
