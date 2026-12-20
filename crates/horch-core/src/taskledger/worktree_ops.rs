use super::{
    finish::{self, WorktreeRow},
    git::Git,
    model::WorktreeStatus,
    runs,
    sql_words::{self, word},
    store::Store,
    tasks, util, workers,
};
use crate::langrules::deliver;
use crate::langrules::mirror::SyncReport;
use anyhow::{bail, Context, Result};
use rusqlite::params;
use std::path::{Path, PathBuf};

pub(crate) fn valid_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 60
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("worktree name must contain 1 to 60 letters, digits, '-' or '_'");
    }
    Ok(())
}

pub(crate) fn add_worktree(
    git: &Git,
    root: &Path,
    branch: &str,
    path: &str,
    commit: &str,
) -> Result<()> {
    let existed = git.branch_exists(root, branch);
    let added = git.run(root, &["worktree", "add", "-b", branch, path, commit]);
    if added.is_err() && !existed && git.branch_exists(root, branch) {
        let reference = format!("refs/heads/{branch}");
        let _ = git.try_run(root, &["update-ref", "-d", &reference, commit]);
    }
    added.map(|_| ())
}

pub(crate) fn remove_stale_entry(git: &Git, root: &Path, path: &str) -> Result<Option<String>> {
    let entry = format!("worktree {path}");
    let listed = git.run(root, &["worktree", "list", "--porcelain"])?;
    if !listed.lines().any(|line| line == entry) {
        return Ok(None);
    }
    let out = git.try_run(root, &["worktree", "remove", path])?;
    Ok((!out.ok).then(|| format!("git worktree remove: {}", out.stderr)))
}

pub(crate) fn folder(project: &Path, outside: Option<&Path>) -> PathBuf {
    outside.map_or_else(|| project.join(".worktrees"), Path::to_path_buf)
}

pub(crate) fn taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn moved_to(existing: &WorktreeRow, outside: Option<&Path>) -> Result<Option<String>> {
    let path = Path::new(&existing.path);
    let Some(root) = outside.filter(|_| path.exists()) else {
        return Ok(None);
    };
    let here = path.parent().and_then(|p| p.canonicalize().ok());
    if here.is_some() && here == root.canonicalize().ok() {
        return Ok(None);
    }
    let to = root.join(path.file_name().context("the worktree path has no name")?);
    if taken(&to) {
        bail!("{} exists already; nothing moved", to.display());
    }
    Ok(Some(to.to_string_lossy().into_owned()))
}

pub(crate) fn take_over(
    store: &mut Store,
    git: &Git,
    existing: &WorktreeRow,
    worker_id: &str,
    outside: Option<&Path>,
) -> Result<WorktreeRow> {
    let to = moved_to(existing, outside)?;
    store.immediate(|tx| {
        tx.execute(
            "UPDATE worktrees SET worker_id = ?2, path = COALESCE(?3, path) WHERE worktree_id = ?1",
            params![existing.worktree_id, worker_id, to],
        )?;
        if let Some(to) = &to {
            let root = Path::new(&existing.repo_root);
            git.run(root, &["worktree", "move", &existing.path, to])?;
        }
        Ok(())
    })?;
    finish::worktree(store.conn(), &existing.worktree_id)
}

