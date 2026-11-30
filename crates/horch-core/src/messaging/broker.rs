use std::path::{Component, Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::taskledger::model::TaskStatus;
use crate::taskledger::sql_words::TASKS_ENDED;
use crate::taskledger::worktree_ops::valid_name;

pub const MAX_REQUEST: usize = 16 * 1024;

const MAX_TEXT: usize = 4096;

const MAX_PATHS: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    WorktreeNew {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
    },
    WorktreeDrop {
        name: String,
        reason: String,
        keep_branch: bool,
    },
    Commit {
        message: String,
        paths: Vec<String>,
    },
    LandRebase {},
    LandAdvance {
        tested: String,
    },
    WorktreeRemove {},
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub worker_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub owner: Option<String>,
    pub status: String,
    pub worktree: Option<PathBuf>,
}

pub trait Executor: Send + Sync {
    fn claim(&self, identity: &Identity) -> Result<Claim>;
    fn run(&self, identity: &Identity, request: &Request) -> Result<Reply>;
}

impl Reply {
    fn refused(error: impl Into<String>) -> Reply {
        Reply {
            error: Some(error.into()),
            ..Reply::default()
        }
    }

    fn done() -> Reply {
        Reply {
            ok: true,
            ..Reply::default()
        }
    }
}

pub fn handle(line: &[u8], identity: &Identity, exec: &dyn Executor) -> Reply {
    answer(line, identity, exec).unwrap_or_else(|e| Reply::refused(format!("{e:#}")))
}

fn answer(line: &[u8], identity: &Identity, exec: &dyn Executor) -> Result<Reply> {
    if line.len() > MAX_REQUEST {
        bail!("the request is over {MAX_REQUEST} bytes");
    }
    let request: Request =
        serde_json::from_slice(line).map_err(|e| anyhow!("not a broker request ({e})"))?;
    let claim = exec.claim(identity)?;
    require_owner(identity, &claim)?;
    check_fields(&request, &claim)?;
    exec.run(identity, &request)
}

fn require_owner(identity: &Identity, claim: &Claim) -> Result<()> {
    if claim.owner.as_deref() != Some(identity.worker_id.as_str()) {
        bail!("this worker no longer owns its task; stop work and end your turn");
    }
    let status = TaskStatus::parse(&claim.status)?;
    if TASKS_ENDED.contains(&status) {
        bail!("the task of this worker is {status}; stop work and end your turn");
    }
    Ok(())
}

fn check_fields(request: &Request, claim: &Claim) -> Result<()> {
    match request {
        Request::WorktreeNew { name, from } => {
            valid_name(name)?;
            from.as_deref().map_or(Ok(()), check_from)
        }
        Request::WorktreeDrop { name, reason, .. } => {
            valid_name(name)?;
            check_text("reason", reason)
        }
        Request::Commit { message, paths } => {
            check_text("message", message)?;
            check_paths(claim, paths)
        }
        Request::LandAdvance { tested } => check_commit_id(tested),
        Request::LandRebase {} | Request::WorktreeRemove {} => Ok(()),
    }
}

fn check_from(from: &str) -> Result<()> {
    if from.is_empty() || from.starts_with('-') || from.contains(char::is_control) {
        bail!("invalid base ref");
    }
    Ok(())
}

fn check_text(field: &str, text: &str) -> Result<()> {
    if text.trim().is_empty() || text.len() > MAX_TEXT || text.contains('\0') {
        bail!("the {field} must have text, at most {MAX_TEXT} bytes and no NUL");
    }
    Ok(())
}

fn check_commit_id(tested: &str) -> Result<()> {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if !matches!(tested.len(), 40 | 64) || !tested.bytes().all(hex) {
        bail!("tested must be a full commit id");
    }
    Ok(())
}

fn check_paths(claim: &Claim, paths: &[String]) -> Result<()> {
    let worktree = claim
        .worktree
        .as_deref()
        .context("this task has no worktree; run horch ledger worktree new first")?;
    if paths.is_empty() || paths.len() > MAX_PATHS {
        bail!("a commit takes 1 to {MAX_PATHS} paths");
    }
    paths.iter().try_for_each(|p| check_path(worktree, p))
}

