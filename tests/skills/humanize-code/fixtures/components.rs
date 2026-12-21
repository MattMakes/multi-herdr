fn two_jobs(path: &str, limit: usize) -> usize {
    let raw = read(path);
    let trimmed = raw.trim();
    let lines = trimmed.lines().count();
    let mut budget = limit;
    budget -= 1;
    report(budget);
    lines
}

fn one_chain(limit: usize) -> Vec<usize> {
    let mut items = Vec::new();
    items.push(limit);
    items.push(1);
    items.sort();
    items.dedup();
    items
}
