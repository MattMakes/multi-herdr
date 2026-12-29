use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::catalog::WorkflowCatalog;
use super::graph::{id_of, is_id, Graph, GraphError, Problem, ID_FORM};
use super::validate::Surroundings;
use crate::digest::sha256_bytes;
use crate::fsx::{self, DirLock, DirLockGuard, FsxError};

const FOLDER: &str = "workflows";
const EXTENSION: &str = "json";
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
    Conflict { id: String, on_disk: Option<String> },
    Refused { source: GraphError },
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
            StoreError::Conflict { id, on_disk: Some(_) } => write!(
                f,
                "the workflow '{id}' on disk is not the one that you opened: load it again, or save under another name"
            ),
            StoreError::Conflict { id, on_disk: None } => write!(
                f,
                "the workflow '{id}' was deleted after you opened it: save it as a new workflow"
            ),
            StoreError::Refused { .. } => f.write_str("the workflow cannot be saved"),
            StoreError::File { .. } => f.write_str("a file of the named workflows failed"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Refused { source } => Some(source),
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
        graph.require_form()?;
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
        graph.require_form()?;
        let _lock = self.lock()?;
        self.require_revision(&graph.id, revision)?;
        self.require_free_name(graph)?;
        self.write(graph)
    }

    fn write(&self, graph: &Graph) -> Result<Saved, StoreError> {
        let source = |source| GraphError::Syntax { source };
        let text = serde_json::to_string_pretty(graph).map_err(source)? + "\n";
        fsx::write_atomic(&self.path(&graph.id)?, text.as_bytes(), FILE_MODE)?;
        Ok(Saved {
            id: graph.id.clone(),
            revision: sha256_bytes(text.as_bytes()).hex(),
        })
    }

    fn require_free_name(&self, graph: &Graph) -> Result<(), StoreError> {
        let taken = |by: &str| StoreError::NameIsTaken {
            name: graph.name.clone(),
            by: by.to_string(),
        };
        let built_in = WorkflowCatalog::bundled();
        for id in built_in.ids() {
            let title = built_in.load(&id).map(|w| w.title).unwrap_or_default();
            if is_same_name(&graph.name, &title) || is_same_name(&graph.name, &id) {
                return Err(taken(&id));
            }
        }
        let others = self.list()?;
        let mut others = others.iter().filter(|other| other.id != graph.id);
        let same = others.find(|other| other.answers_to(&graph.name));
        same.map_or(Ok(()), |other| Err(taken(&other.id)))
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
