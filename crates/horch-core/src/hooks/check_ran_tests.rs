use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result};

use super::text::quoted;
use super::{Call, Ended};

pub(super) fn run(call: &Call<'_>) -> Ended {
    judge(call).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>) -> Result<Ended> {
    let log = call
        .input
        .check_log
        .as_deref()
        .context("the step gave no output file of the check")?;
    let runs = test_runs(log).with_context(|| format!("reading {}", quoted(log)))?;
    let empty = runs.iter().filter(|tests| **tests == 0).count();
    if empty == 0 {
        return Ok(Ended::Passed(None));
    }
    Ok(Ended::Found(format!(
        "{empty} of {} test commands in the check ran 0 tests. Look for a filter that matches no \
         test in {}",
        runs.len(),
        quoted(log)
    )))
}

fn test_runs(log: &Path) -> std::io::Result<Vec<u64>> {
    let mut runs = Vec::new();
    let mut current = None;
    for line in BufReader::new(std::fs::File::open(log)?).split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        if starts_a_cargo_command(&line) {
            runs.extend(current.take());
        } else if let Some(tests) = executed_tests(&line) {
            current = Some(current.unwrap_or(0) + tests);
        }
    }
    runs.extend(current);
    Ok(runs)
}

fn starts_a_cargo_command(line: &str) -> bool {
    line.contains("Finished ") && line.contains(" target(s) in ")
}

fn executed_tests(line: &str) -> Option<u64> {
    let (_, counts) = line.split_once("test result: ")?;
    let count_of = |outcome: &str| -> Option<u64> {
        let (before, _) = counts.split_once(outcome)?;
        before.split_whitespace().next_back()?.parse().ok()
    };
    Some(count_of(" passed;")? + count_of(" failed;")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILT: &str = "    Finished `test` profile [unoptimized] target(s) in 0.31s\n";

    fn result(passed: u32, failed: u32) -> String {
        format!(
            "running 9 tests\n\ntest result: ok. {passed} passed; {failed} failed; 1 ignored; \
             0 measured; 812 filtered out; finished in 0.00s\n"
        )
    }

    fn runs_of(output: &str) -> Vec<u64> {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("1-check.log");
        std::fs::write(&log, output).unwrap();
        test_runs(&log).unwrap()
    }

    #[test]
    fn a_command_with_0_tests_in_each_binary_ran_no_test() {
        let output = format!("{BUILT}{}{}", result(0, 0), result(0, 0));
        assert_eq!(runs_of(&output), [0]);
    }

    #[test]
    fn a_command_with_tests_in_1_of_its_binaries_ran_tests() {
        let output = format!("{BUILT}{}{}{}", result(0, 0), result(3, 1), result(0, 0));
        assert_eq!(runs_of(&output), [4]);
    }

    #[test]
    fn a_command_with_no_test_is_found_next_to_a_command_with_tests() {
        let output = format!("{BUILT}{}{BUILT}{}", result(5, 0), result(0, 0));
        assert_eq!(runs_of(&output), [5, 0]);
    }

    #[test]
    fn output_with_no_test_result_has_no_test_command() {
        assert_eq!(runs_of(&format!("$ cargo build\n{BUILT}")), [0u64; 0]);
        assert_eq!(runs_of("the test result: is not a summary\n"), [0u64; 0]);
    }
}
