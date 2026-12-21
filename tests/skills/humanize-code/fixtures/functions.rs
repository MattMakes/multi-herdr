pub fn free_function(count: usize) -> usize {
    count + 1
}

struct Counter {
    value: u32,
}

impl Counter {
    pub fn increment(&mut self, by: u32) {
        self.value += by;
    }

    fn outer(&self) -> u32 {
        fn inner(x: u32) -> u32 {
            x * 2
        }
        inner(self.value)
    }
}

impl std::fmt::Display for Counter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_up() {
        assert_eq!(free_function(1), 2);
    }
}

pub fn bounded<T>(value: T) -> T
where
    T: Clone,
{
    value.clone()
}