pub fn create(
    store: &mut Store,
    git: &Git,
    worker_id: &str,
    name: &str,
    from: Option<&str>,
    scratch: bool,
    outside: Option<&Path>,
) -> Result<WorktreeRow> {
    if !scratch && from.is_none() {
        return finish::worktree_new_in(store, git, worker_id, name, outside);
    }
    valid_name(name)?;
    let worker = workers::get(store.conn(), worker_id)?;
    let run = runs::get(
        store.conn(),
        worker.run_id.as_deref().context("worker has no run")?,
    )?;
    let task = worker
        .task_id
        .as_deref()
        .map(|id| tasks::get(store.conn(), id))
        .transpose()?;
    if !scratch {
        let t = task.as_ref().context("run horch ledger claim first")?;
        if t.current_worker_id.as_deref() != Some(worker_id) {
            bail!("this worker no longer owns the task");
        }
        if !t.uses_worktree() {
            bail!("this task works in the shared checkout");
        }
        if let Some(wt) = finish::worktree_of(store.conn(), &t.task_id)? {
            if from.is_some_and(|f| f != wt.base) {
                bail!(
                    "existing worktree base is {}; drop it before changing base",
                    wt.base
                );
            }
            return take_over(store, git, &wt, worker_id, outside);
        }
    }
    runs::refuse_opaque_id(name)?;
    let root = Path::new(&run.project_root);
    let base = from
        .or(run.run_branch.as_deref())
        .or(run.base_branch.as_deref())
        .context("run has no git base")?;
    if base.starts_with('-') || base.contains(['\n', '\r']) {
        bail!("invalid base ref");
    }
    let commit = git.rev(root, base)?;
    let slug = if scratch {
        format!("_scratch/{name}")
    } else {
        format!("T{}-{name}", task.as_ref().unwrap().seq)
    };
    let path = folder(root, outside.filter(|_| !scratch)).join(slug);
    let branch = if scratch {
        format!("fleet-scratch-{}-{name}", run.slug)
    } else {
        format!(
            "{}-T{}-{name}",
            run.run_branch.as_deref().unwrap_or("fleet"),
            task.as_ref().unwrap().seq
        )
    };
    if taken(&path) || git.branch_exists(root, &branch) {
        bail!("worktree path or branch already exists; pick another name");
    }
    let id = util::new_id();
    let path_text = path.to_string_lossy().into_owned();
    store.immediate(|tx| {
        add_worktree(git, root, &branch, &path_text, &commit)?;
        let persisted=(|| -> Result<()> {
            tx.execute(&format!("INSERT INTO worktrees (worktree_id,task_id,worker_id,repo_root,path,branch,base,base_commit,status,origin,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,{open},'native',?9)",open=word(WorktreeStatus::Open)),params![id,if scratch {None}else{task.as_ref().map(|t|t.task_id.as_str())},worker_id,run.project_root,path_text,branch,base,commit,util::now()])?;
            tx.execute("INSERT INTO worktree_modes(worktree_id,run_id,name,scratch) VALUES (?1,?2,?3,?4)",params![id,run.run_id,name,scratch])?;
            Ok(())
        })();
        if let Err(err)=persisted {
            let _=git.remove_worktree(root,&path_text);
            let _=git.try_run(root,&["branch","-d",&branch]);
            return Err(err);
        }
        Ok(())
    })?;
    finish::worktree(store.conn(), &id)
}

pub fn sync_rules_mirror(git: &Git, user_rules: &Path, wt: &WorktreeRow) {
    let path = Path::new(&wt.path);
    if path.starts_with(&wt.repo_root) {
        return;
    }
    let reason = match deliver::sync_mirror(git, user_rules, path) {
        Ok(Some(SyncReport {
            skipped: Some(reason),
            ..
        })) => reason,
        Ok(_) => return,
        Err(e) => format!("{e:#}"),
    };
    eprintln!("horch ledger worktree: NOTE: language rules are not delivered: {reason}");
}

