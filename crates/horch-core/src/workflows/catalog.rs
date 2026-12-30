use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use horch_marketplace::yaml;

use super::schema::{FinalSteps, Workflow};
use crate::digest::sha256_bytes;

include!(concat!(env!("OUT_DIR"), "/bundled_workflows.rs"));

pub const FOLDER: &str = "workflows";
pub const FINAL_FILE: &str = "_final.yaml";
const WORKFLOW_FILE: &str = "workflow.yaml";
const GUIDE_FILE: &str = "guide.md";
const SHOW_COMMAND: &str = "horch workflow show ";

#[derive(Debug, Clone)]
pub struct WorkflowCatalog {
    dir: Option<PathBuf>,
    files: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum LoadError {
    NotAWorkflow {
        id: String,
    },
    Unreadable {
        file: String,
        source: Box<serde_saphyr::Error>,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NotAWorkflow { id } => write!(
                f,
                "'{id}' is not a workflow: {} does not exist. Run horch workflow list",
                spec_path(id)
            ),
            LoadError::Unreadable { file, source } => write!(f, "{file}: {source}"),
        }
    }
}

impl std::error::Error for LoadError {}

pub fn spec_path(id: &str) -> String {
    format!("{FOLDER}/{id}/{WORKFLOW_FILE}")
}

pub fn guide_path(id: &str) -> String {
    format!("{FOLDER}/{id}/{GUIDE_FILE}")
}

pub fn final_path() -> String {
    format!("{FOLDER}/{FINAL_FILE}")
}

pub fn is_source(text: &str) -> bool {
    text.starts_with(SHOW_COMMAND) || Path::new(text).ends_with(WORKFLOW_FILE)
}

impl WorkflowCatalog {
    pub fn bundled() -> WorkflowCatalog {
        WorkflowCatalog {
            dir: None,
            files: BUNDLED_WORKFLOW_FILES
                .iter()
                .map(|(path, text)| (path.to_string(), text.to_string()))
                .collect(),
        }
    }

    pub fn from_dir(dir: &Path) -> Result<WorkflowCatalog> {
        let mut files = BTreeMap::new();
        let shared = dir.join(FINAL_FILE);
        files.insert(FINAL_FILE.to_string(), read(&shared)?);
        let entries =
            std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?;
        for entry in entries {
            let entry = entry.with_context(|| format!("reading {}", dir.display()))?;
            let id = entry.file_name().to_string_lossy().into_owned();
            for name in [WORKFLOW_FILE, GUIDE_FILE] {
                let path = entry.path().join(name);
                if path.is_file() {
                    files.insert(format!("{id}/{name}"), read(&path)?);
                }
            }
        }
        Ok(WorkflowCatalog {
            dir: Some(canonical(dir)?),
            files,
        })
    }

    pub fn source(&self, id: &str, project: &Path) -> Result<String> {
        let Some(dir) = &self.dir else {
            return Ok(format!("{SHOW_COMMAND}{id} --yaml"));
        };
        let file = dir.join(id).join(WORKFLOW_FILE);
        let project = canonical(project)?;
        let shown = file.strip_prefix(&project).unwrap_or(&file);
        Ok(shown.display().to_string())
    }

    pub fn ids(&self) -> Vec<String> {
        self.files
            .keys()
            .filter_map(|path| path.strip_suffix(WORKFLOW_FILE)?.strip_suffix('/'))
            .map(str::to_string)
            .collect()
    }

    pub fn yaml(&self, id: &str) -> Result<&str, LoadError> {
        self.file(id, WORKFLOW_FILE)
            .ok_or_else(|| LoadError::NotAWorkflow { id: id.to_string() })
    }

    pub fn revision(&self, id: &str) -> Result<String, LoadError> {
        Ok(sha256_bytes(self.yaml(id)?.as_bytes()).hex())
    }

    pub fn guide(&self, id: &str) -> Option<&str> {
        self.file(id, GUIDE_FILE)
    }

    pub fn load(&self, id: &str) -> Result<Workflow, LoadError> {
        yaml::from_str(self.yaml(id)?).map_err(|source| LoadError::Unreadable {
            file: spec_path(id),
            source: Box::new(source),
        })
    }

    pub fn final_steps(&self) -> Result<FinalSteps, LoadError> {
        let text = self.files.get(FINAL_FILE).map_or("", String::as_str);
        yaml::from_str(text).map_err(|source| LoadError::Unreadable {
            file: final_path(),
            source: Box::new(source),
        })
    }

    fn file(&self, id: &str, name: &str) -> Option<&str> {
        self.files.get(&format!("{id}/{name}")).map(String::as_str)
    }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

fn canonical(path: &Path) -> Result<PathBuf> {
    path.canonicalize()
        .with_context(|| format!("reading {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::testkit::{example_files, EXAMPLE};

    #[test]
    fn a_folder_gives_its_workflows_their_guides_and_the_final_steps() {
        let dir = example_files(|_, text| text.to_string());
        std::fs::write(dir.path().join("README.md"), "rules").unwrap();
        let catalog = WorkflowCatalog::from_dir(dir.path()).unwrap();
        assert_eq!(catalog.ids(), [EXAMPLE]);
        assert_eq!(catalog.load(EXAMPLE).unwrap().phases.len(), 10);
        assert!(catalog.guide(EXAMPLE).unwrap().contains("## Next workflow"));
        assert!(catalog.final_steps().unwrap().contains_key("demo"));
    }

    #[test]
    fn a_folder_without_the_final_steps_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = WorkflowCatalog::from_dir(dir.path()).unwrap_err();
        assert!(format!("{error:#}").contains(FINAL_FILE), "{error:#}");
    }

    #[test]
    fn an_absent_workflow_and_a_file_that_does_not_parse_are_different_errors() {
        let dir = example_files(|path, text| match path {
            FINAL_FILE => text.to_string(),
            _ => "version: [".to_string(),
        });
        let catalog = WorkflowCatalog::from_dir(dir.path()).unwrap();
        assert!(matches!(
            catalog.load(EXAMPLE),
            Err(LoadError::Unreadable { file, .. }) if file == spec_path(EXAMPLE)
        ));
        assert!(matches!(
            catalog.load("wf-other"),
            Err(LoadError::NotAWorkflow { id }) if id == "wf-other"
        ));
    }

    #[test]
    fn the_binary_holds_the_shared_final_steps() {
        let steps = WorkflowCatalog::bundled().final_steps().unwrap();
        let names: Vec<&str> = steps.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            ["demo", "docs", "release-check", "run-gate", "run-pr"]
        );
    }
}
