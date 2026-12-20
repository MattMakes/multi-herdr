use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::types::{PlanFolder, PreRunIdea, RunRow, Stage, StageLine};

const PLANS_DIR: &str = "ai_docs/plans";
const STAGES: [&str; 6] = ["brief", "spec", "tickets", "build", "PR", "merged"];

pub(super) fn resolve(project_root: &Path, slug: &str, task_paths: &[&str]) -> Option<PlanFolder> {
    let plans = project_root.join(PLANS_DIR);
    let by_slug = plans.join(slug);
    if by_slug.is_dir() {
        return Some(folder(&by_slug));
    }
    task_paths
        .iter()
        .filter_map(|path| plan_slug(path))
        .map(|slug| plans.join(slug))
        .find(|dir| dir.is_dir())
        .map(|dir| folder(&dir))
}

fn plan_slug(path: &str) -> Option<&str> {
    let rest = path.split_once(PLANS_DIR)?.1.strip_prefix('/')?;
    rest.split('/')
        .next()
        .filter(|s| !s.is_empty() && *s != "..")
}

fn folder(dir: &Path) -> PlanFolder {
    PlanFolder {
        plan_dir: dir.to_string_lossy().into_owned(),
        has_brief: dir.join("brief.md").is_file(),
        has_spec: dir.join("spec.md").is_file(),
        has_map: dir.join("tickets/MAP.md").is_file() || dir.join("MAP.md").is_file(),
    }
}

pub(super) fn stage_line(run: &RunRow) -> StageLine {
    let current = if run.status == "done" {
        "merged"
    } else if run.pr_number.is_some() {
        "PR"
    } else {
        "build"
    };
    line(current, false)
}

pub(super) fn pre_run_ideas(runs: &[RunRow]) -> Vec<PreRunIdea> {
    let taken: BTreeSet<&str> = runs.iter().map(|r| r.slug.as_str()).collect();
    let roots: BTreeSet<&str> = runs.iter().map(|r| r.project_root.as_str()).collect();
    let mut ideas = Vec::new();
    for root in roots {
        for dir in plan_dirs(&Path::new(root).join(PLANS_DIR)) {
            let Some(slug) = dir.file_name().and_then(|n| n.to_str()).map(String::from) else {
                continue;
            };
            let found = folder(&dir);
            let current = if found.has_map {
                "tickets"
            } else if found.has_spec {
                "spec"
            } else if found.has_brief {
                "brief"
            } else {
                continue;
            };
            if taken.contains(slug.as_str()) {
                continue;
            }
            ideas.push(PreRunIdea {
                slug,
                plan_dir: found.plan_dir,
                stage_line: line(current, true),
                estimate: "not estimated",
            });
        }
    }
    ideas.sort_by(|a, b| (&a.slug, &a.plan_dir).cmp(&(&b.slug, &b.plan_dir)));
    ideas
}

fn plan_dirs(plans: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(plans) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

fn line(current: &'static str, is_pre_build: bool) -> StageLine {
    let at = STAGES.iter().position(|s| *s == current).unwrap_or(0);
    StageLine {
        current: current.to_string(),
        stages: STAGES
            .iter()
            .enumerate()
            .map(|(i, name)| Stage {
                name,
                state: match i.cmp(&at) {
                    std::cmp::Ordering::Less => "done",
                    std::cmp::Ordering::Equal => "current",
                    std::cmp::Ordering::Greater => "future",
                },
            })
            .collect(),
        is_pre_build,
    }
}
