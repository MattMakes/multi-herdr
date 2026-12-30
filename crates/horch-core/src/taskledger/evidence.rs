use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use rusqlite::{params, Connection};

use super::model::RunFileKind;
use super::util;
use crate::digest;
use crate::fsx::{self, FsxError};

pub const MAX_EVIDENCE_BYTES: u64 = 5 * 1024 * 1024;

const EVIDENCE_FOLDER: &str = "evidence";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub path: PathBuf,
    pub sha256: String,
}

pub fn evidence_root(ledger_db: &Path) -> PathBuf {
    ledger_db.with_file_name(EVIDENCE_FOLDER)
}

pub fn root_of(conn: &Connection) -> Result<PathBuf> {
    conn.path()
        .filter(|path| !path.is_empty())
        .map(|path| evidence_root(Path::new(path)))
        .ok_or(EvidenceError::NoLedgerFile)
}

pub fn archive_file(root: &Path, relative: &Path, source: &Path) -> Result<Evidence> {
    write_evidence(root, relative, &read_source(source)?)
}

pub fn write_evidence(root: &Path, relative: &Path, bytes: &[u8]) -> Result<Evidence> {
    let path = path_under(root, relative)?;
    if bytes.len() as u64 > MAX_EVIDENCE_BYTES {
        return Err(EvidenceError::TooLarge { path });
    }
    fsx::ensure_private_dir(path.parent().unwrap_or(root))?;
    fsx::write_atomic(&path, bytes, fsx::PRIVATE_FILE)?;
    Ok(Evidence {
        path,
        sha256: digest::sha256_bytes(bytes).hex(),
    })
}

pub fn write_log(path: &Path, text: &str) -> Result<()> {
    create_log(path)?
        .write_all(text.as_bytes())
        .map_err(|source| unwritable(path, source))
}

pub fn create_log(path: &Path) -> Result<File> {
    refuse_linked_folder(path)?;
    match std::fs::remove_file(path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => {
            return Err(unwritable(path, source));
        }
        _ => {}
    }
    open_log(path, OpenOptions::new().write(true).create_new(true))
}

pub fn append_to_log(path: &Path) -> Result<File> {
    refuse_linked_folder(path)?;
    open_log(path, OpenOptions::new().append(true).create(true))
}

fn open_log(path: &Path, options: &mut OpenOptions) -> Result<File> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(options, libc::O_NOFOLLOW);
    options
        .open(path)
        .map_err(|source| unwritable(path, source))
}

fn refuse_linked_folder(log: &Path) -> Result<()> {
    let folders = || log.ancestors().skip(1);
    let Some(depth) = folders().position(|folder| folder.ends_with(EVIDENCE_FOLDER)) else {
        return Ok(());
    };
    match folders().take(depth).find(|folder| folder.is_symlink()) {
        Some(folder) => Err(EvidenceError::LinkedFolder {
            path: folder.to_path_buf(),
        }),
        None => Ok(()),
    }
}

fn unwritable(path: &Path, source: std::io::Error) -> EvidenceError {
    EvidenceError::Unwritable(FsxError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct NewRunFile<'a> {
    pub run_id: &'a str,
    pub task_id: Option<&'a str>,
    pub worker_id: Option<&'a str>,
    pub kind: RunFileKind,
    pub original_path: &'a Path,
    pub evidence_path: Option<&'a Path>,
    pub sha256: &'a str,
}

pub fn record_run_file(conn: &Connection, new: &NewRunFile<'_>) -> rusqlite::Result<String> {
    let id = util::new_id();
    conn.execute(
        "INSERT INTO run_files (file_id, run_id, task_id, worker_id, kind, original_path,
            evidence_path, sha256, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            id,
            new.run_id,
            new.task_id,
            new.worker_id,
            new.kind.as_str(),
            new.original_path.to_string_lossy(),
            new.evidence_path.map(Path::to_string_lossy),
            new.sha256,
            util::now()
        ],
    )?;
    Ok(id)
}

fn path_under(root: &Path, relative: &Path) -> Result<PathBuf> {
    let stays_inside = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !stays_inside || relative.as_os_str().is_empty() {
        return Err(EvidenceError::OutsideRoot {
            path: relative.to_path_buf(),
        });
    }
    Ok(root.join(relative))
}

