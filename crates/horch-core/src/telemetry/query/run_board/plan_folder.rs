use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use super::types::{
    Fact, PlanFolder, PreRunIdea, RunRow, RunSnapshot, Stage, StageLine, TaskRow, TaskState,
};
use super::Index;
use crate::taskledger::runs::SOLO_PREFIX;

const PLANS_DIR: &str = "ai_docs/plans";
const PRESENT: &str = "present";
const PENDING: &str = "pending";
const NOT_FOUND: &str = "not_found";
const ACTIVE: &str = "active";
const DONE: &str = "done";
const NOT_APPLICABLE: &str = "not_applicable";
const NOT_RECORDED: &str = "not_recorded";
const ABANDONED: &str = "abandoned";
const UNKNOWN: &str = "unknown";
const PRE_BUILD: [&str; 4] = ["brief", "spec", "tickets", UNKNOWN];

pub(super) fn resolve(project_root: &Path, slug: &str, tasks: &[TaskRow]) -> Option<PlanFolder> {
    let plans = project_root.join(PLANS_DIR);
    if let Some(dir) = plan_dir(&plans, slug) {
        return Some(folder(&dir));
    }
    most_referenced_slug(project_root, &plans, tasks)
        .and_then(|slug| plan_dir(&plans, &slug))
        .map(|dir| folder(&dir))
}

pub(super) fn stage_line(index: &Index<'_>, plan_folder: &Fact<PlanFolder>) -> StageLine {
    let run = &index.snapshot.run;
    let found = match plan_folder {
        Fact::Recorded { value } => Some(value),
        Fact::NotRecorded { .. } => None,
    };
    let build = build_state(index);
    let merged = merged_state(index, build);
    let pr_applicable = !run.is_local_only();
    let pr = if !pr_applicable {
        NOT_APPLICABLE
    } else if merged == DONE {
        DONE
    } else if pr_opened(index) {
        ACTIVE
    } else {
        PENDING
    };
    StageStates {
        brief: file_stage(found.map(|f| f.has_brief), false),
        spec: file_stage(found.map(|f| f.has_spec), has_local_spec(index)),
        tickets: file_stage(found.map(|f| f.has_map), has_planned_task(index)),
        build,
        pr,
        last: (if pr_applicable { "merged" } else { "closed" }, merged),
        pr_applicable,
        abandoned: run.status == ABANDONED && run.ended_at.is_some_and(|end| end <= index.at),
    }
    .line()
}

pub(super) fn pre_run_ideas(runs: &[RunRow], active: &[RunSnapshot]) -> Vec<PreRunIdea> {
    let mut taken: BTreeSet<(&str, String)> = runs
        .iter()
        .map(|r| (r.project_root.as_str(), r.slug.clone()))
        .collect();
    for snapshot in active {
        let root = snapshot.run.project_root.as_str();
        for task in &snapshot.tasks {
            for path in task_paths(task) {
                if let Some(slug) = referenced_slug(Path::new(root), path) {
                    taken.insert((root, slug));
                }
            }
        }
    }
    let roots: BTreeSet<&str> = runs.iter().map(|r| r.project_root.as_str()).collect();
    let mut ideas: Vec<PreRunIdea> = roots
        .into_iter()
        .flat_map(|root| unmatched_ideas(root, &taken))
        .collect();
    ideas.sort_by(|a, b| (&a.slug, &a.plan_dir).cmp(&(&b.slug, &b.plan_dir)));
    ideas
}

struct StageStates {
    brief: &'static str,
    spec: &'static str,
    tickets: &'static str,
    build: &'static str,
    pr: &'static str,
    last: (&'static str, &'static str),
    pr_applicable: bool,
    abandoned: bool,
}

impl StageStates {
    fn line(self) -> StageLine {
        let current = self.current();
        let mut stages: Vec<Stage> = [
            ("brief", self.brief),
            ("spec", self.spec),
            ("tickets", self.tickets),
            ("build", self.build),
            ("PR", self.pr),
            self.last,
        ]
        .into_iter()
        .map(|(name, state)| Stage { name, state })
        .collect();
        if current == ABANDONED {
            let reached = [PRESENT, ACTIVE, DONE];
            if let Some(furthest) = stages.iter_mut().rev().find(|s| reached.contains(&s.state)) {
                furthest.state = ABANDONED;
            }
        }
        StageLine {
            current: current.to_string(),
            stages,
            is_pre_build: PRE_BUILD.contains(&current),
        }
    }

    fn current(&self) -> &'static str {
        let (last_name, last_state) = self.last;
        if last_state == DONE {
            last_name
        } else if self.abandoned {
            ABANDONED
        } else if self.pr_applicable && self.build == DONE {
            "PR"
        } else if self.build == ACTIVE || self.build == DONE {
            "build"
        } else if self.tickets == PRESENT {
            "tickets"
        } else if self.spec == PRESENT {
            "spec"
        } else if self.brief == PRESENT {
            "brief"
        } else {
            UNKNOWN
        }
    }
}

fn file_stage(in_folder: Option<bool>, task_evidence: bool) -> &'static str {
    match (in_folder, task_evidence) {
        (Some(true), _) | (_, true) => PRESENT,
        (None, false) => NOT_FOUND,
        (Some(false), false) => PENDING,
    }
}

