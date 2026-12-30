use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::catalog::{LoadError, WorkflowCatalog};
use super::graph::{id_of, is_id, Graph, GraphError, Problem, ID_FORM, MAX_ID};
use super::share;
use super::validate::Surroundings;
use crate::digest::sha256_bytes;
use crate::fsx::{self, DirLock, DirLockGuard, FsxError};

const FOLDER: &str = "workflows";
const EXTENSION: &str = "json";
const NAME_OF_AN_IMPORT: &str = "Imported workflow";
const LOCK: &str = "save";
const LOCK_IS_STALE_AFTER: Duration = Duration::from_secs(60);
const LOCK_WAIT: Duration = Duration::from_secs(5);
const FILE_MODE: u32 = 0o600;

#[derive(Debug, Clone)]
pub struct NamedWorkflows {
    dir: PathBuf,
}

#[derive(Debug)]
pub struct Stored {
    pub id: String,
    pub revision: String,
    pub text: String,
    pub graph: Result<Graph, GraphError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub id: String,
    pub revision: String,
}

#[derive(Debug)]
pub enum StoreError {
    BadId { id: String },
    NameGivesNoId { name: String },
    NameIsTaken { name: String, by: String },
    IdIsTaken { id: String, by: String },
    Absent { id: String },
    NoTeammate { name: String },
    Conflict { id: String, on_disk: Option<String> },
    Refused { source: GraphError },
    NotApprovedByTheOperator { nodes: Vec<String> },
    BuiltIn { source: LoadError },
    File { source: FsxError },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::BadId { id } => write!(
                f,
                "'{}' is not the id of a named workflow: use {ID_FORM}",
                id.escape_debug()
            ),
            StoreError::NameGivesNoId { name } => write!(
                f,
                "the name '{}' gives no id: use letters or digits, and do not start with 'wf'",
                name.escape_debug()
            ),
            StoreError::NameIsTaken { name, by } => write!(
                f,
                "the workflow '{by}' has the name '{name}': choose another name"
            ),
            StoreError::IdIsTaken { id, by } => write!(
                f,
                "the name gives the id '{id}', which the workflow '{by}' has: choose another name"
            ),
            StoreError::Absent { id } => write!(f, "there is no named workflow '{id}'"),
            StoreError::NoTeammate { name } => write!(
                f,
                "'{}' is not in the roster; list the teammates with horch teammates",
                name.escape_debug()
            ),
            StoreError::Conflict { id, on_disk: Some(_) } => write!(
                f,
                "the workflow '{id}' on disk is not the one that you opened: load it again, or save under another name"
            ),
            StoreError::Conflict { id, on_disk: None } => write!(
                f,
                "the workflow '{id}' was deleted after you opened it: save it as a new workflow"
            ),
            StoreError::NotApprovedByTheOperator { nodes } => write!(
                f,
                "node {}: only the operator approves a model, and this is a fleet pane: remove approved, or ask the operator to approve it in the page",
                nodes.join(", ")
            ),
            StoreError::Refused { .. } => f.write_str("the workflow cannot be saved"),
            StoreError::BuiltIn { .. } => f.write_str("a built-in workflow cannot be read"),
            StoreError::File { .. } => f.write_str("a file of the named workflows failed"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Refused { source } => Some(source),
            StoreError::BuiltIn { source } => Some(source),
            StoreError::File { source } => Some(source),
            _ => None,
        }
    }
}

impl From<FsxError> for StoreError {
    fn from(source: FsxError) -> Self {
        StoreError::File { source }
    }
}

impl From<GraphError> for StoreError {
    fn from(source: GraphError) -> Self {
        StoreError::Refused { source }
    }
}

impl Stored {
    fn of(id: &str, text: String) -> Stored {
        let graph = Graph::parse(&text).and_then(|graph| match graph.id == id {
            true => Ok(graph),
            false => {
                let text = format!(
                    "the id '{}' is not the name of the file {id}.json",
                    graph.id
                );
                let problems = vec![Problem::of_graph(text)];
                Err(GraphError::Refused { problems })
            }
        });
        Stored {
            id: id.to_string(),
            revision: sha256_bytes(text.as_bytes()).hex(),
            text,
            graph,
        }
    }

    fn unreadable(id: String, error: &StoreError) -> Stored {
        let cause = std::error::Error::source(error).map_or(error.to_string(), |e| e.to_string());
        let problems = vec![Problem::of_graph(cause)];
        Stored {
            id,
            revision: String::new(),
            text: String::new(),
            graph: Err(GraphError::Refused { problems }),
        }
    }

