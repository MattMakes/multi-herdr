pub fn entry(x: u32) -> u32 {
    let a = step_one(x);
    let b = step_two(a);
    let c = step_three(b);
    shared_helper(c) + forward(c)
}

fn step_one(x: u32) -> u32 {
    x + 1
}

fn step_two(x: u32) -> u32 {
    x * 2
}

fn step_three(x: u32) -> u32 {
    x - 3
}

fn shared_helper(x: u32) -> u32 {
    x / 2
}

pub fn other(x: u32) -> u32 {
    shared_helper(x)
}

pub fn forward(value: u32) -> u32 {
    step_four(value)
}

fn step_four(x: u32) -> u32 {
    x
}

fn unused_by_code(x: u32) -> u32 {
    x
}

#[cfg(test)]
mod tests {
    #[test]
    fn calls() {
        super::unused_by_code(1);
        super::step_one(1);
    }
}
