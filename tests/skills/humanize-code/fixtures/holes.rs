fn base(values: &[u32]) -> u32 {
    let mut sum = 0;
    for v in values {
        sum += v;
    }
    let scaled = sum * 2;
    scaled + 1
}

fn one_literal(values: &[u32]) -> u32 {
    let mut sum = 0;
    for v in values {
        sum += v;
    }
    let scaled = sum * 3;
    scaled + 1
}

fn one_statement(values: &[u32]) -> u32 {
    let mut sum = 0;
    for v in values {
        sum += v;
    }
    log_values(values, sum);
    scaled + 1
}