pub(crate) fn read_source(source: &Path) -> Result<Vec<u8>> {
    let path = source.to_path_buf();
    let unreadable = |source| EvidenceError::Unreadable {
        path: path.clone(),
        source,
    };
    if !std::fs::metadata(source).map_err(unreadable)?.is_file() {
        return Err(EvidenceError::NotAFile { path });
    }
    let mut bytes = Vec::new();
    std::fs::File::open(source)
        .and_then(|file| file.take(MAX_EVIDENCE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if bytes.len() as u64 > MAX_EVIDENCE_BYTES {
        return Err(EvidenceError::TooLarge { path });
    }
    Ok(bytes)
}

#[derive(Debug)]
pub enum EvidenceError {
    TooLarge {
        path: PathBuf,
    },
    NotAFile {
        path: PathBuf,
    },
    OutsideRoot {
        path: PathBuf,
    },
    LinkedFolder {
        path: PathBuf,
    },
    Unreadable {
        path: PathBuf,
        source: std::io::Error,
    },
    Unwritable(FsxError),
    NoLedgerFile,
}

pub type Result<T> = std::result::Result<T, EvidenceError>;

impl fmt::Display for EvidenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvidenceError::TooLarge { path } => write!(
                f,
                "{} is over the evidence limit of {} MiB",
                path.display(),
                MAX_EVIDENCE_BYTES / (1024 * 1024)
            ),
            EvidenceError::NotAFile { path } => {
                write!(f, "{} is not a regular file", path.display())
            }
            EvidenceError::OutsideRoot { path } => write!(
                f,
                "the evidence path '{}' does not stay inside the evidence folder",
                path.display()
            ),
            EvidenceError::LinkedFolder { path } => write!(
                f,
                "the evidence folder {} is a link, so horch writes no log in it. Remove the link",
                path.display()
            ),
            EvidenceError::Unreadable { path, .. } => write!(f, "cannot read {}", path.display()),
            EvidenceError::Unwritable(_) => write!(f, "cannot write the evidence file"),
            EvidenceError::NoLedgerFile => {
                write!(
                    f,
                    "the task ledger has no file, so it has no evidence folder"
                )
            }
        }
    }
}

impl std::error::Error for EvidenceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            EvidenceError::Unreadable { source, .. } => Some(source),
            EvidenceError::Unwritable(source) => Some(source),
            _ => None,
        }
    }
}

