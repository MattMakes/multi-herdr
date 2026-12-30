use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;

use super::{Plan, PlanOptions};
use crate::taskledger::git::Git;
use crate::workflows::schema::Workflow;
use crate::workflows::slug;
use crate::workflows::text::{dedup, normalize};
use crate::workspace::paneshell::shell_word;

const FOLDER: &str = "earlier-runs";

pub struct EarlierReports {
    workflow: String,
    of_planned: Vec<Report>,
    of_switched_off: Vec<Report>,
}

struct Report {
    path: String,
    phase: String,
    is_on_disk: bool,
    is_in_index: bool,
    is_in_head: bool,
}

pub fn earlier_reports(
    workflow: &Workflow,
    plan: &Plan,
    options: &PlanOptions,
    git: &Git,
    repo: &Path,
) -> Result<EarlierReports> {
    let workflow = slug::in_workflow(workflow, &plan.answers);
    let (planned, switched_off) = outputs(&workflow, plan, options);
    let tracked = Tracked::of(git, repo)?;
    let found = |outputs: PhaseOfOutput| -> Result<Vec<Report>> {
        let reports = outputs
            .into_iter()
            .map(|(path, phase)| Report::find(&tracked, &path, phase));
        Ok(reports
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect())
    };
    Ok(EarlierReports {
        workflow: workflow.id.clone(),
        of_planned: found(planned)?,
        of_switched_off: found(switched_off)?,
    })
}

struct Tracked<'a> {
    git: &'a Git,
    repo: &'a Path,
    is_repository: bool,
    has_commit: bool,
}

impl<'a> Tracked<'a> {
    fn of(git: &'a Git, repo: &'a Path) -> Result<Tracked<'a>> {
        let is_repository = repo.ancestors().any(|dir| dir.join(".git").exists());
        let head = ["rev-parse", "--verify", "--quiet", "HEAD"];
        Ok(Tracked {
            git,
            repo,
            is_repository,
            has_commit: is_repository && git.try_run(repo, &head)?.ok,
        })
    }

    fn in_index(&self, path: &str) -> Result<bool> {
        Ok(self.is_repository && self.lists(&["ls-files", "--", path])?)
    }

    fn in_head(&self, path: &str) -> Result<bool> {
        Ok(self.has_commit && self.lists(&["ls-tree", "HEAD", "--", path])?)
    }

    fn lists(&self, args: &[&str]) -> Result<bool> {
        Ok(!self.git.run(self.repo, args)?.is_empty())
    }
}

type PhaseOfOutput<'a> = BTreeMap<String, &'a str>;

fn outputs<'a>(
    workflow: &'a Workflow,
    plan: &'a Plan,
    options: &PlanOptions,
) -> (PhaseOfOutput<'a>, PhaseOfOutput<'a>) {
    let (skipped, not_skipped): (Vec<_>, Vec<_>) = workflow
        .phases
        .iter()
        .partition(|phase| options.skip.contains(&phase.id));
    let mut accepted: BTreeSet<String> =
        options.keep_reports.iter().map(|p| normalize(p)).collect();
    accepted.extend(skipped.iter().flat_map(|phase| phase.written_paths()));

    let mut planned = PhaseOfOutput::new();
    for ticket in &plan.tickets {
        let paths = ticket.written_paths().into_iter();
        for path in paths.filter(|p| !accepted.contains(p)) {
            planned.entry(path).or_insert(&ticket.id);
        }
    }
    let is_planned = |id: &str| plan.tickets.iter().any(|ticket| ticket.id == id);
    let mut switched_off = PhaseOfOutput::new();
    for phase in not_skipped.iter().filter(|phase| !is_planned(&phase.id)) {
        let paths = phase.written_paths().into_iter();
        for path in paths.filter(|p| !accepted.contains(p)) {
            if !planned.contains_key(&path) {
                switched_off.entry(path).or_insert(&phase.id);
            }
        }
    }
    (planned, switched_off)
}

impl Report {
    fn find(tracked: &Tracked, path: &str, phase: &str) -> Result<Option<Report>> {
        let bare = path.trim_end_matches('/');
        let report = Report {
            path: path.to_string(),
            phase: phase.to_string(),
            is_on_disk: is_output(&tracked.repo.join(path)),
            is_in_index: tracked.in_index(bare)?,
            is_in_head: tracked.in_head(bare)?,
        };
        Ok((report.is_on_disk || report.is_in_head).then_some(report))
    }

