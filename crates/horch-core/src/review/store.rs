use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::blob::blob_sha;
use super::notes::ReviewTarget;
use crate::fsx::{self, DirLock, FsxError, PRIVATE_FILE};

const DRAFT: &str = "draft.json";
const THREAD: &str = "thread.json";
const SENT: &str = "sent.json";
const LOCK_STALE: Duration = Duration::from_secs(30);
const LOCK_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadItem {
    pub id: String,
    pub step: String,
    pub text: String,
    pub at: u64,
    pub answer: Option<String>,
    pub answered_at: Option<u64>,
}

#[derive(Debug)]
pub enum StoreError {
    Fsx(FsxError),
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    UnknownQuestion {
        id: String,
        known: Vec<String>,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Fsx(e) => write!(f, "{e}"),
            StoreError::Json { path, source } => write!(f, "{}: {source}", path.display()),
            StoreError::UnknownQuestion { id, known } if known.is_empty() => {
                write!(
                    f,
                    "question '{id}' does not exist; the thread has no questions"
                )
            }
            StoreError::UnknownQuestion { id, known } => write!(
                f,
                "question '{id}' does not exist; the thread has {}",
                known.join(", ")
            ),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Fsx(e) => Some(e),
            StoreError::Json { source, .. } => Some(source),
            StoreError::UnknownQuestion { .. } => None,
        }
    }
}

