use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::{Plan, PlanOptions};
use crate::taskledger::git::Git;
use crate::workflows::schema::Workflow;
use crate::workflows::text::{dedup, normalize};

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
) -> EarlierReports {
    let (planned, switched_off) = outputs(workflow, plan, options);
    let found = |outputs: PhaseOfOutput| {
        let reports = outputs
            .into_iter()
            .filter_map(|(path, phase)| Report::find(git, repo, path, phase));
        reports.collect()
    };
    EarlierReports {
        workflow: workflow.id.clone(),
        of_planned: found(planned),
        of_switched_off: found(switched_off),
    }
}

type PhaseOfOutput<'a> = BTreeMap<&'a str, &'a str>;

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
    accepted.extend(skipped.iter().flat_map(|phase| phase.artifact.clone()));

    let mut planned = PhaseOfOutput::new();
    for ticket in &plan.tickets {
        for path in ticket.artifacts.iter().filter(|p| !accepted.contains(*p)) {
            planned.entry(path).or_insert(&ticket.id);
        }
    }
    let is_planned = |id: &str| plan.tickets.iter().any(|ticket| ticket.id == id);
    let mut switched_off = PhaseOfOutput::new();
    for phase in not_skipped.iter().filter(|phase| !is_planned(&phase.id)) {
        for path in phase.artifact.iter().filter(|p| !accepted.contains(*p)) {
            if !planned.contains_key(path.as_str()) {
                switched_off.entry(path).or_insert(&phase.id);
            }
        }
    }
    (planned, switched_off)
}

impl Report {
    fn find(git: &Git, repo: &Path, path: &str, phase: &str) -> Option<Report> {
        let bare = path.trim_end_matches('/');
        let in_head = format!("HEAD:./{bare}");
        let git_finds = |args: &[&str]| git.try_run(repo, args).is_ok_and(|out| out.ok);
        let report = Report {
            path: path.to_string(),
            phase: phase.to_string(),
            is_on_disk: is_output(&repo.join(path)),
            is_in_index: git_finds(&["ls-files", "--error-unmatch", "--", bare]),
            is_in_head: git_finds(&["rev-parse", "--verify", "--quiet", &in_head]),
        };
        (report.is_on_disk || report.is_in_head).then_some(report)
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
            folders.push(format!("mkdir -p {folder}"));
            if report.is_in_index {
                moves.push(format!("git mv {from} {to}"));
                committed.push(root);
            } else {
                moves.push(format!("mv {from} {to}"));
            }
        }
        let mut commands = dedup(folders);
        commands.extend(moves);
        if !committed.is_empty() {
            commands.push(format!(
                "git commit -m \"Move the reports of an earlier run\" -- {}",
                dedup(committed).join(" ")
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
