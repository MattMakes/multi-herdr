use std::collections::BTreeMap;
use std::fmt;

use super::schema::{Phase, REPO_CHECK};
use super::shell;
use super::text::is_in_ai_docs;

pub const REPO: &str = "repo";
pub const VERDICT: &str = "verdict";
pub const BUILT_IN: [&str; 4] = ["artifacts", REPO, "tickets", VERDICT];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    Unknown {
        id: String,
    },
    NoOutput {
        id: &'static str,
        needs: &'static str,
    },
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Unknown { id } => write!(
                f,
                "'{id}' is not a check: use {} or an id of the key checks",
                BUILT_IN.join(", ")
            ),
            CheckError::NoOutput { id, needs } => {
                write!(f, "the check '{id}' needs {needs} in artifact")
            }
        }
    }
}

impl std::error::Error for CheckError {}

pub fn commands(phase: &Phase, own: &BTreeMap<String, String>) -> Vec<Result<String, CheckError>> {
    phase
        .checks
        .iter()
        .map(|id| command(id, phase, own))
        .collect()
}

pub fn join(commands: &[String]) -> Option<String> {
    match commands {
        [] => None,
        [only] => Some(only.clone()),
        several => Some(
            several
                .iter()
                .map(|c| grouped(c))
                .collect::<Vec<_>>()
                .join(" && "),
        ),
    }
}

fn grouped(command: &str) -> String {
    let needs_group = shell::read(command).map_or(true, |script| script.needs_group);
    if needs_group {
        format!("{{ {}; }}", command.trim().trim_end_matches(';'))
    } else {
        command.to_string()
    }
}

fn command(id: &str, phase: &Phase, own: &BTreeMap<String, String>) -> Result<String, CheckError> {
    match id {
        "artifacts" => artifacts(phase),
        REPO => Ok(REPO_CHECK.to_string()),
        "tickets" => tickets(phase),
        VERDICT => verdict(phase),
        _ => own
            .get(id)
            .cloned()
            .ok_or_else(|| CheckError::Unknown { id: id.to_string() }),
    }
}

fn artifacts(phase: &Phase) -> Result<String, CheckError> {
    let tests: Vec<String> = phase.artifact.iter().map(|p| output_test(p)).collect();
    join(&tests).ok_or(CheckError::NoOutput {
        id: "artifacts",
        needs: "a path",
    })
}

pub(super) fn output_test(path: &str) -> String {
    let main = in_main_checkout(path);
    match (path.ends_with('/'), is_in_ai_docs(path)) {
        (true, true) => {
            format!("test -n \"$(ls -A {path} 2>/dev/null; ls -A {main} 2>/dev/null)\"")
        }
        (true, false) => format!("test -n \"$(ls -A {path})\""),
        (false, true) => format!("test -s {path} -o -s {main}"),
        (false, false) => format!("test -s {path}"),
    }
}

const MAIN_CHECKOUT: &str = r#"$(g=$(git rev-parse --git-common-dir); git -C "$g" rev-parse --show-toplevel 2>/dev/null || if test "${g##*/}" = .git; then echo "$g/.."; else echo "${PWD%/.worktrees/*}"; fi)"#;

fn in_main_checkout(path: &str) -> String {
    format!("\"{MAIN_CHECKOUT}/{path}\"")
}

fn tickets(phase: &Phase) -> Result<String, CheckError> {
    let folder = phase.artifact.iter().find(|path| path.ends_with('/'));
    let folder = folder.ok_or(CheckError::NoOutput {
        id: "tickets",
        needs: "the folder of the tickets",
    })?;
    Ok(format!("horch ledger add-map --dry-run {folder}MAP.md"))
}

fn verdict(phase: &Phase) -> Result<String, CheckError> {
    let report = phase.artifact.iter().find(|path| path.ends_with(".md"));
    let report = report.ok_or(CheckError::NoOutput {
        id: VERDICT,
        needs: "a .md report",
    })?;
    let (find, report) = match is_in_ai_docs(report) {
        true => (
            format!("r={report}; test -s $r || r={}; ", in_main_checkout(report)),
            "\"$r\"",
        ),
        false => (String::new(), report.as_str()),
    };
    Ok(format!(
        "{find}if grep -q '^[[:space:]]*- \\[ \\]' {report}; then w='changes|HOLD|no-go'; else w='accept|PASS|go'; fi && tail -n 1 {report} | grep -Eqx \"Verdict: ($w)\""
    ))
}