fn build_state(index: &Index<'_>) -> &'static str {
    let states: Vec<TaskState> = index
        .snapshot
        .tasks
        .iter()
        .filter(|t| t.is_work())
        .filter_map(|t| index.states.get(t.task_id.as_str()).map(|s| s.state))
        .filter(|s| !matches!(s, TaskState::Future | TaskState::Cancelled))
        .collect();
    if states.is_empty() {
        PENDING
    } else if states.iter().any(|s| s.is_open()) {
        ACTIVE
    } else {
        DONE
    }
}

fn merged_state(index: &Index<'_>, build: &str) -> &'static str {
    let run = &index.snapshot.run;
    let closed = run.status == DONE && run.ended_at.is_some_and(|end| end <= index.at);
    if closed {
        DONE
    } else if !run.is_local_only() && build == DONE && pr_opened(index) {
        NOT_RECORDED
    } else {
        PENDING
    }
}

fn pr_opened(index: &Index<'_>) -> bool {
    let mut opened = index
        .snapshot
        .events
        .iter()
        .filter(|e| e.kind == "pr_updated")
        .peekable();
    let replayed = opened.peek().is_none() || opened.any(|e| e.at <= index.at);
    index.snapshot.run.pr_number.is_some() && replayed
}

fn has_local_spec(index: &Index<'_>) -> bool {
    let root = Path::new(&index.snapshot.run.project_root);
    index
        .snapshot
        .tasks
        .iter()
        .filter_map(|t| t.spec_ref.as_deref())
        .filter(|p| !p.contains("://"))
        .any(|p| root.join(p).is_file())
}

fn has_planned_task(index: &Index<'_>) -> bool {
    !index.snapshot.run.slug.starts_with(SOLO_PREFIX)
        && index.snapshot.tasks.iter().any(|t| {
            t.is_work()
                && t.task_file.is_some()
                && index
                    .states
                    .get(t.task_id.as_str())
                    .is_some_and(|s| s.state != TaskState::Future)
        })
}

fn most_referenced_slug(project_root: &Path, plans: &Path, tasks: &[TaskRow]) -> Option<String> {
    let mut counts: BTreeMap<String, (usize, i64)> = BTreeMap::new();
    for task in tasks {
        let slugs: BTreeSet<String> = task_paths(task)
            .filter_map(|p| referenced_slug(project_root, p))
            .collect();
        for slug in slugs {
            let (tasks, first_seq) = counts.entry(slug).or_insert((0, task.seq));
            *tasks += 1;
            *first_seq = (*first_seq).min(task.seq);
        }
    }
    counts
        .into_iter()
        .filter(|(slug, _)| plan_dir(plans, slug).is_some())
        .max_by(|(a, (a_tasks, a_seq)), (b, (b_tasks, b_seq))| {
            a_tasks.cmp(b_tasks).then(b_seq.cmp(a_seq)).then(b.cmp(a))
        })
        .map(|(slug, _)| slug)
}

fn task_paths(task: &TaskRow) -> impl Iterator<Item = &str> {
    [task.spec_ref.as_deref(), task.task_file.as_deref()]
        .into_iter()
        .flatten()
        .filter(|p| !p.contains("://"))
}

fn referenced_slug(project_root: &Path, path: &str) -> Option<String> {
    let path = Path::new(path);
    let relative = if path.is_absolute() {
        let canonical_root = project_root.canonicalize().ok();
        path.strip_prefix(project_root)
            .ok()
            .or_else(|| path.strip_prefix(canonical_root.as_deref()?).ok())?
            .to_path_buf()
    } else {
        path.to_path_buf()
    };
    let parts: Vec<Component<'_>> = relative.components().collect();
    let plans: Vec<Component<'_>> = Path::new(PLANS_DIR).components().collect();
    let all_normal = parts.iter().all(|c| matches!(c, Component::Normal(_)));
    if !all_normal || parts.len() <= plans.len() + 1 || parts[..plans.len()] != plans[..] {
        return None;
    }
    parts[plans.len()].as_os_str().to_str().map(String::from)
}

fn plan_dir(plans: &Path, slug: &str) -> Option<PathBuf> {
    let is_plain_name =
        !slug.is_empty() && slug != "." && slug != ".." && !slug.contains(['/', '\\']);
    if !is_plain_name {
        return None;
    }
    let dir = plans.join(slug);
    let target = dir.canonicalize().ok()?;
    let plans_root = plans.canonicalize().ok()?;
    let inside = target.starts_with(&plans_root) && target != plans_root;
    (inside && target.is_dir()).then_some(dir)
}

fn folder(dir: &Path) -> PlanFolder {
    PlanFolder {
        plan_dir: dir.to_string_lossy().into_owned(),
        has_brief: dir.join("brief.md").is_file(),
        has_spec: dir.join("spec.md").is_file(),
        has_map: dir.join("tickets/MAP.md").is_file() || dir.join("MAP.md").is_file(),
    }
}

fn unmatched_ideas(root: &str, taken: &BTreeSet<(&str, String)>) -> Vec<PreRunIdea> {
    let plans = Path::new(root).join(PLANS_DIR);
    let Ok(entries) = std::fs::read_dir(&plans) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|slug| !taken.contains(&(root, slug.clone())))
        .filter_map(|slug| {
            let found = folder(&plan_dir(&plans, &slug)?);
            let line = idea_line(&found);
            (line.current != UNKNOWN).then_some(PreRunIdea {
                slug,
                plan_dir: found.plan_dir,
                stage_line: line,
                estimate: "not estimated",
            })
        })
        .collect()
}

fn idea_line(found: &PlanFolder) -> StageLine {
    StageStates {
        brief: file_stage(Some(found.has_brief), false),
        spec: file_stage(Some(found.has_spec), false),
        tickets: file_stage(Some(found.has_map), false),
        build: PENDING,
        pr: PENDING,
        last: ("merged", PENDING),
        pr_applicable: true,
        abandoned: false,
    }
    .line()
}