    fn bare_path(&self) -> &str {
        self.path.trim_end_matches('/')
    }
}

fn is_output(path: &Path) -> bool {
    match std::fs::read_dir(path) {
        Ok(mut entries) => entries.next().is_some(),
        Err(_) => path.exists(),
    }
}

impl EarlierReports {
    pub fn warnings(&self) -> Vec<String> {
        let warning = |report: &Report| {
            format!(
                "{} exists, and phase {}, which writes it, is not in the plan: \
                 a later phase can read this old report as if it were new",
                report.path, report.phase
            )
        };
        self.of_switched_off.iter().map(warning).collect()
    }

    pub fn refusal(&self, repo: &Path) -> Option<String> {
        if self.of_planned.is_empty() {
            return None;
        }
        let named: String = self
            .of_planned
            .iter()
            .map(|report| format!("  {} (phase {})\n", report.path, report.phase))
            .collect();
        let commands: String = self
            .move_commands(repo)
            .iter()
            .map(|command| format!("    {command}\n"))
            .collect();
        Some(format!(
            "these outputs of the plan exist already, so a phase can pass its Check with \
             the report of an earlier run:\n{named}\
             Move them away in {}, then plan again:\n{commands}\
             When a phase is complete and must not run again, leave it out with --skip <id>.\n\
             To keep an old report on purpose, pass --keep-report <path> for each one.",
            repo.display()
        ))
    }

    fn move_commands(&self, repo: &Path) -> Vec<String> {
        let number = self.first_free_number(repo);
        let mut folders = Vec::new();
        let mut moves = Vec::new();
        let mut committed = Vec::new();
        for report in &self.of_planned {
            let from = report.bare_path();
            let (root, rest) = self.destination(from, number);
            if report.is_in_head {
                committed.push(from.to_string());
            }
            if !report.is_on_disk {
                continue;
            }
            let to = format!("{root}/{rest}");
            let folder = to.rsplit_once('/').map_or("", |(folder, _)| folder);
            folders.push(format!("mkdir -p -- {}", shell_word(folder)));
            let paths = format!("{} {}", shell_word(from), shell_word(&to));
            if report.is_in_index {
                moves.push(format!("git mv -- {paths}"));
                committed.push(root);
            } else {
                moves.push(format!("mv -- {paths}"));
            }
        }
        let mut commands = dedup(folders);
        commands.extend(moves);
        if !committed.is_empty() {
            let committed: Vec<String> = dedup(committed).iter().map(|p| shell_word(p)).collect();
            commands.push(format!(
                "git commit -m \"Move the reports of an earlier run\" -- {}",
                committed.join(" ")
            ));
        }
        commands
    }

    fn first_free_number(&self, repo: &Path) -> usize {
        let is_taken = |number: &usize| {
            self.of_planned.iter().any(|report| {
                let (root, _) = self.destination(report.bare_path(), *number);
                repo.join(root).exists()
            })
        };
        (1..).find(|number| !is_taken(number)).unwrap_or(1)
    }

    fn destination<'a>(&self, path: &'a str, number: usize) -> (String, &'a str) {
        let name = format!("{FOLDER}/{}-{number}", self.workflow);
        match path.split_once('/') {
            Some((top, rest)) => (format!("{top}/{name}"), rest),
            None => (name, path),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn report(path: &str, is_in_git: bool) -> Report {
        Report {
            path: path.into(),
            phase: "01".into(),
            is_on_disk: true,
            is_in_index: is_in_git,
            is_in_head: is_in_git,
        }
    }

    #[test]
    fn the_move_commands_quote_the_value() {
        let repo = tempfile::tempdir().unwrap();
        let reports = EarlierReports {
            workflow: "wf".into(),
            of_planned: vec![report("-d/$(a) `b`.md", true), report("d/c'd\ne.md", false)],
            of_switched_off: Vec::new(),
        };
        assert_eq!(
            reports.move_commands(repo.path()),
            [
                "mkdir -p -- -d/earlier-runs/wf-1",
                "mkdir -p -- d/earlier-runs/wf-1",
                "git mv -- '-d/$(a) `b`.md' '-d/earlier-runs/wf-1/$(a) `b`.md'",
                "mv -- 'd/c'\\''d\ne.md' 'd/earlier-runs/wf-1/c'\\''d\ne.md'",
                "git commit -m \"Move the reports of an earlier run\" -- '-d/$(a) `b`.md' -d/earlier-runs/wf-1",
            ]
        );
    }
}
