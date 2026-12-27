use std::path::Path;
use std::sync::OnceLock;

use super::catalog::{WorkflowCatalog, FINAL_FILE};
use super::schema::{FinalSteps, Workflow};
use crate::roster::Roster;
use crate::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use crate::skills::SkillCatalog;

pub(super) const EXAMPLE: &str = "wf-new-feature";
pub(super) const EXAMPLE_YAML: &str = include_str!("testdata/wf-new-feature/workflow.yaml");
const EXAMPLE_GUIDE: &str = include_str!("testdata/wf-new-feature/guide.md");
const FINAL_YAML: &str = include_str!("../../../../workflows/_final.yaml");

pub(super) fn example() -> Workflow {
    serde_yaml::from_str(EXAMPLE_YAML).unwrap()
}

pub(super) fn final_steps() -> FinalSteps {
    serde_yaml::from_str(FINAL_YAML).unwrap()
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

pub(super) fn skills() -> &'static SkillCatalog {
    static SKILLS: OnceLock<SkillCatalog> = OnceLock::new();
    SKILLS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let bundled = SkillCatalog::bundled().unwrap();
        for id in bundled.entries().map(|e| e.id.as_str()).chain(["ui-demo"]) {
            write_skill(dir.path(), id);
        }
        Inputs::load(SkillsFrom::Dir(dir.path()), TeammatesFrom::Roster(roster()))
            .unwrap()
            .catalog
    })
}

fn write_skill(dir: &Path, id: &str) {
    let folder = dir.join(id);
    std::fs::create_dir_all(&folder).unwrap();
    let text = format!("---\nname: {id}\ndescription: The skill {id}.\n---\n# {id}\n");
    std::fs::write(folder.join("SKILL.md"), text).unwrap();
}
