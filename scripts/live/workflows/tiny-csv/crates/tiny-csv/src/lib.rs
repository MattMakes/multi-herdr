use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvError {
    Empty,
    RaggedRow {
        line: usize,
        expected: usize,
        found: usize,
    },
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CsvError::Empty => write!(f, "the input has no row"),
            CsvError::RaggedRow {
                line,
                expected,
                found,
            } => write!(f, "row {line} has {found} fields, row 1 has {expected}"),
        }
    }
}

impl std::error::Error for CsvError {}

pub fn parse(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    let rows: Vec<Vec<String>> = text.lines().map(split_fields).collect();
    if rows.is_empty() {
        return Err(CsvError::Empty);
    }
    check_widths(&rows)?;
    Ok(rows)
}

pub fn column_sum(rows: &[Vec<String>], column: &str) -> Option<i64> {
    let index = rows.first()?.iter().position(|name| name == column)?;
    rows.iter()
        .skip(1)
        .map(|row| row.get(index)?.trim().parse::<i64>().ok())
        .sum()
}

fn split_fields(line: &str) -> Vec<String> {
    line.split(',').map(str::to_string).collect()
}

fn check_widths(rows: &[Vec<String>]) -> Result<(), CsvError> {
    let Some(expected) = rows.first().map(Vec::len) else {
        return Ok(());
    };
    for (at, row) in rows.iter().enumerate() {
        if row.len() != expected {
            return Err(CsvError::RaggedRow {
                line: at + 1,
                expected,
                found: row.len(),
            });
        }
    }
    Ok(())
}