impl From<FsxError> for StoreError {
    fn from(e: FsxError) -> StoreError {
        StoreError::Fsx(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub fn repo_key(repo_root: &Path) -> String {
    let root = repo_root
        .canonicalize()
        .unwrap_or_else(|_| repo_root.to_path_buf());
    let name: String = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let hash = blob_sha(root.to_string_lossy().as_bytes());
    format!("{}-{}", name.trim_matches('-'), &hash[..12])
}

pub fn repo_dir(state_root: &Path, repo_root: &Path) -> PathBuf {
    state_root.join("review").join(repo_key(repo_root))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewStore {
    pub slug: String,
    pub target: ReviewTarget,
    dir: PathBuf,
}

impl ReviewStore {
    pub fn new(state_root: &Path, repo_root: &Path, slug: &str, target: ReviewTarget) -> Self {
        ReviewStore {
            slug: slug.to_string(),
            target,
            dir: repo_dir(state_root, repo_root).join(format!("{slug}-{target}")),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn exists(&self) -> bool {
        self.dir.is_dir()
    }

    pub fn is_active(&self) -> bool {
        self.exists() && !self.dir.join(SENT).exists()
    }

    pub fn thread(&self) -> Result<Vec<ThreadItem>> {
        Ok(self.read(THREAD)?.unwrap_or_default())
    }

    pub fn ask(&self, step: &str, text: &str, at: u64) -> Result<ThreadItem> {
        let _lock = self.lock()?;
        let mut thread = self.thread()?;
        let next = thread
            .iter()
            .filter_map(|q| q.id.strip_prefix('q')?.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let item = ThreadItem {
            id: format!("q{next}"),
            step: step.to_string(),
            text: text.to_string(),
            at,
            answer: None,
            answered_at: None,
        };
        thread.push(item.clone());
        self.write(THREAD, &thread)?;
        Ok(item)
    }

    pub fn answer(&self, id: &str, text: &str, at: u64) -> Result<ThreadItem> {
        let _lock = self.lock()?;
        let mut thread = self.thread()?;
        let Some(item) = thread.iter_mut().find(|q| q.id == id) else {
            return Err(StoreError::UnknownQuestion {
                id: id.to_string(),
                known: thread.into_iter().map(|q| q.id).collect(),
            });
        };
        item.answer = Some(text.to_string());
        item.answered_at = Some(at);
        let answered = item.clone();
        self.write(THREAD, &thread)?;
        Ok(answered)
    }

    pub fn draft(&self) -> Result<Option<Value>> {
        self.read(DRAFT)
    }

    pub fn save_draft(&self, draft: &Value) -> Result<()> {
        self.write(DRAFT, draft)
    }

    pub fn sent(&self) -> Result<Option<Value>> {
        self.read(SENT)
    }

    pub fn save_sent(&self, sent: &Value) -> Result<()> {
        self.write(SENT, sent)
    }

    fn lock(&self) -> Result<fsx::DirLockGuard> {
        fsx::ensure_private_dir(&self.dir)?;
        Ok(DirLock::acquire(
            &self.dir, "thread", LOCK_STALE, LOCK_WAIT,
        )?)
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let path = self.dir.join(name);
        let text = match std::fs::read(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(FsxError::Io { path, source }.into()),
        };
        serde_json::from_slice(&text)
            .map(Some)
            .map_err(|source| StoreError::Json { path, source })
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        let path = self.dir.join(name);
        let mut bytes = serde_json::to_vec_pretty(value).map_err(|source| StoreError::Json {
            path: path.clone(),
            source,
        })?;
        bytes.push(b'\n');
        fsx::ensure_private_dir(&self.dir)?;
        Ok(fsx::write_atomic(&path, &bytes, PRIVATE_FILE)?)
    }
}

pub fn active_reviews(state_root: &Path, repo_root: &Path) -> Result<Vec<ReviewStore>> {
    let dir = repo_dir(state_root, repo_root);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(FsxError::Io { path: dir, source }.into()),
    };
    let mut reviews = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| FsxError::Io {
            path: dir.clone(),
            source,
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(store) = parse_name(&name, &dir) else {
            continue;
        };
        if store.is_active() {
            reviews.push(store);
        }
    }
    reviews.sort_by(|a, b| a.dir.cmp(&b.dir));
    Ok(reviews)
}

fn parse_name(name: &str, repo_dir: &Path) -> Option<ReviewStore> {
    let (slug, target) = name.rsplit_once('-')?;
    let target = match target {
        "spec" => ReviewTarget::Spec,
        "map" => ReviewTarget::Map,
        _ => return None,
    };
    (!slug.is_empty()).then(|| ReviewStore {
        slug: slug.to_string(),
        target,
        dir: repo_dir.join(name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        state: tempfile::TempDir,
        repo: tempfile::TempDir,
    }

    fn fixture() -> Fixture {
        Fixture {
            state: tempfile::tempdir().unwrap(),
            repo: tempfile::tempdir().unwrap(),
        }
    }

    impl Fixture {
        fn store(&self, slug: &str, target: ReviewTarget) -> ReviewStore {
            ReviewStore::new(self.state.path(), self.repo.path(), slug, target)
        }
    }

    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn the_store_lives_under_the_state_root_by_repo_slug_and_target() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Map);
        let key = repo_key(f.repo.path());
        let expected = f.state.path().join("review").join(&key).join("retry-map");
        assert_eq!(store.dir(), expected);
        let name = f
            .repo
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_lowercase();
        let (head, hash) = key.rsplit_once('-').unwrap();
        assert!(
            name.ends_with(head.trim_start_matches('-')),
            "{key} for {name}"
        );
        assert_eq!(hash.len(), 12);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()), "{key}");
        assert_ne!(repo_key(f.repo.path()), repo_key(f.state.path()));
        assert_eq!(repo_key(f.repo.path()), key);
    }

    #[test]
    fn questions_are_numbered_and_saved_with_the_contract_shape() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Spec);
        assert_eq!(store.thread().unwrap(), []);
        assert_eq!(store.ask("overview", "Why?", 10).unwrap().id, "q1");
        assert_eq!(store.ask("park", "How?", 11).unwrap().id, "q2");
        let raw = std::fs::read_to_string(store.dir().join(THREAD)).unwrap();
        let json: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            json[0],
            serde_json::json!({"id": "q1", "step": "overview", "text": "Why?", "at": 10,
                "answer": null, "answered_at": null})
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_files_and_the_folder_are_private() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Spec);
        store.ask("a", "one", 1).unwrap();
        store.save_draft(&serde_json::json!({})).unwrap();
        assert_eq!(mode(&store.dir().join(THREAD)), 0o600);
        assert_eq!(mode(&store.dir().join(DRAFT)), 0o600);
        assert_eq!(mode(store.dir()), 0o700);
    }

    #[test]
    fn an_answer_updates_only_its_question() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Spec);
        store.ask("a", "one", 1).unwrap();
        store.ask("b", "two", 2).unwrap();
        let answered = store.answer("q2", "Because.", 30).unwrap();
        assert_eq!(answered.answer.as_deref(), Some("Because."));
        let thread = store.thread().unwrap();
        assert_eq!(thread[0].answer, None);
        assert_eq!(thread[1].answer.as_deref(), Some("Because."));
        assert_eq!(thread[1].answered_at, Some(30));
        assert_eq!(store.ask("c", "three", 3).unwrap().id, "q3");
    }

    #[test]
    fn an_unknown_question_is_an_error_that_names_the_known_ids() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Spec);
        let error = store.answer("q1", "x", 1).unwrap_err();
        assert!(matches!(&error, StoreError::UnknownQuestion { known, .. } if known.is_empty()));
        assert!(error.to_string().contains("no questions"), "{error}");
        store.ask("a", "one", 1).unwrap();
        let error = store.answer("q9", "x", 1).unwrap_err();
        assert!(error.to_string().contains("has q1"), "{error}");
    }

    #[test]
    fn a_corrupt_thread_is_a_json_error() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Spec);
        fsx::ensure_private_dir(store.dir()).unwrap();
        std::fs::write(store.dir().join(THREAD), "{").unwrap();
        assert!(matches!(store.thread(), Err(StoreError::Json { .. })));
        assert!(matches!(
            store.answer("q1", "x", 1),
            Err(StoreError::Json { .. })
        ));
    }

    #[test]
    fn the_draft_and_the_sent_record_round_trip() {
        let f = fixture();
        let store = f.store("retry", ReviewTarget::Spec);
        assert_eq!(store.draft().unwrap(), None);
        let draft = serde_json::json!({"mode": "walk", "pick": {"backoff": 0}});
        store.save_draft(&draft).unwrap();
        assert_eq!(store.draft().unwrap(), Some(draft));
        let sent = serde_json::json!({"round": 1, "result": "approved"});
        store.save_sent(&sent).unwrap();
        assert_eq!(store.sent().unwrap(), Some(sent));
    }

    #[test]
    fn active_reviews_are_the_unsent_ones_of_this_repo() {
        let f = fixture();
        assert_eq!(active_reviews(f.state.path(), f.repo.path()).unwrap(), []);
        let open = f.store("retry-limit", ReviewTarget::Map);
        open.ask("a", "q", 1).unwrap();
        let sent = f.store("done", ReviewTarget::Spec);
        sent.save_sent(&serde_json::json!({})).unwrap();
        let other = tempfile::tempdir().unwrap();
        ReviewStore::new(f.state.path(), other.path(), "x", ReviewTarget::Spec)
            .ask("a", "q", 1)
            .unwrap();
        std::fs::create_dir_all(repo_dir(f.state.path(), f.repo.path()).join("junk")).unwrap();
        let active = active_reviews(f.state.path(), f.repo.path()).unwrap();
        assert_eq!(active, [open]);
        assert_eq!(active[0].slug, "retry-limit");
        assert_eq!(active[0].target, ReviewTarget::Map);
    }
}
