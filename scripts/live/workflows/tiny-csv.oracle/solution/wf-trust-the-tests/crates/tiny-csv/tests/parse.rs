use tiny_csv::{column_sum, parse, CsvError};

#[test]
fn splits_rows_and_fields() {
    let rows = parse("name,count\nbolt,4\n").unwrap();
    assert_eq!(rows, [["name", "count"], ["bolt", "4"]]);
}

#[test]
fn reads_windows_line_ends() {
    let rows = parse("a\r\nb\r\n").unwrap();
    assert_eq!(rows, [["a"], ["b"]]);
}

#[test]
fn rejects_a_ragged_row() {
    let ragged = CsvError::RaggedRow {
        line: 2,
        expected: 2,
        found: 3,
    };
    assert_eq!(parse("a,b\n1,2,3\n"), Err(ragged));
}

#[test]
fn sums_a_column() {
    let rows = parse("name,count\nbolt,4\nnut,6\n").unwrap();
    assert_eq!(column_sum(&rows, "count"), Some(10));
}

#[test]
fn refuses_empty_input() {
    assert_eq!(parse(""), Err(CsvError::Empty));
}

#[test]
fn keeps_a_trailing_empty_field() {
    let rows = parse("bolt,\n").unwrap();
    assert_eq!(rows, [["bolt", ""]]);
}
