pub trait Describe {
    fn describe(&self) -> String;
}

pub struct Circle;
pub struct Square;
pub struct Line;

impl Describe for Circle {
    fn describe(&self) -> String {
        let name = Circle::NAME;
        format!("{} with {} sides", name, Circle::SIDES)
    }
}

impl Describe for Square {
    fn describe(&self) -> String {
        let name = Square::NAME;
        format!("{} with {} sides", name, Square::SIDES)
    }
}

impl Describe for Line {
    fn describe(&self) -> String {
        let name = Line::NAME;
        format!("{} of length {}", name, self.length() * 2)
    }
}

impl Circle {
    fn describe(&self) -> String {
        let name = Circle::NAME;
        format!("{} with {} sides", name, Circle::SIDES)
    }
}