fn check_path(worktree: &Path, path: &str) -> Result<()> {
    if path.is_empty() || path.starts_with('-') || path.contains('\0') {
        bail!("the path {path:?} is empty, starts with - or has a NUL");
    }
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) if !name.eq_ignore_ascii_case(".git") => {}
            _ => bail!("the path {path:?} must be relative, with no .. and no .git part"),
        }
    }
    let root = worktree
        .canonicalize()
        .with_context(|| format!("resolving {}", worktree.display()))?;
    if !resolved(&root.join(path))
        .with_context(|| format!("resolving the path {path:?}"))?
        .starts_with(&root)
    {
        bail!("the path {path:?} leaves the worktree");
    }
    Ok(())
}

fn resolved(path: &Path) -> Result<PathBuf> {
    let existing = path
        .ancestors()
        .find(|p| std::fs::symlink_metadata(p).is_ok())
        .context("no part of the path exists")?;
    Ok(existing.canonicalize()?)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::Mutex;

    struct Fake {
        claim: Claim,
        ran: Mutex<Vec<Request>>,
        fail: Option<&'static str>,
    }

    impl Executor for Fake {
        fn claim(&self, _identity: &Identity) -> Result<Claim> {
            Ok(self.claim.clone())
        }

        fn run(&self, _identity: &Identity, request: &Request) -> Result<Reply> {
            self.ran.lock().unwrap().push(request.clone());
            match self.fail {
                Some(why) => bail!(why),
                None => Ok(Reply {
                    ok: true,
                    head: Some("abc".into()),
                    ..Reply::default()
                }),
            }
        }
    }

    impl Fake {
        fn ran(&self) -> usize {
            self.ran.lock().unwrap().len()
        }
    }

    fn fake(worktree: &Path) -> Fake {
        Fake {
            claim: Claim {
                owner: Some("w1".into()),
                status: "running".into(),
                worktree: Some(worktree.to_path_buf()),
            },
            ran: Mutex::new(Vec::new()),
            fail: None,
        }
    }

    fn me() -> Identity {
        Identity {
            worker_id: "w1".into(),
        }
    }

    fn ask(exec: &Fake, v: &serde_json::Value) -> Reply {
        handle(&serde_json::to_vec(v).unwrap(), &me(), exec)
    }

    fn refused(v: serde_json::Value, text: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        let reply = ask(&exec, &v);
        assert!(!reply.ok, "{v}");
        let error = reply.error.unwrap();
        assert!(error.contains(text), "{v}: {error}");
        assert_eq!(exec.ran(), 0, "{v}: a refused request runs nothing");
    }

    fn commit(paths: &[&str]) -> serde_json::Value {
        serde_json::json!({"verb": "commit", "message": "m", "paths": paths})
    }

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn every_verb() -> Vec<serde_json::Value> {
        vec![
            serde_json::json!({"verb": "worktree_new", "name": "feat"}),
            serde_json::json!({"verb": "worktree_new", "name": "feat", "from": "main"}),
            serde_json::json!({"verb": "worktree_drop", "name": "feat", "reason": "r", "keep_branch": true}),
            commit(&["a.txt", "dir/b c.txt"]),
            serde_json::json!({"verb": "land_rebase"}),
            serde_json::json!({"verb": "land_advance", "tested": ID}),
            serde_json::json!({"verb": "worktree_remove"}),
        ]
    }

    #[test]
    fn each_verb_runs_once() {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        for v in every_verb() {
            let reply = ask(&exec, &v);
            assert!(reply.ok, "{v}: {reply:?}");
        }
        let ran: Vec<_> = exec
            .ran
            .lock()
            .unwrap()
            .iter()
            .map(|r| serde_json::to_value(r).unwrap())
            .collect();
        assert_eq!(ran, every_verb());
    }

    #[test]
    fn a_reply_holds_only_its_own_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let reply = ask(
            &fake(tmp.path()),
            &serde_json::json!({"verb": "land_rebase"}),
        );
        assert_eq!(
            serde_json::to_string(&reply).unwrap(),
            r#"{"ok":true,"head":"abc"}"#
        );
        let more = r#"{"ok":true,"extra":1}"#;
        assert!(serde_json::from_str::<Reply>(more).is_err());
    }

    #[test]
    fn an_oversize_request_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        let mut line = br#"{"verb": "land_rebase"}"#.to_vec();
        line.resize(MAX_REQUEST, b' ');
        assert!(handle(&line, &me(), &exec).ok);
        line.push(b' ');

        let reply = handle(&line, &me(), &exec);

        assert!(reply.error.unwrap().contains("over 16384 bytes"));
        assert_eq!(exec.ran(), 1);
    }

    #[test]
    fn a_line_that_is_not_one_json_object_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        for line in [
            &b""[..],
            b"land_rebase",
            b"[]",
            b"\xff\xfe",
            br#"{"verb": "land_rebase"} {"verb": "land_rebase"}"#,
            br#"{"verb": "land_rebase", "verb": "worktree_remove"}"#,
        ] {
            let reply = handle(line, &me(), &exec);
            assert!(!reply.ok, "{}", String::from_utf8_lossy(line));
        }
        assert_eq!(exec.ran(), 0);
    }

    #[test]
    fn an_unknown_verb_is_refused() {
        for verb in ["pr", "land", "Commit", "", "worktree-new"] {
            refused(serde_json::json!({"verb": verb}), "not a broker request");
        }
        refused(serde_json::json!({"name": "x"}), "not a broker request");
    }

    #[test]
    fn an_unknown_field_is_refused_for_every_verb() {
        for mut v in every_verb() {
            v["worker_id"] = "w2".into();
            refused(v, "not a broker request");
        }
    }

    #[test]
    fn a_missing_field_or_a_wrong_type_is_refused() {
        for v in [
            serde_json::json!({"verb": "worktree_new"}),
            serde_json::json!({"verb": "worktree_drop", "name": "x", "reason": "r"}),
            serde_json::json!({"verb": "commit", "message": "m"}),
            serde_json::json!({"verb": "commit", "message": "m", "paths": "a"}),
            serde_json::json!({"verb": "land_advance"}),
            serde_json::json!({"verb": "land_advance", "tested": 1}),
        ] {
            refused(v, "not a broker request");
        }
    }

    #[test]
    fn a_name_outside_the_name_rule_is_refused() {
        let long = "x".repeat(61);
        for name in ["", "a/b", "..", "a b", "a\n", "é", long.as_str()] {
            let text = "1 to 60 letters";
            refused(
                serde_json::json!({"verb": "worktree_new", "name": name}),
                text,
            );
            refused(
                serde_json::json!({"verb": "worktree_drop", "name": name, "reason": "r", "keep_branch": false}),
                text,
            );
        }
    }

    #[test]
    fn a_from_that_is_an_option_or_has_a_control_character_is_refused() {
        for from in ["", "-b", "--exec=x", "main\nx", "main\rx", "main\u{0}"] {
            refused(
                serde_json::json!({"verb": "worktree_new", "name": "x", "from": from}),
                "invalid base ref",
            );
        }
    }

    #[test]
    fn a_drop_reason_must_have_text() {
        for reason in ["", "  ", "a\u{0}b"] {
            refused(
                serde_json::json!({"verb": "worktree_drop", "name": "x", "reason": reason, "keep_branch": false}),
                "reason",
            );
        }
    }

    #[test]
    fn a_commit_message_outside_the_message_rule_is_refused() {
        let long = "x".repeat(4097);
        for message in ["", " \n\t", "a\u{0}b", long.as_str()] {
            refused(
                serde_json::json!({"verb": "commit", "message": message, "paths": ["a"]}),
                "message",
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        let exec = fake(tmp.path());
        let v = serde_json::json!({"verb": "commit", "message": "x".repeat(4096), "paths": ["a"]});
        assert!(ask(&exec, &v).ok);
    }

    #[test]
    fn a_commit_takes_1_to_1000_paths() {
        refused(commit(&[]), "1 to 1000 paths");
        refused(commit(&vec!["a"; 1001]), "1 to 1000 paths");
        let tmp = tempfile::tempdir().unwrap();
        assert!(ask(&fake(tmp.path()), &commit(&vec!["a"; 1000])).ok);
    }

    #[test]
    fn a_tested_value_that_is_not_a_full_commit_id_is_refused() {
        let upper = ID.to_uppercase();
        for tested in ["", "HEAD", "--help", &ID[..39], upper.as_str()] {
            refused(
                serde_json::json!({"verb": "land_advance", "tested": tested}),
                "commit id",
            );
        }
    }

    #[test]
    fn a_worker_that_does_not_own_its_task_is_refused() {
        for owner in [None, Some("w2".to_string())] {
            let tmp = tempfile::tempdir().unwrap();
            let mut exec = fake(tmp.path());
            exec.claim.owner = owner;
            for v in every_verb() {
                let reply = ask(&exec, &v);
                assert!(reply.error.unwrap().contains("no longer owns"), "{v}");
            }
            assert_eq!(exec.ran(), 0);
        }
    }

    #[test]
    fn a_task_that_ended_is_refused() {
        for status in ["done", "cancelled", "no such status"] {
            let tmp = tempfile::tempdir().unwrap();
            let mut exec = fake(tmp.path());
            exec.claim.status = status.into();
            for v in every_verb() {
                let reply = ask(&exec, &v);
                assert!(reply.error.unwrap().contains(status), "{v}");
            }
            assert_eq!(exec.ran(), 0);
        }
    }

    #[test]
    fn a_commit_without_a_worktree_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mut exec = fake(tmp.path());
        exec.claim.worktree = None;

        let reply = ask(&exec, &commit(&["a"]));

        assert!(reply.error.unwrap().contains("no worktree"));
        assert_eq!(exec.ran(), 0);
    }

    #[test]
    fn an_executor_error_reaches_the_client() {
        let tmp = tempfile::tempdir().unwrap();
        let mut exec = fake(tmp.path());
        exec.fail = Some("the ledger is locked");

        let reply = ask(&exec, &serde_json::json!({"verb": "land_rebase"}));

        assert!(!reply.ok);
        assert_eq!(reply.error.as_deref(), Some("the ledger is locked"));
    }

    #[test]
    fn a_path_that_names_a_place_outside_the_worktree_is_refused() {
        for path in [
            "",
            "..",
            "../x",
            "a/../../x",
            "a/..",
            "/etc/passwd",
            "-A",
            "--all",
            "a\u{0}",
        ] {
            refused(commit(&["ok.txt", path]), "path");
        }
    }

    #[test]
    fn a_path_into_a_git_folder_is_refused() {
        for path in [
            ".git",
            ".git/",
            ".git/config",
            "./.git/config",
            ".GIT/config",
            "sub/.git/config",
        ] {
            refused(commit(&[path]), "path");
        }
        let tmp = tempfile::tempdir().unwrap();
        for path in [".gitignore", ".github/x", "a.git", "new/dir/file"] {
            check_path(tmp.path(), path).unwrap();
        }
    }

    #[test]
    fn a_symlink_that_leaves_the_worktree_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        std::fs::write(tmp.path().join("secret"), "s").unwrap();
        symlink(tmp.path(), wt.join("out")).unwrap();
        symlink("../secret", wt.join("file")).unwrap();
        symlink("../absent", wt.join("dangling")).unwrap();
        symlink("loop", wt.join("loop")).unwrap();
        std::fs::write(wt.join("real"), "r").unwrap();
        symlink("real", wt.join("inside")).unwrap();

        for path in [
            "out",
            "out/secret",
            "out/absent/x",
            "file",
            "dangling",
            "loop",
        ] {
            let exec = fake(&wt);
            let reply = ask(&exec, &commit(&["real", path]));
            assert!(!reply.ok, "{path}");
            assert_eq!(exec.ran(), 0, "{path}");
        }
        assert!(ask(&fake(&wt), &commit(&["real", "inside", "gone/x"])).ok);
    }
}