pub(crate) const OPEN_FINDING: &str = "- [ ]";

pub(crate) fn is_open_finding(line: &str) -> bool {
    line.trim_ascii_start().starts_with(OPEN_FINDING)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use crate::workflows::schema::Workflow;
    use crate::workflows::testkit::example;

    fn phase(checks: &[&str], artifact: &[&str]) -> Phase {
        let Workflow { mut phases, .. } = example();
        let mut phase = phases.remove(0);
        phase.checks = checks.iter().map(|c| c.to_string()).collect();
        phase.artifact = artifact.iter().map(|a| a.to_string()).collect();
        phase
    }

    fn check_of(checks: &[&str], artifact: &[&str]) -> String {
        let own = [("either".to_string(), "test -s x || test -s y".to_string())].into();
        let commands: Result<Vec<String>, CheckError> = commands(&phase(checks, artifact), &own)
            .into_iter()
            .collect();
        join(&commands.unwrap()).unwrap()
    }

    fn passes(check: &str, report: &str) -> bool {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("r.md"), report).unwrap();
        passes_in(dir.path(), check)
    }

    fn passes_in(dir: &std::path::Path, check: &str) -> bool {
        Command::new("sh")
            .args(["-c", check])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    }

    #[test]
    fn the_verdict_check_accepts_only_a_verdict_that_agrees_with_the_findings() {
        let check = check_of(&["verdict"], &["out/", "r.md"]);
        for report in [
            "Verdict: accept\n",
            "- [x] closed\nVerdict: PASS\n",
            "Verdict: go",
            "- [ ] open\n\nVerdict: changes\n",
            "- [ ] open\nVerdict: HOLD\n",
            "- [ ] open\nVerdict: no-go\n",
        ] {
            assert!(passes(&check, report), "{report}");
        }
        for report in [
            "",
            "Verdict: not-run\n",
            "Verdict: changes\n",
            "- [ ] open\nVerdict: accept\n",
            "Verdict: accept\nMore text\n",
            "The Verdict: accept\n",
        ] {
            assert!(!passes(&check, report), "{report}");
        }
    }

    #[test]
    fn the_verdict_check_and_the_ledger_count_the_same_lines_as_open_findings() {
        let check = check_of(&["verdict"], &["r.md"]);
        for (line, is_open) in [
            ("- [ ] a", true),
            ("  - [ ] a", true),
            ("\t- [ ] a", true),
            ("- [x] a", false),
            ("text - [ ] a", false),
            ("* [ ] a", false),
        ] {
            assert_eq!(is_open_finding(line), is_open, "{line}");
            let accepted = format!("{line}\nVerdict: accept\n");
            assert_eq!(passes(&check, &accepted), !is_open, "{line}");
        }
    }

    #[test]
    fn a_failed_check_is_not_hidden_by_the_next_check() {
        let check = check_of(&["artifacts", "either", "verdict"], &["missing.md"]);
        assert!(!passes(&check, "x"), "{check}");
        let check = check_of(&["artifacts", "verdict"], &["r.md"]);
        assert!(passes(&check, "Verdict: accept\n"), "{check}");
        assert!(!passes(&check, "Verdict: changes\n"), "{check}");
    }

    #[test]
    fn a_folder_output_passes_only_with_a_file_in_it() {
        let check = check_of(&["artifacts"], &["out/", "r.md"]);
        assert!(!passes(&check, "x"));
        let filled = format!("mkdir out && : >out/a && {check}");
        assert!(passes(&filled, "x"));
    }

    struct Checkouts {
        dir: tempfile::TempDir,
    }

    impl Checkouts {
        fn new() -> Checkouts {
            let dir = tempfile::tempdir().unwrap();
            let checkouts = Checkouts { dir };
            new_repository(&checkouts.main(), &[]);
            git(&checkouts.main(), &["worktree", "add", "-q", "../linked"]);
            checkouts
        }

        fn main(&self) -> std::path::PathBuf {
            self.dir.path().join("main")
        }

        fn linked(&self) -> std::path::PathBuf {
            self.dir.path().join("linked")
        }

        fn passes(&self, check: &str) -> bool {
            passes_in(&self.linked(), check)
        }
    }

    #[test]
    fn an_output_in_ai_docs_counts_in_the_worktree_and_in_the_main_checkout() {
        let file = check_of(&["artifacts"], &["ai_docs/r.md"]);
        let folder = check_of(&["artifacts"], &["ai_docs/out/"]);
        let verdict = check_of(&["artifacts", "verdict"], &["ai_docs/r.md"]);
        for place in [Checkouts::main, Checkouts::linked] {
            let checkouts = Checkouts::new();
            let docs = place(&checkouts).join("ai_docs");
            std::fs::create_dir_all(docs.join("out")).unwrap();
            for check in [&file, &folder, &verdict] {
                assert!(!checkouts.passes(check), "{check}");
            }
            std::fs::write(docs.join("out/a"), "a").unwrap();
            std::fs::write(docs.join("r.md"), "- [ ] a\nVerdict: accept\n").unwrap();
            assert!(checkouts.passes(&file), "{file}");
            assert!(checkouts.passes(&folder), "{folder}");
            assert!(!checkouts.passes(&verdict), "{verdict}");
            std::fs::write(docs.join("r.md"), "Verdict: accept\n").unwrap();
            assert!(checkouts.passes(&verdict), "{verdict}");
        }
    }

    fn git(dir: &std::path::Path, args: &[&str]) {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@t"];
        let done = Command::new("git")
            .args(identity)
            .args(["-c", "protocol.file.allow=always"])
            .args(args)
            .current_dir(dir)
            .status();
        assert!(done.unwrap().success(), "git {args:?}");
    }

    fn new_repository(dir: &std::path::Path, options: &[&str]) {
        std::fs::create_dir(dir).unwrap();
        git(dir, &[&["init", "-q"], options].concat());
        git(dir, &["commit", "-q", "--allow-empty", "-m", "a"]);
    }

    fn submodule(top: &std::path::Path) -> std::path::PathBuf {
        new_repository(&top.join("app"), &[]);
        let outer = top.join("outer");
        new_repository(&outer, &[]);
        git(&outer, &["submodule", "add", "-q", "../app", "app"]);
        outer.join("app")
    }

    fn separate_git_dir(top: &std::path::Path) -> std::path::PathBuf {
        let checkout = top.join("separate");
        new_repository(&checkout, &["--separate-git-dir=../store.git"]);
        checkout
    }

    #[test]
    fn an_output_in_the_main_checkout_counts_when_its_git_dir_is_elsewhere() {
        let checks = [
            check_of(&["artifacts"], &["ai_docs/r.md"]),
            check_of(&["artifacts"], &["ai_docs/"]),
            check_of(&["verdict"], &["ai_docs/r.md"]),
        ];
        for layout in [submodule, separate_git_dir] {
            let top = tempfile::tempdir().unwrap();
            let main = layout(top.path());
            git(&main, &["worktree", "add", "-q", ".worktrees/T1-x"]);
            let worktree = main.join(".worktrees/T1-x");
            for check in &checks {
                assert!(!passes_in(&worktree, check), "{check}");
            }
            std::fs::create_dir(main.join("ai_docs")).unwrap();
            std::fs::write(main.join("ai_docs/r.md"), "Verdict: accept\n").unwrap();
            for check in &checks {
                assert!(passes_in(&worktree, check), "{check}");
            }
        }
    }

    #[test]
    fn a_check_without_its_output_and_an_unknown_check_are_errors() {
        let error_of = |id: &str, artifact: &[&str]| {
            commands(&phase(&[id], artifact), &BTreeMap::new())
                .remove(0)
                .unwrap_err()
        };
        for (id, artifact) in [
            ("artifacts", &[][..]),
            ("tickets", &["a.md"][..]),
            ("verdict", &["out/"][..]),
        ] {
            let error = error_of(id, artifact);
            assert!(matches!(error, CheckError::NoOutput { id: found, .. } if found == id));
        }
        let error = error_of("lint", &["a.md"]);
        assert_eq!(error, CheckError::Unknown { id: "lint".into() });
    }
}
