use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvError {
    Empty,
    RaggedRow {
        line: usize,
        expected: usize,
        found: usize,
    },
    UnclosedQuote {
        line: usize,
    },
    TextAfterQuote {
        line: usize,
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
            CsvError::UnclosedQuote { line } => write!(f, "row {line} has a quote that never closes"),
            CsvError::TextAfterQuote { line } => write!(f, "row {line} has text after a closing quote"),
        }
    }
}

impl std::error::Error for CsvError {}

pub fn parse(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    let rows = read_rows(text)?;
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

fn read_rows(text: &str) -> Result<Vec<Vec<String>>, CsvError> {
    let mut rows = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (row, after) = read_row(rest, rows.len() + 1)?;
        rows.push(row);
        rest = after;
    }
    Ok(rows)
}

fn read_row(mut text: &str, line: usize) -> Result<(Vec<String>, &str), CsvError> {
    let mut row = Vec::new();
    loop {
        let (field, after) = match text.strip_prefix('"') {
            Some(quoted) => read_quoted(quoted, line)?,
            None => read_plain(text),
        };
        row.push(field);
        match after.strip_prefix(',') {
            Some(next) => text = next,
            None => return Ok((row, end_of_row(after, line)?)),
        }
    }
}

fn read_plain(text: &str) -> (String, &str) {
    let end = text.find([',', '\n']).unwrap_or(text.len());
    let (mut field, after) = text.split_at(end);
    if after.starts_with('\n') {
        field = field.strip_suffix('\r').unwrap_or(field);
    }
    (field.to_string(), after)
}

fn read_quoted(mut text: &str, line: usize) -> Result<(String, &str), CsvError> {
    let mut field = String::new();
    loop {
        let (part, after) = text
            .split_once('"')
            .ok_or(CsvError::UnclosedQuote { line })?;
        field.push_str(part);
        match after.strip_prefix('"') {
            Some(next) => {
                field.push('"');
                text = next;
            }
            None => return Ok((field, after)),
        }
    }
}

fn end_of_row(after: &str, line: usize) -> Result<&str, CsvError> {
    if after.is_empty() {
        return Ok(after);
    }
    after
        .strip_prefix("\r\n")
        .or_else(|| after.strip_prefix('\n'))
        .ok_or(CsvError::TextAfterQuote { line })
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
