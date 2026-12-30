use std::sync::OnceLock;

use horch_marketplace::yaml;

use super::catalog::{WorkflowCatalog, FINAL_FILE};
use super::schema::{FinalSteps, Workflow};
use crate::roster::Roster;
use crate::routing::runs_on::{Computer, ThisComputer};
use crate::skills::SkillCatalog;

pub(super) const EXAMPLE: &str = "wf-new-feature";
pub(super) const EXAMPLE_YAML: &str = include_str!("testdata/wf-new-feature/workflow.yaml");
const EXAMPLE_GUIDE: &str = include_str!("testdata/wf-new-feature/guide.md");
const FINAL_YAML: &str = include_str!("../../../../workflows/_final.yaml");

pub(super) fn example() -> Workflow {
    yaml::from_str(EXAMPLE_YAML).unwrap()
}

pub(super) fn with_slug_in_each_path(text: &str) -> String {
    let block_style: crate::yaml::Value = yaml::from_str(text).unwrap();
    let text = crate::yaml::to_string(&block_style).unwrap();
    text.replace("docs/feature/", "docs/{slug}/")
}

pub(super) fn final_steps() -> FinalSteps {
    yaml::from_str(FINAL_YAML).unwrap()
}

pub(super) fn example_files(edit: impl Fn(&str, &str) -> String) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(EXAMPLE)).unwrap();
    for (path, text) in [
        (FINAL_FILE, FINAL_YAML),
        ("wf-new-feature/workflow.yaml", EXAMPLE_YAML),
        ("wf-new-feature/guide.md", EXAMPLE_GUIDE),
    ] {
        std::fs::write(dir.path().join(path), edit(path, text)).unwrap();
    }
    dir
}

pub(super) fn example_catalog(edit: impl Fn(&str, &str) -> String) -> WorkflowCatalog {
    WorkflowCatalog::from_dir(example_files(edit).path()).unwrap()
}

pub(super) fn roster() -> &'static Roster {
    static ROSTER: OnceLock<Roster> = OnceLock::new();
    ROSTER.get_or_init(|| Roster::builtin().unwrap())
}

pub(super) fn computer() -> &'static ThisComputer {
    static COMPUTER: OnceLock<ThisComputer> = OnceLock::new();
    COMPUTER.get_or_init(|| ThisComputer::new(Box::new(Computer::with_every_harness)))
}

pub(super) fn skills() -> &'static SkillCatalog {
    static SKILLS: OnceLock<SkillCatalog> = OnceLock::new();
    SKILLS.get_or_init(|| SkillCatalog::bundled().unwrap())
}