pub fn find(store: &Store, run_id: &str, name: &str) -> Result<WorktreeRow> {
    let mut stmt=store.conn().prepare(&format!("SELECT w.worktree_id,w.path,m.name FROM worktrees w LEFT JOIN tasks t ON t.task_id=w.task_id LEFT JOIN worktree_modes m ON m.worktree_id=w.worktree_id WHERE (t.run_id=?1 OR m.run_id=?1) AND w.status NOT IN ({gone})",gone=sql_words::list(sql_words::WORKTREES_GONE)))?;
    let rows = stmt
        .query_map([run_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let ids: Vec<_> = rows
        .into_iter()
        .filter(|(id, path, mode)| {
            id == name
                || mode.as_deref() == Some(name)
                || Path::new(path).file_name().is_some_and(|p| p == name)
        })
        .map(|r| r.0)
        .collect();
    if ids.len() != 1 {
        bail!(
            "expected one registered worktree named {name}, found {}",
            ids.len()
        );
    }
    finish::worktree(store.conn(), &ids[0])
}

fn verified_head(git: &Git, root: &Path, wt: &WorktreeRow) -> Result<String> {
    let path = Path::new(&wt.path);
    let recorded = git.rev(root, &wt.branch)?;
    if !path.exists() {
        return Ok(recorded);
    }
    let branch = git.current_branch(path).with_context(|| {
        format!("worktree HEAD is detached or unreadable; reattach the recorded branch {} before dropping it; nothing removed", wt.branch)
    })?;
    if branch != wt.branch {
        bail!("worktree is on {branch}, not its recorded branch {}; nothing removed (including with --keep-branch)", wt.branch);
    }
    let actual = git.rev(path, "HEAD")?;
    if actual != recorded {
        bail!(
            "worktree HEAD differs from its recorded branch {}; nothing removed",
            wt.branch
        );
    }
    Ok(actual)
}

pub fn drop_worktree(
    store: &mut Store,
    git: &Git,
    run_id: &str,
    name: &str,
    reason: &str,
    keep_branch: bool,
) -> Result<WorktreeRow> {
    if reason.trim().is_empty() {
        bail!("give a nonempty --reason");
    }
    let wt = find(store, run_id, name)?;
    let root = PathBuf::from(&wt.repo_root);
    let path = Path::new(&wt.path);
    if path.exists() && !git.dirty(path)?.is_empty() {
        bail!("worktree has uncommitted or untracked changes; nothing removed");
    }
    if !git.stashes_on(&root, &wt.branch)?.is_empty() {
        bail!("worktree branch has a stash; nothing removed");
    }
    let refs = git.run(
        &root,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?;
    let own = format!("refs/heads/{}", wt.branch);
    let head = verified_head(git, &root, &wt)?;
    let mut args = vec!["rev-list", head.as_str(), "--not"];
    args.extend(refs.lines().filter(|r| *r != own));
    let unique = git.run(&root, &args)?;
    if !keep_branch && !unique.is_empty() {
        bail!("worktree has unpublished commits that exist nowhere else; use --keep-branch; nothing removed");
    }
    store.immediate(|tx| {
        if verified_head(git, &root, &wt)? != head {
            bail!("worktree HEAD changed during the drop checks; nothing removed");
        }
        if path.exists() {
            let out = git.remove_worktree(&root, &wt.path)?;
            if !out.ok {
                bail!("git worktree remove: {}", out.stderr);
            }
        } else if let Some(why) = remove_stale_entry(git, &root, &wt.path)? {
            bail!(why);
        }
        if !keep_branch && git.branch_exists(&root, &wt.branch) {
            let _ = git.try_run(&root, &["branch", "-d", &wt.branch]);
        }
        tx.execute(
            &format!("UPDATE worktrees SET status={abandoned},reason=?2,cleaned_at=?3 WHERE worktree_id=?1",abandoned=word(WorktreeStatus::Abandoned)),
            params![wt.worktree_id, reason, util::now()],
        )?;
        Ok(())
    })?;
    finish::worktree(store.conn(), &wt.worktree_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn repo() -> (tempfile::TempDir, PathBuf, Git, String) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("repo");
        let git = Git::new("git");
        std::fs::create_dir(&root).unwrap();
        git.run(&root, &["init", "-q"]).unwrap();
        git.run(
            &root,
            &[
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        )
        .unwrap();
        let commit = git.rev(&root, "HEAD").unwrap();
        (tmp, root, git, commit)
    }

    #[test]
    fn a_failed_worktree_add_removes_the_branch_it_made() {
        let (_tmp, root, git, commit) = repo();
        let admin = root.join(".git").join("worktrees");
        std::fs::create_dir(&admin).unwrap();
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o555)).unwrap();
        if std::fs::create_dir(admin.join("probe")).is_ok() {
            return;
        }
        let path = root.join(".worktrees").join("T1-x");

        let added = add_worktree(&git, &root, "fleet-T1-x", &path.to_string_lossy(), &commit);
        std::fs::set_permissions(&admin, std::fs::Permissions::from_mode(0o755)).unwrap();

        assert!(added.is_err());
        assert!(!git.branch_exists(&root, "fleet-T1-x"));
        assert!(!path.exists());
    }

    #[test]
    fn a_failed_worktree_add_keeps_a_branch_that_was_there_before() {
        let (_tmp, root, git, commit) = repo();
        git.run(&root, &["branch", "fleet-T1-x", &commit]).unwrap();
        let path = root.join(".worktrees").join("T1-x");

        let added = add_worktree(&git, &root, "fleet-T1-x", &path.to_string_lossy(), &commit);

        assert!(added.is_err());
        assert!(git.branch_exists(&root, "fleet-T1-x"));
    }

    fn gone_worktree(git: &Git, root: &Path, commit: &str, name: &str) -> String {
        let path = root.join(".worktrees").join(name);
        let path = path.to_string_lossy().into_owned();
        add_worktree(git, root, name, &path, commit).unwrap();
        std::fs::remove_dir_all(&path).unwrap();
        path
    }

    fn registered(git: &Git, root: &Path, path: &str) -> bool {
        let entry = format!("worktree {path}");
        let listed = git.run(root, &["worktree", "list", "--porcelain"]).unwrap();
        listed.lines().any(|line| line == entry)
    }

    #[test]
    fn fu_a25_remove_stale_entry_removes_only_the_named_entry() {
        let (_tmp, root, git, commit) = repo();
        let mine = gone_worktree(&git, &root, &commit, "T1-x");
        let other = gone_worktree(&git, &root, &commit, "T2-y");

        assert_eq!(remove_stale_entry(&git, &root, &mine).unwrap(), None);

        assert!(!registered(&git, &root, &mine));
        assert!(registered(&git, &root, &other));
        git.run(&root, &["branch", "-d", "T1-x"]).unwrap();
    }

    #[test]
    fn fu_a25_remove_stale_entry_keeps_a_locked_entry_and_reports_it() {
        let (_tmp, root, git, commit) = repo();
        let mine = gone_worktree(&git, &root, &commit, "T1-x");
        git.run(&root, &["worktree", "lock", &mine]).unwrap();

        let why = remove_stale_entry(&git, &root, &mine).unwrap();

        assert!(why.is_some_and(|w| w.starts_with("git worktree remove: ")));
        assert!(registered(&git, &root, &mine));
    }

    #[test]
    fn fu_a25_remove_stale_entry_ignores_a_path_git_does_not_list() {
        let (_tmp, root, git, _) = repo();
        let path = root
            .join(".worktrees")
            .join("never")
            .to_string_lossy()
            .into_owned();

        assert_eq!(remove_stale_entry(&git, &root, &path).unwrap(), None);
    }

    #[test]
    fn a_worktree_add_makes_the_branch_and_the_folder() {
        let (_tmp, root, git, commit) = repo();
        let path = root.join(".worktrees").join("T1-x");

        add_worktree(&git, &root, "fleet-T1-x", &path.to_string_lossy(), &commit).unwrap();

        assert!(git.branch_exists(&root, "fleet-T1-x"));
        assert!(path.join(".git").exists());
    }

    fn rust_repo_with_rule() -> (tempfile::TempDir, PathBuf, Git, String, PathBuf) {
        let (tmp, root, git, _) = repo();
        std::fs::write(root.join("a.rs"), "fn a() {}\n").unwrap();
        git.run(&root, &["add", "a.rs"]).unwrap();
        git.run(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "-m",
                "rs",
            ],
        )
        .unwrap();
        let commit = git.rev(&root, "HEAD").unwrap();
        let user = tmp.path().join("user-rules");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("rust-a.md"),
            "---\nhorch-rule: 1\nid: rust-a\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule.\n",
        )
        .unwrap();
        (tmp, root, git, commit, user)
    }

    fn row(root: &Path, path: &Path) -> WorktreeRow {
        WorktreeRow {
            worktree_id: "w1".into(),
            task_id: None,
            worker_id: None,
            repo_root: root.to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            branch: "b".into(),
            base: "main".into(),
            base_commit: None,
            status: "open".into(),
            landed_commit: None,
            bytes_on_disk: None,
            reason: None,
        }
    }

    #[test]
    fn a_worktree_outside_the_main_checkout_gets_its_own_rule_mirror() {
        let (tmp, root, git, commit, user) = rust_repo_with_rule();
        let outside = tmp.path().canonicalize().unwrap().join("outside");
        add_worktree(
            &git,
            &root,
            "fleet-T1-o",
            &outside.to_string_lossy(),
            &commit,
        )
        .unwrap();
        let inside = root.join(".worktrees").join("T2-i");
        add_worktree(
            &git,
            &root,
            "fleet-T2-i",
            &inside.to_string_lossy(),
            &commit,
        )
        .unwrap();

        sync_rules_mirror(&git, &user, &row(&root, &outside));
        sync_rules_mirror(&git, &user, &row(&root, &inside));

        assert!(outside.join(".claude/rules/horch/rust-a.md").exists());
        assert!(!inside.join(".claude").exists());
        assert!(!root.join(".claude").exists());
    }
}
