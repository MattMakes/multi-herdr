fn doubled_sum(items: &[u32]) -> u32 {
    items.iter().map(|x| x * 2).filter(|x| *x > 3).sum::<u32>() + OFFSET_A
}

fn doubled_count(items: &[u32]) -> u32 {
    items.iter().map(|x| x * 2).filter(|x| *x > 3).count() as u32 + OFFSET_B
}
