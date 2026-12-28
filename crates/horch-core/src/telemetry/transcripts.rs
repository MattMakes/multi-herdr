use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const SETTLED: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(crate) struct ClaudeTranscripts {
    folders: HashMap<PathBuf, Folder>,
    by_name: HashMap<OsString, PathBuf>,
}

#[derive(Debug)]
struct Folder {
    settled_at: Option<SystemTime>,
    names: Vec<OsString>,
}

impl Folder {
    fn list(path: &Path, modified: Option<SystemTime>) -> Folder {
        let settled = |at: &SystemTime| at.elapsed().is_ok_and(|age| age >= SETTLED);
        let names = transcript_names(path);
        Folder {
            settled_at: modified.filter(settled).filter(|_| names.is_ok()),
            names: names.unwrap_or_default(),
        }
    }

    fn is_unchanged(&self, modified: Option<SystemTime>) -> bool {
        self.settled_at.is_some() && self.settled_at == modified
    }
}

fn transcript_names(folder: &Path) -> std::io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let name = entry?.file_name();
        if Path::new(&name).extension().is_some_and(|e| e == "jsonl") {
            names.push(name);
        }
    }
    Ok(names)
}

impl ClaudeTranscripts {
    pub(crate) fn refresh(&mut self, projects: &Path) {
        let entries = std::fs::read_dir(projects).into_iter().flatten().flatten();
        let paths: Vec<PathBuf> = entries.map(|entry| entry.path()).collect();
        let mut known = std::mem::take(&mut self.folders);
        let mut changed = false;
        for path in &paths {
            let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            let folder = known.remove(path).filter(|f| f.is_unchanged(modified));
            changed |= folder.is_none();
            let folder = folder.unwrap_or_else(|| Folder::list(path, modified));
            self.folders.insert(path.clone(), folder);
        }
        if changed || !known.is_empty() {
            self.index(&paths);
        }
    }

    fn index(&mut self, paths: &[PathBuf]) {
        self.by_name.clear();
        for path in paths {
            for name in self.folders.get(path).iter().flat_map(|f| &f.names) {
                self.by_name
                    .entry(name.clone())
                    .or_insert_with(|| path.join(name));
            }
        }
    }

    pub(crate) fn find(&self, session_id: &str) -> Option<&Path> {
        let name = OsString::from(format!("{session_id}.jsonl"));
        let path = self.by_name.get(&name)?;
        path.is_file().then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(projects: &Path, folder: &str, session: &str) -> PathBuf {
        let folder = projects.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{session}.jsonl"));
        std::fs::write(&path, "{}\n").unwrap();
        path
    }

    fn settle(folder: &Path) {
        let old = SystemTime::now() - 2 * SETTLED;
        std::fs::File::open(folder)
            .unwrap()
            .set_modified(old)
            .unwrap();
    }

    #[test]
    fn a_new_a_moved_and_a_removed_transcript_are_seen() {
        let projects = tempfile::tempdir().unwrap();
        let first = write(projects.path(), "-a", "s1");
        settle(&projects.path().join("-a"));
        let mut index = ClaudeTranscripts::default();
        index.refresh(projects.path());
        assert_eq!(index.find("s1"), Some(first.as_path()));
        assert_eq!(index.find("s2"), None);

        let second = write(projects.path(), "-a", "s2");
        let moved = projects.path().join("-b");
        std::fs::create_dir(&moved).unwrap();
        std::fs::rename(&first, moved.join("s1.jsonl")).unwrap();
        index.refresh(projects.path());
        assert_eq!(index.find("s1"), Some(moved.join("s1.jsonl").as_path()));
        assert_eq!(index.find("s2"), Some(second.as_path()));

        std::fs::remove_dir_all(&moved).unwrap();
        assert_eq!(index.find("s1"), None);
        index.refresh(projects.path());
        assert_eq!(index.find("s1"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_could_not_be_read_is_listed_again() {
        use std::os::unix::fs::PermissionsExt;
        let projects = tempfile::tempdir().unwrap();
        let path = write(projects.path(), "-a", "s1");
        let folder = projects.path().join("-a");
        settle(&folder);
        let allow = |mode| {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let mut index = ClaudeTranscripts::default();
        allow(0o000);
        index.refresh(projects.path());
        allow(0o755);
        assert_eq!(index.find("s1"), None);
        index.refresh(projects.path());
        assert_eq!(index.find("s1"), Some(path.as_path()));
    }

    #[test]
    fn a_folder_that_changed_just_now_is_listed_again() {
        let projects = tempfile::tempdir().unwrap();
        write(projects.path(), "-a", "s1");
        let folder = projects.path().join("-a");
        let mut index = ClaudeTranscripts::default();
        index.refresh(projects.path());
        let stamp = std::fs::metadata(&folder).unwrap().modified().unwrap();
        write(projects.path(), "-a", "s2");
        std::fs::File::open(&folder)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
        index.refresh(projects.path());
        assert!(index.find("s2").is_some());
    }
}
