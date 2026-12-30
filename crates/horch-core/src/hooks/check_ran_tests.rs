use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::Instant;

use anyhow::{ensure, Context, Result};

use super::text::quoted;
use super::{Call, Ended};

const START_OF_THE_COMMAND: &str = "$ ";
const END_OF_THE_COMMAND: &str = "# in ";
const QUIET: [&str; 2] = ["-q", "--quiet"];
const CANNOT_TELL: &str =
    "horch cannot tell if each test command of the check ran a test, because -q hides each start";

pub(super) fn run(call: &Call<'_>, deadline: Instant) -> Ended {
    judge(call, deadline).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>, deadline: Instant) -> Result<Ended> {
    let log = call
        .input
        .check_log
        .as_deref()
        .context("the step gave no output file of the check")?;
    let runs = test_runs(log, deadline).with_context(|| format!("reading {}", quoted(log)))?;
    let empty = runs.tests.iter().filter(|tests| **tests == 0).count();
    if empty == 0 {
        let doubt = (!runs.is_certain).then(|| CANNOT_TELL.to_string());
        return Ok(Ended::Passed(doubt));
    }
    Ok(Ended::Found(format!(
        "{empty} of {} test commands in the check ran 0 tests. Look for a filter that matches no \
         test in {}",
        runs.tests.len(),
        quoted(log)
    )))
}

struct TestRuns {
    tests: Vec<u64>,
    is_certain: bool,
}

fn test_runs(log: &Path, deadline: Instant) -> Result<TestRuns> {
    let mut commands = Commands::default();
    let mut runs: Vec<Vec<u64>> = Vec::new();
    let mut current = Vec::new();
    for line in BufReader::new(std::fs::File::open(log)?).split(b'\n') {
        ensure!(Instant::now() < deadline, "it reached the time limit");
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        if commands.reads(&line) {
            continue;
        }
        if starts_a_cargo_command(&line) {
            runs.push(std::mem::take(&mut current));
        } else if let Some(tests) = executed_tests(&line) {
            current.push(tests);
        }
    }
    runs.push(current);
    runs.retain(|results| !results.is_empty());
    Ok(commands.split(runs))
}

#[derive(Default)]
struct Commands {
    is_started: bool,
    is_open: bool,
    test_commands: usize,
    quiet_commands: usize,
}

impl Commands {
    fn reads(&mut self, line: &str) -> bool {
        if !std::mem::replace(&mut self.is_started, true) {
            self.is_open = line.starts_with(START_OF_THE_COMMAND);
        }
        if !self.is_open {
            return false;
        }
        self.is_open = !line.starts_with(END_OF_THE_COMMAND);
        for command in line.split(['&', '|', ';']) {
            let words: Vec<&str> = command
                .split_whitespace()
                .take_while(|word| *word != "--")
                .collect();
            let mut after_cargo = words.iter().skip_while(|word| **word != "cargo").skip(1);
            let is_test = after_cargo.find(|word| !word.starts_with('+')) == Some(&"test");
            if is_test && !words.contains(&"--no-run") {
                self.test_commands += 1;
                self.quiet_commands += usize::from(words.iter().any(|w| QUIET.contains(w)));
            }
        }
        true
    }

    fn split(&self, runs: Vec<Vec<u64>>) -> TestRuns {
        let results: Vec<u64> = runs.iter().flatten().copied().collect();
        let hides_a_start = self.quiet_commands > 0 && self.test_commands > 1;
        if hides_a_start && results.len() == self.test_commands {
            return TestRuns {
                tests: results,
                is_certain: true,
            };
        }
        TestRuns {
            tests: runs.iter().map(|results| results.iter().sum()).collect(),
            is_certain: !(hides_a_start && results.contains(&0)),
        }
    }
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

    fn read(output: &str, deadline: Instant) -> Result<TestRuns> {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("1-check.log");
        std::fs::write(&log, output).unwrap();
        test_runs(&log, deadline)
    }

    fn in_a_minute() -> Instant {
        Instant::now() + std::time::Duration::from_secs(60)
    }

    fn runs_of(results: &str) -> Vec<u64> {
        let output = format!("$ cargo test\n# in /w\n{results}");
        read(&output, in_a_minute()).unwrap().tests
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

    fn quiet(results: &str) -> TestRuns {
        let output = format!("$ cargo test -q a:: && cargo test --quiet b::\n# in /w\n{results}");
        read(&output, in_a_minute()).unwrap()
    }

    #[test]
    fn a_quiet_command_with_no_test_is_found_next_to_a_quiet_command_with_tests() {
        let runs = quiet(&format!("{}{}", result(5, 0), result(0, 0)));
        assert_eq!((runs.tests, runs.is_certain), (vec![5, 0], true));
    }

    #[test]
    fn quiet_commands_with_more_binaries_than_commands_are_not_certain() {
        let runs = quiet(&format!("{}{}{}", result(5, 0), result(0, 0), result(0, 0)));
        assert_eq!((runs.tests, runs.is_certain), (vec![5], false));
        let runs = quiet(&format!("{}{}{}", result(5, 0), result(1, 0), result(2, 0)));
        assert!(runs.is_certain);
    }

    #[test]
    fn the_time_limit_ends_the_reading_of_the_output() {
        let e = read(&result(5, 0), Instant::now()).err().unwrap();
        assert!(e.to_string().contains("time limit"), "{e}");
    }

    #[test]
    fn output_with_no_test_result_has_no_test_command() {
        assert_eq!(runs_of(BUILT), [0u64; 0]);
        assert_eq!(runs_of("the test result: is not a summary\n"), [0u64; 0]);
    }
}
