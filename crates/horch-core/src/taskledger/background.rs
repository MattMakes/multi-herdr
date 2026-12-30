use crate::browser::guard::ps_lines;
use crate::clock::civil::{DateTime, Utc};
use crate::telemetry::query::run_board::headline::duration_text;

use super::util;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundProgram {
    pub pid: u32,
    pub name: String,
    pub started: String,
}

pub fn programs_of(agent: u32, claimed_at: &str) -> std::io::Result<Vec<BackgroundProgram>> {
    let lines = ps_lines("pid=,ppid=,pgid=,command=")?;
    let table: Vec<Process> = lines
        .iter()
        .filter_map(|line| Process::parse(line))
        .collect();
    Ok(own_groups_below(&table, agent)
        .into_iter()
        .filter(|leader| !watches_files_for_the_harness(&table, leader))
        .filter_map(|leader| {
            let started = crate::procid::started_at(leader.pid)?;
            let started = crate::clock::stamp(DateTime::<Utc>::from(started));
            let shown = inside_the_shells(&table, leader);
            (started.as_str() >= claimed_at).then(|| BackgroundProgram {
                pid: shown.pid,
                name: shown.short_name(),
                started,
            })
        })
        .collect())
}

pub fn describe(programs: &[BackgroundProgram], now: &str) -> String {
    let described: Vec<String> = programs
        .iter()
        .map(|program| {
            let ran_s = util::seconds_between(&program.started, now).unwrap_or(0);
            format!(
                "{} (PID {}, runs for {})",
                program.name,
                program.pid,
                duration_text(ran_s.max(0).unsigned_abs())
            )
        })
        .collect();
    described.join(", ")
}

#[derive(Debug, PartialEq)]
struct Process<'a> {
    pid: u32,
    parent: u32,
    group: u32,
    command: &'a str,
}

fn own_groups_below<'a>(table: &'a [Process<'a>], agent: u32) -> Vec<&'a Process<'a>> {
    let Some(agent) = table.iter().find(|p| p.pid == agent) else {
        return Vec::new();
    };
    let mut leaders = Vec::new();
    let mut in_the_agents_group = vec![agent];
    while let Some(parent) = in_the_agents_group.pop() {
        for child in children(table, parent) {
            if child.group == agent.group {
                in_the_agents_group.push(child);
            } else {
                leaders.push(child);
            }
        }
    }
    leaders
}

fn children<'a>(
    table: &'a [Process<'a>],
    parent: &Process,
) -> impl Iterator<Item = &'a Process<'a>> {
    let parent = parent.pid;
    table.iter().filter(move |p| p.parent == parent)
}

const GIT_FILE_MONITOR: &str = " fsmonitor--daemon run";

fn watches_files_for_the_harness(table: &[Process], leader: &Process) -> bool {
    leader.command.ends_with(GIT_FILE_MONITOR)
        || children(table, leader).any(|child| child.command.ends_with(GIT_FILE_MONITOR))
}

fn inside_the_shells<'a>(table: &'a [Process<'a>], leader: &'a Process<'a>) -> &'a Process<'a> {
    let mut shown = leader;
    while shown.runs_shell_text() {
        let Some(child) = children(table, shown).next() else {
            break;
        };
        shown = child;
    }
    shown
}

const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "fish"];

impl<'a> Process<'a> {
    fn parse(line: &'a str) -> Option<Process<'a>> {
        let (pid, rest) = line.trim_start().split_once(' ')?;
        let (parent, rest) = rest.trim_start().split_once(' ')?;
        let (group, command) = rest.trim_start().split_once(' ')?;
        Some(Process {
            pid: pid.parse().ok()?,
            parent: parent.parse().ok()?,
            group: group.parse().ok()?,
            command: command.trim(),
        })
    }

    fn runs_shell_text(&self) -> bool {
        let option = self.command.split_whitespace().nth(1).unwrap_or_default();
        SHELLS.contains(&self.program()) && option.starts_with('-') && option.ends_with('c')
    }

    fn program(&self) -> &'a str {
        let program = self.command.split_whitespace().next().unwrap_or_default();
        file_name(program).trim_start_matches('-')
    }

    fn short_name(&self) -> String {
        let argument = self
            .command
            .split_whitespace()
            .skip(1)
            .find(|word| !word.starts_with('-'))
            .filter(|_| !self.runs_shell_text());
        match argument {
            Some(argument) => format!("{} {}", self.program(), file_name(argument)),
            None => self.program().to_string(),
        }
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: &str = "\
  10     1    10 /opt/bin/horch worker dev-1
  20    10    10 claude --model opus
  21    20    10 /opt/bin/horch browser mcp playwright
  22    20    10 caffeinate -i -t 300
  30    20    30 /bin/sh -c exec 3<&0; \"$@\" & watcher=$!; wait $watcher sh /opt/bin/git -c gc.auto=0 fsmonitor--daemon run
  31    30    30 /opt/bin/git -c gc.auto=0 fsmonitor--daemon run
  40    20    40 /bin/zsh -c source /h/snapshot.sh && eval 'just gate'
  41    40    40 /bin/zsh -c source /h/snapshot.sh && eval 'just gate'
  42    41    40 just gate
  43    42    40 cargo test --workspace
  50    21    50 node /srv/lazy.js --port 1
  60     1    60 /bin/zsh -c sleep 9
";

    fn table(ps: &str) -> Vec<Process<'_>> {
        ps.lines().filter_map(Process::parse).collect()
    }

    fn shown_names(ps: &str, agent: u32) -> Vec<(u32, String)> {
        let table = table(ps);
        let mut shown: Vec<_> = own_groups_below(&table, agent)
            .into_iter()
            .filter(|leader| !watches_files_for_the_harness(&table, leader))
            .map(|leader| inside_the_shells(&table, leader))
            .map(|p| (p.pid, p.short_name()))
            .collect();
        shown.sort();
        shown
    }

    #[test]
    fn a_program_in_its_own_group_is_named_and_the_helpers_of_the_harness_are_not() {
        assert_eq!(
            shown_names(PANE, 20),
            [(42, "just gate".to_string()), (50, "node lazy.js".into())]
        );
    }

    #[test]
    fn an_agent_that_is_gone_has_no_programs() {
        assert_eq!(shown_names(PANE, 99), []);
    }

    #[test]
    fn a_name_has_the_program_and_its_first_argument_without_folders_and_options() {
        let name = |command: &str| {
            Process::parse(&format!("1 2 3 {command}"))
                .unwrap()
                .short_name()
        };
        assert_eq!(
            name("/usr/bin/python3 -I /tmp/x/watch.py --all"),
            "python3 watch.py"
        );
        assert_eq!(name("bash /tmp/guard.sh"), "bash guard.sh");
        assert_eq!(name("/bin/zsh -c while :; do :; done"), "zsh");
        assert_eq!(name("top"), "top");
    }

    #[test]
    fn a_description_says_how_long_each_program_runs() {
        let program = |pid, name: &str, started: &str| BackgroundProgram {
            pid,
            name: name.into(),
            started: started.into(),
        };
        let programs = [
            program(42, "just gate", "2031-01-01T10:00:00Z"),
            program(50, "node lazy.js", "2031-01-01T12:25:00Z"),
        ];
        assert_eq!(
            describe(&programs, "2031-01-01T12:31:00Z"),
            "just gate (PID 42, runs for 2 h 31), node lazy.js (PID 50, runs for 6 m)"
        );
    }
}