impl From<FsxError> for EvidenceError {
    fn from(source: FsxError) -> Self {
        EvidenceError::Unwritable(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::Store;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn sized_file(dir: &Path, bytes: u64) -> PathBuf {
        let path = dir.join(format!("{bytes}.bin"));
        std::fs::File::create(&path)
            .unwrap()
            .set_len(bytes)
            .unwrap();
        path
    }

    #[test]
    fn the_evidence_folder_is_beside_the_ledger_file() {
        assert_eq!(
            evidence_root(Path::new("/home/.horch/ledger.sqlite3")),
            Path::new("/home/.horch/evidence")
        );
    }

    #[test]
    fn a_ledger_in_memory_has_no_evidence_folder() {
        let refused = root_of(&Connection::open_in_memory().unwrap()).unwrap_err();
        assert!(
            matches!(refused, EvidenceError::NoLedgerFile),
            "{refused:?}"
        );
    }

    #[test]
    fn an_archived_file_outlives_its_source_and_carries_its_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("evidence");
        let source = dir.path().join("handoff.md");
        std::fs::write(&source, "abc").unwrap();

        let copy = archive_file(&root, Path::new("t1/w1-handoff.md"), &source).unwrap();
        std::fs::remove_file(&source).unwrap();

        assert_eq!(copy.path, root.join("t1/w1-handoff.md"));
        assert_eq!(copy.sha256, ABC_SHA256);
        assert_eq!(std::fs::read(&copy.path).unwrap(), b"abc");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_an_evidence_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("evidence");
        let copy = write_evidence(&root, Path::new("t1/a.md"), b"abc").unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            [mode(&root), mode(&root.join("t1")), mode(&copy.path)],
            [0o700, 0o700, 0o600]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_log_is_never_written_in_a_linked_folder_of_the_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let (real, other) = (dir.path().join("real"), dir.path().join("other"));
        for folder in [&real, &other] {
            std::fs::create_dir(folder).unwrap();
        }
        let root = dir.path().join("evidence");
        std::os::unix::fs::symlink(&real, &root).unwrap();
        std::fs::create_dir(root.join("t1")).unwrap();
        std::os::unix::fs::symlink(&other, root.join("t1/w1")).unwrap();

        for refused in [
            create_log(&root.join("t1/w1/1-check.log")),
            append_to_log(&root.join("t1/w1/1-check.log")),
        ] {
            let refused = refused.unwrap_err();
            assert!(
                matches!(&refused, EvidenceError::LinkedFolder { path } if path.ends_with("t1/w1")),
                "{refused:?}"
            );
        }
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
        write_log(&root.join("t1/1-check.log"), "ran").unwrap();
        assert_eq!(std::fs::read(real.join("t1/1-check.log")).unwrap(), b"ran");
    }

    #[test]
    fn a_new_log_leaves_the_other_name_of_the_old_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (other, log) = (dir.path().join("other"), dir.path().join("1-check.log"));
        std::fs::write(&other, "keep").unwrap();
        std::fs::hard_link(&other, &log).unwrap();
        write_log(&log, "ran").unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"keep");
        assert_eq!(std::fs::read(&log).unwrap(), b"ran");
    }

    #[test]
    fn a_file_at_the_limit_is_archived_and_1_byte_more_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("evidence");
        let at_limit = sized_file(dir.path(), 5 * 1024 * 1024);
        let over = sized_file(dir.path(), 5 * 1024 * 1024 + 1);

        archive_file(&root, Path::new("at"), &at_limit).unwrap();
        let refused = archive_file(&root, Path::new("over"), &over).unwrap_err();

        assert!(
            matches!(&refused, EvidenceError::TooLarge { path } if *path == over),
            "{refused:?}"
        );
        assert!(!root.join("over").exists());
    }

    #[test]
    fn text_over_the_limit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let text = vec![b'a'; 5 * 1024 * 1024 + 1];
        let refused = write_evidence(dir.path(), Path::new("spool.md"), &text).unwrap_err();
        assert!(
            matches!(refused, EvidenceError::TooLarge { .. }),
            "{refused:?}"
        );
    }

    #[test]
    fn a_path_that_leaves_the_evidence_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("evidence");
        for bad in ["../telemetry/a.md", "t1/../../a.md", "/tmp/a.md", ""] {
            let refused = write_evidence(&root, Path::new(bad), b"abc").unwrap_err();
            assert!(
                matches!(refused, EvidenceError::OutsideRoot { .. }),
                "{bad}: {refused:?}"
            );
        }
    }

    #[test]
    fn a_folder_and_a_missing_file_are_different_refusals() {
        let dir = tempfile::tempdir().unwrap();
        let folder = archive_file(dir.path(), Path::new("a"), dir.path()).unwrap_err();
        assert!(
            matches!(folder, EvidenceError::NotAFile { .. }),
            "{folder:?}"
        );
        let missing =
            archive_file(dir.path(), Path::new("a"), &dir.path().join("gone")).unwrap_err();
        assert!(
            matches!(missing, EvidenceError::Unreadable { .. }),
            "{missing:?}"
        );
    }

    #[test]
    fn a_recorded_run_file_reads_back_from_the_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let run = runs::create(
            store.conn(),
            dir.path(),
            &NewRun {
                slug: "r1".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let new = NewRunFile {
            run_id: &run.run_id,
            task_id: None,
            worker_id: None,
            kind: RunFileKind::Decisions,
            original_path: Path::new("/repo/decisions.md"),
            evidence_path: Some(Path::new("/e/decisions.md")),
            sha256: ABC_SHA256,
        };

        let id = record_run_file(store.conn(), &new).unwrap();

        let row: [String; 5] = store
            .conn()
            .query_row(
                "SELECT run_id, kind, original_path, evidence_path, sha256
                   FROM run_files WHERE file_id = ?1",
                [&id],
                |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]),
            )
            .unwrap();
        assert_eq!(
            row,
            [
                run.run_id.as_str(),
                "decisions",
                "/repo/decisions.md",
                "/e/decisions.md",
                ABC_SHA256
            ]
        );
        let unknown_run = NewRunFile {
            run_id: "nope",
            ..new
        };
        assert!(record_run_file(store.conn(), &unknown_run).is_err());
    }
}