    pub fn label(&self) -> &str {
        self.graph.as_ref().map_or(&self.id, |graph| &graph.name)
    }

    pub(super) fn readable_graph(&self) -> Option<Graph> {
        serde_json::from_str(&self.text).ok()
    }

    pub fn answers_to(&self, name: &str) -> bool {
        is_same_name(name, &self.id) || is_same_name(name, self.label())
    }

    pub fn problems(&self, around: &Surroundings) -> Vec<Problem> {
        match &self.graph {
            Ok(graph) => graph.problems(around),
            Err(error) => error.problems(),
        }
    }
}

struct TakenName {
    id: String,
    label: String,
}

impl TakenName {
    fn answers_to(&self, name: &str) -> bool {
        is_same_name(name, &self.id) || is_same_name(name, &self.label)
    }
}

pub fn copy_name(base: &str, number: usize) -> String {
    let ending = match number {
        1 => " copy".to_string(),
        _ => format!(" copy {number}"),
    };
    let start: String = base.chars().take(MAX_ID - ending.len()).collect();
    format!("{}{ending}", start.trim_end())
}

pub fn is_same_name(a: &str, b: &str) -> bool {
    let words = |name: &str| {
        let lower = name.to_lowercase();
        lower.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    words(a) == words(b)
}

impl NamedWorkflows {
    pub fn in_data_root(data_root: &Path) -> NamedWorkflows {
        NamedWorkflows {
            dir: data_root.join(FOLDER),
        }
    }

    pub fn list(&self) -> Result<Vec<Stored>, StoreError> {
        let mut found = Vec::new();
        for id in self.ids()? {
            match self.find(&id) {
                Ok(stored) => found.extend(stored),
                Err(error) => found.push(Stored::unreadable(id, &error)),
            }
        }
        Ok(found)
    }

    pub fn read(&self, id: &str) -> Result<Stored, StoreError> {
        self.find(id)?
            .ok_or_else(|| StoreError::Absent { id: id.to_string() })
    }

    pub fn create(&self, graph: Graph) -> Result<Saved, StoreError> {
        let id = id_of(&graph.name);
        if !is_id(&id) {
            return Err(StoreError::NameGivesNoId { name: graph.name });
        }
        let graph = Graph { id, ..graph };
        share::require_a_file(&graph)?;
        let _lock = self.lock()?;
        self.require_free_name(&graph)?;
        if let Some(other) = self.find(&graph.id)? {
            return Err(StoreError::IdIsTaken {
                by: other.label().to_string(),
                id: graph.id,
            });
        }
        self.write(&graph)
    }

    pub fn replace(&self, graph: &Graph, revision: &str) -> Result<Saved, StoreError> {
        share::require_a_file(graph)?;
        let _lock = self.lock()?;
        self.require_revision(&graph.id, revision)?;
        self.require_free_name(graph)?;
        self.write(graph)
    }

    fn write(&self, graph: &Graph) -> Result<Saved, StoreError> {
        let text = graph.written()?;
        share::require_size(&text)?;
        fsx::write_atomic(&self.path(&graph.id)?, text.as_bytes(), FILE_MODE)?;
        Ok(Saved {
            id: graph.id.clone(),
            revision: sha256_bytes(text.as_bytes()).hex(),
        })
    }

    fn require_free_name(&self, graph: &Graph) -> Result<(), StoreError> {
        let mut others = self.taken_names()?;
        others.retain(|other| other.id != graph.id);
        let same = others.iter().find(|other| other.answers_to(&graph.name));
        same.map_or(Ok(()), |other| {
            Err(StoreError::NameIsTaken {
                name: graph.name.clone(),
                by: other.id.clone(),
            })
        })
    }

    fn taken_names(&self) -> Result<Vec<TakenName>, StoreError> {
        let built_in = WorkflowCatalog::bundled();
        let title_of = |id: &str| built_in.load(id).map(|w| w.title).unwrap_or_default();
        let built_in = built_in.ids().into_iter().map(|id| TakenName {
            label: title_of(&id),
            id,
        });
        let named = self.list()?.into_iter().map(|stored| TakenName {
            label: stored.label().to_string(),
            id: stored.id,
        });
        Ok(built_in.chain(named).collect())
    }

    pub fn free_name(&self, wanted: &str) -> Result<String, StoreError> {
        let taken = self.taken_names()?;
        let is_free = |name: &String| {
            let id = id_of(name);
            is_id(&id) && !taken.iter().any(|t| t.id == id || t.answers_to(name))
        };
        let names_that_1_workflow_takes = 2;
        let tries = 1 + names_that_1_workflow_takes * taken.len();
        let free_one_of = |base: &str| {
            let copies = (1..=tries).map(|number| copy_name(base, number));
            std::iter::once(base.to_string())
                .chain(copies)
                .find(is_free)
        };
        let found = free_one_of(wanted.trim()).or_else(|| free_one_of(NAME_OF_AN_IMPORT));
        Ok(found.unwrap_or_else(|| NAME_OF_AN_IMPORT.to_string()))
    }

    pub fn delete(&self, id: &str, revision: &str) -> Result<(), StoreError> {
        let path = self.path(id)?;
        let _lock = self.lock()?;
        self.read(id)?;
        self.require_revision(id, revision)?;
        std::fs::remove_file(&path).map_err(|source| FsxError::Io { path, source })?;
        Ok(())
    }

    fn require_revision(&self, id: &str, revision: &str) -> Result<(), StoreError> {
        let on_disk = self.find(id)?.map(|stored| stored.revision);
        match on_disk.as_deref() == Some(revision) {
            true => Ok(()),
            false => Err(StoreError::Conflict {
                id: id.to_string(),
                on_disk,
            }),
        }
    }

    fn lock(&self) -> Result<DirLockGuard, StoreError> {
        fsx::ensure_private_dir(&self.dir)?;
        let guard = DirLock::acquire(&self.dir, LOCK, LOCK_IS_STALE_AFTER, LOCK_WAIT)?;
        Ok(guard)
    }

    fn path(&self, id: &str) -> Result<PathBuf, StoreError> {
        match is_id(id) {
            true => Ok(self.dir.join(format!("{id}.{EXTENSION}"))),
            false => Err(StoreError::BadId { id: id.to_string() }),
        }
    }

    fn find(&self, id: &str) -> Result<Option<Stored>, StoreError> {
        let text = fsx::read_text_if_present(&self.path(id)?)?;
        Ok(text.map(|text| Stored::of(id, text)))
    }

    fn ids(&self) -> Result<Vec<String>, StoreError> {
        let failed = |source| FsxError::Io {
            path: self.dir.clone(),
            source,
        };
        let entries = match std::fs::read_dir(&self.dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(failed)?,
        };
        let mut ids = Vec::new();
        for entry in entries {
            let path = entry.map_err(failed)?.path();
            let is_json = path.extension().is_some_and(|e| e == EXTENSION);
            let stem = path.file_stem().and_then(|s| s.to_str());
            ids.extend(stem.filter(|id| is_json && is_id(id)).map(str::to_string));
        }
        ids.sort();
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::graph::tests::pair;

    fn store() -> (tempfile::TempDir, NamedWorkflows) {
        let dir = tempfile::tempdir().unwrap();
        let store = NamedWorkflows::in_data_root(dir.path());
        (dir, store)
    }

    fn named(name: &str) -> Graph {
        Graph {
            name: name.into(),
            ..pair()
        }
    }

    #[test]
    fn the_first_save_gives_the_id_and_a_rename_keeps_it() {
        let (_dir, store) = store();
        let saved = store.create(named("Ship a feature")).unwrap();
        assert_eq!(saved.id, "ship-a-feature");
        let renamed = store.replace(&named("Deploy"), &saved.revision).unwrap();
        assert_eq!(renamed.id, saved.id);
        assert_ne!(renamed.revision, saved.revision);
        let stored = store.read(&saved.id).unwrap();
        assert_eq!(stored.revision, renamed.revision);
        assert_eq!(stored.label(), "Deploy");
        let taken = store.create(named("Ship a feature")).unwrap_err();
        assert!(matches!(taken, StoreError::IdIsTaken { by, .. } if by == "Deploy"));
    }

    #[test]
    fn of_2_saves_with_the_same_revision_the_second_one_is_a_conflict() {
        let (_dir, store) = store();
        let first = store.create(pair()).unwrap();
        let mut mine = pair();
        mine.description = "Mine.".into();
        let mine_saved = store.replace(&mine, &first.revision).unwrap();
        let theirs = store.replace(&pair(), &first.revision).unwrap_err();
        assert!(matches!(
            theirs,
            StoreError::Conflict { on_disk: Some(on_disk), .. } if on_disk == mine_saved.revision
        ));
        let kept = store.read(&first.id).unwrap().graph.unwrap();
        assert_eq!(kept.description, "Mine.");
    }

    #[test]
    fn a_name_of_another_workflow_is_refused_without_regard_to_case() {
        let (_dir, store) = store();
        store.create(named("Ship a feature")).unwrap();
        let other = store.create(named("Deploy")).unwrap();
        let title = WorkflowCatalog::bundled().load("wf-video").unwrap().title;
        for name in ["SHIP  a feature", &title.to_uppercase(), "WF-video"] {
            let graph = Graph {
                id: other.id.clone(),
                ..named(name)
            };
            let refused = store.replace(&graph, &other.revision).unwrap_err();
            assert!(
                matches!(refused, StoreError::NameIsTaken { .. }),
                "{name}: {refused}"
            );
        }
        let refused = store.create(named("Ship, a feature!")).unwrap_err();
        assert!(matches!(refused, StoreError::IdIsTaken { by, .. } if by == "Ship a feature"));
    }

    #[test]
    fn a_name_that_gives_no_id_is_refused() {
        let (_dir, store) = store();
        for name in ["!!!", "WF video", ""] {
            let refused = store.create(named(name)).unwrap_err();
            assert!(
                matches!(refused, StoreError::NameGivesNoId { .. }),
                "{name}"
            );
        }
    }

    #[test]
    fn a_free_name_can_be_saved_for_each_wanted_name() {
        let (_dir, store) = store();
        let long = "Long name ".repeat(8);
        let wanted = ["Ship a feature", "wf-video", "!!!", "", &long, "Wf Video"];
        for name in wanted.iter().cycle().take(5 * wanted.len()) {
            let free = store.free_name(name).unwrap();
            let saved = store.create(named(&free));
            assert!(saved.is_ok(), "'{name}' gave '{free}': {saved:?}");
        }
        assert_eq!(store.free_name(" New one ").unwrap(), "New one");
        assert_eq!(
            store.free_name("Ship a feature").unwrap(),
            "Ship a feature copy 5"
        );
    }

    #[test]
    fn an_id_that_is_a_path_reaches_no_file() {
        let (dir, store) = store();
        let outside = dir.path().join("x.json");
        std::fs::write(&outside, "{}").unwrap();
        for id in ["../x", outside.with_extension("").to_str().unwrap(), "wf-"] {
            assert!(matches!(store.read(id), Err(StoreError::BadId { .. })));
            assert!(matches!(
                store.delete(id, ""),
                Err(StoreError::BadId { .. })
            ));
            let graph = Graph {
                id: id.into(),
                ..pair()
            };
            let refused = store.replace(&graph, "").unwrap_err();
            assert!(matches!(refused, StoreError::Refused { .. }), "{refused}");
        }
        assert!(outside.exists());
    }

    #[test]
    fn a_file_that_a_person_broke_is_listed_with_its_problem_beside_the_good_ones() {
        let (dir, store) = store();
        store.create(pair()).unwrap();
        let folder = dir.path().join(FOLDER);
        std::fs::write(folder.join("broken.json"), "{ \"version\": 1,").unwrap();
        std::fs::write(folder.join("latin.json"), b"\xff\xfe").unwrap();
        std::fs::copy(folder.join("ship-a-feature.json"), folder.join("copy.json")).unwrap();
        let state: Vec<(String, bool)> = store
            .list()
            .unwrap()
            .into_iter()
            .map(|stored| (stored.id, stored.graph.is_ok()))
            .collect();
        let expected = [
            ("broken", false),
            ("copy", false),
            ("latin", false),
            ("ship-a-feature", true),
        ];
        assert_eq!(state, expected.map(|(id, is_ok)| (id.to_string(), is_ok)));
    }

    #[test]
    fn a_delete_needs_the_revision_on_disk_and_then_the_workflow_is_absent() {
        let (_dir, store) = store();
        let saved = store.create(pair()).unwrap();
        assert!(matches!(
            store.delete(&saved.id, "old"),
            Err(StoreError::Conflict { .. })
        ));
        store.delete(&saved.id, &saved.revision).unwrap();
        assert!(matches!(
            store.read(&saved.id),
            Err(StoreError::Absent { .. })
        ));
        assert!(matches!(
            store.replace(&pair(), &saved.revision),
            Err(StoreError::Conflict { on_disk: None, .. })
        ));
        assert!(store.list().unwrap().is_empty());
    }
}
