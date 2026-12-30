use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: tiny-csv-cli <file> [column]");
        return ExitCode::from(2);
    };
    match run(path, args.get(1)) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(path: &str, column: Option<&String>) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let rows = tiny_csv::parse(&text).map_err(|e| e.to_string())?;
    let Some(column) = column else {
        return Ok(rows.iter().map(|row| printed(row)).collect());
    };
    let sum = tiny_csv::column_sum(&rows, column)
        .ok_or_else(|| format!("column {column} is absent or not a whole number"))?;
    Ok(format!("{sum}\n"))
}

fn printed(row: &[String]) -> String {
    let fields: Vec<String> = row.iter().map(|field| escaped(field)).collect();
    fields.join("\t") + "\n"
}

fn escaped(field: &str) -> String {
    field
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
