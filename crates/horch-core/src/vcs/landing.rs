use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, Utc};
use horch_marketplace::git::{GitOutput, GitRunner};
use serde::{Deserialize, Serialize};

use crate::digest::sha256_bytes;
use crate::fsx::{self, DirLock, PRIVATE_FILE};
use crate::taskledger::git::Git;
use crate::vcs::outside_root;
use crate::workspace::paneshell::shell_word;

const LOCK_STALE_AFTER: Duration = Duration::from_secs(60 * 60);
const LOCK_TIMEOUT: Duration = Duration::from_secs(30);
const LOCK_HEARTBEAT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaimState {
    Open,
    Landed,
    Unlanded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub id: String,
    pub name: String,
    pub role: String,
    pub record_id: Option<String>,
    pub path: PathBuf,
    pub branch: String,
    pub base: String,
    pub base_commit: String,
    #[serde(with = "rfc3339")]
    pub created_at: DateTime<Utc>,
    pub state: ClaimState,
    pub landed_commit: Option<String>,
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<ClaimEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimEvent {
    #[serde(with = "rfc3339")]
    pub at: DateTime<Utc>,
    pub event: String,
    pub text: String,
}

impl Claim {
    fn open(
        top: &Path,
        role: &str,
        name: &str,
        record_id: Option<&str>,
        base: String,
        base_commit: String,
    ) -> Claim {
        Claim {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: name.to_owned(),
            role: role.to_owned(),
            record_id: record_id.map(str::to_owned),
            path: top.join(".worktrees").join(format!("{role}-{name}")),
            branch: format!("wt/{role}-{name}"),
            base,
            base_commit,
            created_at: Utc::now(),
            state: ClaimState::Open,
            landed_commit: None,
            reason: None,
            events: Vec::new(),
        }
    }

    fn is_open_for_role(&self, role: &str) -> bool {
        self.role == role && self.state == ClaimState::Open
    }

    fn is_open_for_record(&self, record_id: &str) -> bool {
        self.state == ClaimState::Open && self.record_id.as_deref() == Some(record_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimStatus {
    pub ahead: usize,
    pub dirty: usize,
    pub contained: bool,
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unregistered {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub ahead: usize,
    pub dirty: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnregisteredScan {
    pub entries: Vec<Unregistered>,
    pub skipped: Vec<Skipped>,
}

impl UnregisteredScan {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Worktree {
    path: PathBuf,
    branch: Option<String>,
    prunable: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landed {
    pub branch: String,
    pub base: String,
    pub commit: String,
    pub commits: usize,
    pub cleanup_note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Landing {
    runner: GitRunner,
    state_root: PathBuf,
    env: Vec<(OsString, OsString)>,
    recorded: Vec<PathBuf>,
    lock_stale_after: Duration,
    lock_timeout: Duration,
    lock_heartbeat: Duration,
}

#[derive(Debug)]
struct Repo {
    top: PathBuf,
    key: String,
}

impl Landing {
    pub fn new(git_bin: PathBuf, state_root: PathBuf) -> Self {
        Self {
            runner: GitRunner::new(git_bin),
            state_root,
            env: Vec::new(),
            recorded: Vec::new(),
            lock_stale_after: LOCK_STALE_AFTER,
            lock_timeout: LOCK_TIMEOUT,
            lock_heartbeat: LOCK_HEARTBEAT,
        }
    }

    pub fn with_recorded_worktrees(mut self, paths: Vec<PathBuf>) -> Self {
        self.recorded = paths;
        self
    }

    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.runner = self.runner.with_env(key, value);
        self.env.push((key.into(), value.into()));
        self
    }

    #[cfg(test)]
    fn with_lock_timing(mut self, stale: Duration, timeout: Duration, heartbeat: Duration) -> Self {
        self.lock_stale_after = stale;
        self.lock_timeout = timeout;
        self.lock_heartbeat = heartbeat;
        self
    }

    pub fn create(
        &self,
        dir: &Path,
        role: &str,
        record_id: Option<&str>,
        name: &str,
    ) -> Result<Claim> {
        validate_component("role", role)?;
        validate_component("name", name)?;
        let repo = self.repo(dir)?;
        let base = self.attached_branch(dir, "create a worktree")?;
        let base_commit = self.commit_of(dir, "HEAD")?;

        let (_guard, claims) = self.lock_and_load(&repo)?;
        let claim = Claim::open(&repo.top, role, name, record_id, base, base_commit);
        self.check_free(&repo, &claims, &claim)?;
        self.add_worktree(&repo, &claim)?;
        self.register(&repo, claims, claim)
    }

    fn register(&self, repo: &Repo, mut claims: Vec<Claim>, claim: Claim) -> Result<Claim> {
        claims.push(claim.clone());
        self.write_unlocked(repo, &claims).with_context(|| {
            format!(
                "the worktree and branch were kept, but the claim registry was not written; inspect with: git -C {} worktree list",
                path_word(&repo.top)
            )
        })?;
        Ok(claim)
    }

    fn check_free(&self, repo: &Repo, claims: &[Claim], wanted: &Claim) -> Result<()> {
        let Claim {
            role, name, branch, ..
        } = wanted;
        if claims
            .iter()
            .any(|claim| claim.role == *role && claim.name == *name)
        {
            bail!("worktree name '{name}' already exists for role '{role}'");
        }
        if wanted.path.exists() || self.ref_exists(&repo.top, &format!("refs/heads/{branch}"))? {
            bail!(
                "worktree name '{name}' already exists at {} or branch {branch} exists",
                wanted.path.display()
            );
        }
        Ok(())
    }

    fn add_worktree(&self, repo: &Repo, claim: &Claim) -> Result<()> {
        let Claim {
            path, branch, base, ..
        } = claim;
        let path_arg = path_text(path)?;
        self.run(
            &repo.top,
            &["worktree", "add", "-b", branch, path_arg, base],
        )
        .with_context(|| {
            format!(
                "creating worktree {}. Git kept the base {base} unchanged; retry with: git -C {} worktree add -b {} {} {}",
                path.display(),
                path_word(&repo.top),
                shell_word(branch),
                path_word(path),
                shell_word(base)
            )
        })?;
        Ok(())
    }

    pub fn land(
        &self,
        dir: &Path,
        role: &str,
        name: Option<&str>,
        check: Option<&str>,
    ) -> Result<Landed> {
        let repo = self.repo(dir)?;
        let (guard, mut claims) = self.lock_and_load(&repo)?;
        let index = select_open(&claims, role, name)?;
        let claim = claims[index].clone();
        let (mut result, set_upstream) = self
            .land_locked(&repo, &claim, check, &guard)
            .map_err(|error| anyhow!("{error}\n{}", hand_land_hint(&claim, &repo)))?;
        claims[index].state = ClaimState::Landed;
        claims[index].landed_commit = Some(result.commit.clone());
        claims[index].reason = None;
        self.write_unlocked(&repo, &claims)
            .with_context(|| self.registry_hint(&claim, &repo, &result.commit))?;
        result.cleanup_note = self.clean_up(&repo, &claim, set_upstream);
        Ok(result)
    }

    fn clean_up(&self, repo: &Repo, claim: &Claim, set_upstream: bool) -> Option<String> {
        let path = claim.path.to_string_lossy();
        let mut steps: Vec<(&str, Vec<&str>)> = Vec::new();
        if set_upstream {
            steps.push((
                "branch --set-upstream-to",
                vec!["branch", "--set-upstream-to", &claim.base, &claim.branch],
            ));
        }
        steps.push(("worktree remove", vec!["worktree", "remove", &path]));
        steps.push(("branch -d", vec!["branch", "-d", &claim.branch]));
        let failures = steps
            .into_iter()
            .filter_map(|(step, args)| {
                let error = self.run(&repo.top, &args).err()?;
                let words: Vec<String> = args.iter().map(|arg| shell_word(arg)).collect();
                Some(format!(
                    "cleanup step {step} failed: {}. Run: git -C {} {}",
                    one_line(&error),
                    path_word(&repo.top),
                    words.join(" ")
                ))
            })
            .collect::<Vec<_>>();
        (!failures.is_empty()).then(|| failures.join("; "))
    }

    fn registry_hint(&self, claim: &Claim, repo: &Repo, commit: &str) -> String {
        format!(
            "landed {} at {}, but the registry update failed; inspect {}",
            claim.branch,
            commit,
            self.registry_path(repo).display()
        )
    }

    pub fn status(&self, claim: &Claim) -> Result<ClaimStatus> {
        if is_worktree(&claim.path) {
            self.status_of_live(claim)
        } else {
            self.status_of_removed(claim)
        }
    }

    fn status_of_live(&self, claim: &Claim) -> Result<ClaimStatus> {
        let dirty = self.dirty_entries(&claim.path)?;
        let ahead = self.commits_between(&claim.path, &claim.base, &claim.branch)?;
        let contained = self.is_ancestor(&claim.path, &claim.branch, &claim.base)?;
        Ok(ClaimStatus {
            ahead,
            dirty,
            contained,
            exists: true,
        })
    }

    fn status_of_removed(&self, claim: &Claim) -> Result<ClaimStatus> {
        let repo = claim.path.parent().and_then(Path::parent).ok_or_else(|| {
            anyhow!(
                "claim path {} has no repository parent",
                claim.path.display()
            )
        })?;
        let (ahead, contained) =
            if self.ref_exists(repo, &format!("refs/heads/{}", claim.branch))? {
                (
                    self.commits_between(repo, &claim.base, &claim.branch)?,
                    self.is_ancestor(repo, &claim.branch, &claim.base)?,
                )
            } else {
                (0, claim.state == ClaimState::Landed)
            };
        Ok(ClaimStatus {
            ahead,
            dirty: 0,
            contained,
            exists: claim.path.is_dir(),
        })
    }

    pub fn reconcile(&self, dir: &Path) -> Result<Vec<Claim>> {
        let repo = self.repo(dir)?;
        let (_guard, mut claims) = self.lock_and_load(&repo)?;
        if self.reopen_landed(&mut claims, |_| true) {
            self.write_unlocked(&repo, &claims)?;
        }
        Ok(claims)
    }

    pub fn reopen_landed_for_record(&self, record_id: &str) -> Result<()> {
        for path in registry_files(&self.registry_dir())? {
            self.reopen_in_registry(&path?, |claim| {
                claim.record_id.as_deref() == Some(record_id)
            })?;
        }
        Ok(())
    }

    fn reopen_in_registry(&self, path: &Path, wanted: impl Fn(&Claim) -> bool) -> Result<()> {
        let Some(key) = path.file_stem().and_then(|stem| stem.to_str()) else {
            return Ok(());
        };
        if !registry_claims(path)?
            .iter()
            .any(|claim| wanted(claim) && has_leftover(claim))
        {
            return Ok(());
        }
        let _guard = self.lock(key)?;
        let mut claims = registry_claims(path)?;
        if self.reopen_landed(&mut claims, wanted) {
            write_registry(path, &claims)?;
        }
        Ok(())
    }

    fn reopen_landed(&self, claims: &mut [Claim], wanted: impl Fn(&Claim) -> bool) -> bool {
        let mut changed = false;
        for claim in claims
            .iter_mut()
            .filter(|claim| has_leftover(claim) && wanted(claim))
        {
            let text = match self.reopen_reason(claim) {
                Ok(None) => continue,
                Ok(Some(text)) => text,
                Err(error) => format!("reopen check failed: {}", one_line(&error)),
            };
            claim.state = ClaimState::Open;
            claim.events.push(ClaimEvent {
                at: Utc::now(),
                event: "reopened".to_owned(),
                text,
            });
            changed = true;
        }
        changed
    }

    fn reopen_reason(&self, claim: &Claim) -> Result<Option<String>> {
        let dir = &claim.path;
        if !is_worktree(dir) {
            return Ok(None);
        }
        let dirty = self.dirty_entries(dir)?;
        let tips = self.leftover_tips(claim)?;
        let mut unmerged = false;
        for tip in &tips {
            unmerged |= !self.is_ancestor(dir, tip, &claim.base)?;
        }
        if dirty == 0 && !unmerged {
            return Ok(None);
        }
        let ahead = self.commits_outside_base(claim, &tips)?;
        let head = match self.current_branch(dir)? {
            Some(branch) if branch == claim.branch => String::new(),
            Some(branch) => format!(", worktree HEAD on branch {branch}"),
            None => ", worktree HEAD detached".to_owned(),
        };
        Ok(Some(format!(
            "work after landing: {ahead} commits ahead, {dirty} uncommitted files{head}"
        )))
    }

    fn leftover_tips(&self, claim: &Claim) -> Result<Vec<String>> {
        let dir = &claim.path;
        let mut tips = Vec::new();
        if self.ref_exists(dir, &format!("refs/heads/{}", claim.branch))? {
            tips.push(self.commit_of(dir, &claim.branch)?);
        }
        let head = self.commit_of(dir, "HEAD")?;
        if !tips.contains(&head) {
            tips.push(head);
        }
        Ok(tips)
    }

    fn commits_outside_base(&self, claim: &Claim, tips: &[String]) -> Result<usize> {
        let not_base = format!("^{}", claim.base);
        let mut args = vec!["rev-list", "--count", &not_base];
        args.extend(tips.iter().map(String::as_str));
        self.text(&claim.path, &args)?
            .parse()
            .context("reading the commit count of a reopened claim")
    }

    pub fn claims(&self, dir: &Path) -> Result<Vec<Claim>> {
        let repo = self.repo(dir)?;
        let (_guard, claims) = self.lock_and_load(&repo)?;
        Ok(claims)
    }

    pub fn open_claims_for_record(&self, dir: &Path, record_id: &str) -> Result<Vec<Claim>> {
        Ok(self
            .claims(dir)?
            .into_iter()
            .filter(|claim| claim.is_open_for_record(record_id))
            .collect())
    }

    pub fn record_has_open_claims(&self, record_id: &str) -> Result<bool> {
        let mut found = false;
        for path in registry_files(&self.registry_dir())? {
            found |= registry_claims(&path?)?
                .iter()
                .any(|claim| claim.is_open_for_record(record_id));
        }
        Ok(found)
    }

    pub fn mark_unlanded(&self, dir: &Path, claim_id: &str, reason: &str) -> Result<Claim> {
        let repo = self.repo(dir)?;
        let (_guard, mut claims) = self.lock_and_load(&repo)?;
        let claim = claims
            .iter_mut()
            .find(|claim| claim.id == claim_id)
            .ok_or_else(|| anyhow!("claim '{claim_id}' does not exist"))?;
        if claim.state != ClaimState::Open {
            bail!("claim '{claim_id}' is not open");
        }
        claim.state = ClaimState::Unlanded;
        claim.reason = Some(reason.to_owned());
        let result = claim.clone();
        self.write_unlocked(&repo, &claims)?;
        Ok(result)
    }

    pub fn unregistered(&self, dir: &Path) -> Result<UnregisteredScan> {
        let repo = self.repo(dir)?;
        let base = self.attached_branch(dir, "scan unregistered worktrees")?;
        let registered = self.claims(dir)?;
        let mut scan = UnregisteredScan::default();
        for worktree in self.fleet_worktrees(&repo)? {
            self.scan_worktree(&mut scan, worktree, &repo, &registered, &base)?;
        }
        scan.entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(scan)
    }

    fn fleet_worktrees(&self, repo: &Repo) -> Result<Vec<Worktree>> {
        let root = repo.top.join(".worktrees");
        Ok(self
            .worktrees(&repo.top)?
            .into_iter()
            .filter(|worktree| worktree.path != repo.top)
            .filter(|worktree| {
                worktree.path.starts_with(&root) || outside_root::name(&worktree.path).is_some()
            })
            .collect())
    }

    fn scan_worktree(
        &self,
        scan: &mut UnregisteredScan,
        worktree: Worktree,
        repo: &Repo,
        registered: &[Claim],
        base: &str,
    ) -> Result<()> {
        let root = repo.top.join(".worktrees");
        match unreadable(&worktree) {
            Some(reason) => scan.skipped.push(Skipped {
                path: worktree.path,
                reason,
            }),
            None if self.is_claimed(registered, &worktree.path)
                || is_private_worktree(&root, &worktree.path) => {}
            None => scan.entries.extend(self.changed_worktree(worktree, base)?),
        }
        Ok(())
    }

    fn is_claimed(&self, registered: &[Claim], path: &Path) -> bool {
        registered.iter().any(|claim| claim.path == path)
            || self.recorded.contains(&path.to_path_buf())
    }

    fn changed_worktree(&self, worktree: Worktree, base: &str) -> Result<Option<Unregistered>> {
        let dirty = self.dirty_entries(&worktree.path)?;
        if worktree.branch.is_none() && dirty == 0 {
            return Ok(None);
        }
        let ahead = self.commits_between(&worktree.path, base, "HEAD")?;
        Ok((ahead != 0 || dirty != 0).then_some(Unregistered {
            path: worktree.path,
            branch: worktree.branch,
            ahead,
            dirty,
        }))
    }

    fn land_locked(
        &self,
        repo: &Repo,
        claim: &Claim,
        check: Option<&str>,
        guard: &fsx::DirLockGuard,
    ) -> Result<(Landed, bool)> {
        self.check_landable(claim)?;
        let base_checkout = self.only_base_checkout(repo, claim)?;
        let old_branch = self.commit_of(&claim.path, &claim.branch)?;
        let base_tip = self.commit_of(&repo.top, &claim.base)?;
        let rebase = self.output(&claim.path, &["rebase", &claim.base])?;
        if rebase.status != 0 {
            return Err(self.abort_rebase(claim, &old_branch, &rebase));
        }
        let new_branch = self.commit_of(&claim.path, &claim.branch)?;
        self.run_landing_check(claim, check, guard)
            .and_then(|()| self.finish_land(repo, claim, &base_tip, &new_branch, base_checkout))
            .map_err(|error| note_rebased(error, claim, &old_branch, &new_branch))
    }

    fn check_landable(&self, claim: &Claim) -> Result<()> {
        if !claim.path.is_dir() {
            bail!("worktree {} does not exist", claim.path.display());
        }
        let dirty = self.dirty_entries(&claim.path)?;
        if dirty != 0 {
            bail!(
                "refused to land: worktree {} has {dirty} modified, staged, or untracked entries",
                claim.path.display()
            );
        }
        Ok(())
    }

    fn only_base_checkout(&self, repo: &Repo, claim: &Claim) -> Result<Option<PathBuf>> {
        let base_checkouts = self
            .checkouts(repo)?
            .into_iter()
            .filter(|worktree| worktree.branch.as_deref() == Some(claim.base.as_str()))
            .map(|worktree| worktree.path)
            .collect::<Vec<_>>();
        if base_checkouts.len() > 1 {
            bail!(
                "refused to land: base {} is checked out in {} worktrees: {}",
                claim.base,
                base_checkouts.len(),
                base_checkouts
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        Ok(base_checkouts.into_iter().next())
    }

    fn checkouts(&self, repo: &Repo) -> Result<Vec<Worktree>> {
        let mut listed = self.worktrees(&repo.top)?;
        let is_top_listed = listed.iter().any(|worktree| worktree.path == repo.top);
        if let Some(main) = listed.first_mut().filter(|_| !is_top_listed) {
            main.path.clone_from(&repo.top);
        }
        Ok(listed)
    }

    fn abort_rebase(&self, claim: &Claim, old_branch: &str, rebase: &GitOutput) -> anyhow::Error {
        let conflicts = self
            .output(&claim.path, &["diff", "--name-only", "--diff-filter=U"])
            .map(|diff| diff.stdout_text())
            .unwrap_or_default();
        match self.restore_after_rebase(claim, old_branch) {
            Err(error) => error,
            Ok(()) => anyhow!(
                "git rebase {} failed: {}",
                claim.base,
                rebase_detail(&conflicts, rebase)
            ),
        }
    }

    fn restore_after_rebase(&self, claim: &Claim, old_branch: &str) -> Result<()> {
        let abort = self.output(&claim.path, &["rebase", "--abort"])?;
        if abort.status != 0 {
            bail!(
                "git rebase failed and git rebase --abort also failed: {}",
                stderr(&abort)
            );
        }
        let restored = self.commit_of(&claim.path, &claim.branch)?;
        if restored != old_branch {
            bail!("git rebase --abort did not restore branch {}", claim.branch);
        }
        Ok(())
    }

    fn run_landing_check(
        &self,
        claim: &Claim,
        check: Option<&str>,
        guard: &fsx::DirLockGuard,
    ) -> Result<()> {
        let Some(command) = check else {
            return Ok(());
        };
        let status = self.run_check_with_heartbeat(&claim.path, command, guard)?;
        if status.success() {
            Ok(())
        } else {
            Err(anyhow!("check failed with status {status}: {command}"))
        }
    }

    fn finish_land(
        &self,
        repo: &Repo,
        claim: &Claim,
        base_tip: &str,
        new_branch: &str,
        base_checkout: Option<PathBuf>,
    ) -> Result<(Landed, bool)> {
        let commits = self.commits_between(&claim.path, base_tip, new_branch)?;
        self.fast_forward(repo, claim, base_checkout.as_deref())?;
        let landed = Landed {
            branch: claim.branch.clone(),
            base: claim.base.clone(),
            commit: new_branch.to_owned(),
            commits,
            cleanup_note: None,
        };
        Ok((landed, base_checkout.is_none()))
    }

    fn fast_forward(&self, repo: &Repo, claim: &Claim, base_checkout: Option<&Path>) -> Result<()> {
        match base_checkout {
            Some(path) => self.run(path, &["merge", "--ff-only", &claim.branch])?,
            None => self.run(
                &repo.top,
                &["fetch", ".", &format!("{}:{}", claim.branch, claim.base)],
            )?,
        };
        if !self.is_ancestor(&repo.top, &claim.branch, &claim.base)? {
            bail!(
                "base {} does not contain {} after fast-forward",
                claim.base,
                claim.branch
            );
        }
        Ok(())
    }

    fn run_check_with_heartbeat(
        &self,
        dir: &Path,
        command: &str,
        guard: &fsx::DirLockGuard,
    ) -> Result<std::process::ExitStatus> {
        std::thread::scope(|scope| {
            let (stop, stopped) = mpsc::channel();
            let heartbeat = scope.spawn(move || self.refresh_until_stopped(guard, &stopped));
            let status = self.run_check(dir, command);
            let _ = stop.send(());
            let refreshed = heartbeat
                .join()
                .expect("lock heartbeat thread does not panic");
            let status = status?;
            refreshed?;
            Ok(status)
        })
    }

    fn refresh_until_stopped(
        &self,
        guard: &fsx::DirLockGuard,
        stopped: &mpsc::Receiver<()>,
    ) -> fsx::Result<()> {
        while stopped.recv_timeout(self.lock_heartbeat) == Err(RecvTimeoutError::Timeout) {
            guard.refresh()?;
        }
        Ok(())
    }

    fn repo(&self, dir: &Path) -> Result<Repo> {
        let common = dir.join(self.text(dir, &["rev-parse", "--git-common-dir"])?);
        let top = Git::new(self.runner.bin())
            .main_root(dir)
            .ok_or_else(|| anyhow!("git names no main worktree for {}", dir.display()))?;
        let common = common
            .canonicalize()
            .with_context(|| format!("canonicalizing git common dir {}", common.display()))?;
        let key = sha256_bytes(common.to_string_lossy().as_bytes()).hex();
        Ok(Repo { top, key })
    }

    fn lock_and_load(&self, repo: &Repo) -> Result<(fsx::DirLockGuard, Vec<Claim>)> {
        let guard = self.lock(&repo.key)?;
        Ok((guard, self.load_unlocked(repo)?))
    }

    fn lock(&self, key: &str) -> Result<fsx::DirLockGuard> {
        DirLock::acquire(
            &self.registry_dir(),
            key,
            self.lock_stale_after,
            self.lock_timeout,
        )
        .map_err(Into::into)
    }

    fn registry_dir(&self) -> PathBuf {
        self.state_root.join("worktrees")
    }

    fn registry_path(&self, repo: &Repo) -> PathBuf {
        self.registry_dir().join(format!("{}.json", repo.key))
    }

    fn load_unlocked(&self, repo: &Repo) -> Result<Vec<Claim>> {
        let path = self.registry_path(repo);
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("reading claim registry {}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
        }
    }

    fn write_unlocked(&self, repo: &Repo, claims: &[Claim]) -> Result<()> {
        let registry_dir = self.registry_dir();
        std::fs::create_dir_all(&registry_dir)
            .with_context(|| format!("creating {}", registry_dir.display()))?;
        write_registry(&self.registry_path(repo), claims)
    }

    fn run(&self, dir: &Path, args: &[&str]) -> Result<GitOutput> {
        self.runner.run(dir, args).map_err(Into::into)
    }

    fn output(&self, dir: &Path, args: &[&str]) -> Result<GitOutput> {
        self.runner.output(dir, args).map_err(Into::into)
    }

    fn text(&self, dir: &Path, args: &[&str]) -> Result<String> {
        Ok(self.run(dir, args)?.stdout_text())
    }

    fn commit_of(&self, dir: &Path, revision: &str) -> Result<String> {
        self.text(dir, &["rev-parse", "--verify", revision])
    }

    fn commits_between(&self, dir: &Path, from: &str, to: &str) -> Result<usize> {
        let commits = self.text(dir, &["rev-list", &format!("{from}..{to}")])?;
        Ok(line_count(&commits))
    }

    fn dirty_entries(&self, dir: &Path) -> Result<usize> {
        let status = self.text(dir, &["status", "--porcelain"])?;
        Ok(line_count(&status))
    }

    fn attached_branch(&self, dir: &Path, doing: &str) -> Result<String> {
        self.current_branch(dir)?
            .ok_or_else(|| anyhow!("cannot {doing} from a detached HEAD"))
    }

    fn current_branch(&self, dir: &Path) -> Result<Option<String>> {
        let out = self.output(dir, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        match out.status {
            0 => Ok(Some(out.stdout_text())),
            1 => Ok(None),
            _ => bail!("git symbolic-ref failed: {}", stderr(&out)),
        }
    }

    fn ref_exists(&self, dir: &Path, reference: &str) -> Result<bool> {
        let out = self.output(dir, &["show-ref", "--verify", "--quiet", reference])?;
        match out.status {
            0 => Ok(true),
            1 => Ok(false),
            _ => bail!("git show-ref failed: {}", stderr(&out)),
        }
    }

    fn is_ancestor(&self, dir: &Path, ancestor: &str, descendant: &str) -> Result<bool> {
        let out = self.output(dir, &["merge-base", "--is-ancestor", ancestor, descendant])?;
        match out.status {
            0 => Ok(true),
            1 => Ok(false),
            _ => bail!("git merge-base --is-ancestor failed: {}", stderr(&out)),
        }
    }

    fn worktrees(&self, repo: &Path) -> Result<Vec<Worktree>> {
        let text = self.text(repo, &["worktree", "list", "--porcelain"])?;
        Ok(text.split("\n\n").filter_map(parse_worktree).collect())
    }

    fn run_check(&self, dir: &Path, command: &str) -> Result<std::process::ExitStatus> {
        let mut child = Command::new("sh");
        child
            .arg("-c")
            .arg(command)
            .current_dir(dir)
            .stdin(Stdio::null());
        for (key, value) in &self.env {
            child.env(key, value);
        }
        child
            .status()
            .with_context(|| format!("running check: {command}"))
    }
}

fn parse_worktree(block: &str) -> Option<Worktree> {
    let last_value = |key: &str| block.lines().rev().find_map(|line| line.strip_prefix(key));
    let short_name = |branch: &str| {
        let name = branch.strip_prefix("refs/heads/").unwrap_or(branch);
        name.to_owned()
    };
    Some(Worktree {
        path: PathBuf::from(last_value("worktree ")?),
        branch: last_value("branch ").map(short_name),
        prunable: last_value("prunable").map(|reason| reason.trim().to_owned()),
    })
}

fn select_open(claims: &[Claim], role: &str, name: Option<&str>) -> Result<usize> {
    let matches: Vec<usize> = claims
        .iter()
        .enumerate()
        .filter(|(_, claim)| {
            claim.is_open_for_role(role) && name.is_none_or(|wanted| claim.name == wanted)
        })
        .map(|(index, _)| index)
        .collect();
    if let [index] = matches[..] {
        return Ok(index);
    }
    let names = claims
        .iter()
        .filter(|claim| claim.is_open_for_role(role))
        .map(|claim| claim.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Err(anyhow!(
        "cannot select one open claim for role '{role}'; found {}: [{}]",
        matches.len(),
        names
    ))
}

fn path_word(path: &Path) -> String {
    shell_word(&path.to_string_lossy())
}

fn hand_land_hint(claim: &Claim, repo: &Repo) -> String {
    format!(
        "Kept branch {name} and worktree when they still exist. Continue by hand:\ngit -C {path} status\ngit -C {path} rebase {base}\ngit -C {top} merge --ff-only {branch}\ngit -C {top} worktree remove {path}\ngit -C {top} branch -d {branch}",
        name = claim.branch,
        path = path_word(&claim.path),
        base = shell_word(&claim.base),
        top = path_word(&repo.top),
        branch = shell_word(&claim.branch),
    )
}

fn note_rebased(error: anyhow::Error, claim: &Claim, old: &str, new: &str) -> anyhow::Error {
    if old == new {
        error
    } else {
        anyhow!(
            "{error}\nbranch {} was rebased from {} to {}; the old tip is {} in the reflog",
            claim.branch,
            old,
            new,
            old
        )
    }
}

fn rebase_detail(conflicts: &str, rebase: &GitOutput) -> String {
    if conflicts.is_empty() {
        stderr(rebase)
    } else {
        format!(
            "conflicting files: {}",
            conflicts.lines().collect::<Vec<_>>().join(", ")
        )
    }
}

fn unreadable(worktree: &Worktree) -> Option<&'static str> {
    if worktree.prunable.is_some() {
        Some("prunable")
    } else if !worktree.path.is_dir() {
        Some("folder missing")
    } else {
        None
    }
}

fn is_private_worktree(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root)
        .ok()
        .and_then(|relative| relative.components().next())
        .is_some_and(|part| part.as_os_str().to_string_lossy().starts_with('_'))
}

fn registry_files(dir: &Path) -> Result<impl Iterator<Item = Result<PathBuf>> + '_> {
    let entries = read_dir_if_exists(dir)?.into_iter().flatten();
    let paths = entries.map(move |entry| {
        let entry = entry.with_context(|| format!("reading {}", dir.display()))?;
        Ok(entry.path())
    });
    let is_registry = |path: &PathBuf| path.extension().is_some_and(|kind| kind == "json");
    Ok(paths.filter(move |path| path.as_ref().map_or(true, is_registry)))
}

fn read_dir_if_exists(dir: &Path) -> Result<Option<std::fs::ReadDir>> {
    match std::fs::read_dir(dir) {
        Ok(entries) => Ok(Some(entries)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {}", dir.display())),
    }
}

fn registry_claims(path: &Path) -> Result<Vec<Claim>> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("reading claim registry {}", path.display()))?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("reading claim registry {}", path.display()))
}

fn write_registry(path: &Path, claims: &[Claim]) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(claims)?;
    fsx::write_atomic(path, &bytes, PRIVATE_FILE).map_err(Into::into)
}

fn validate_component(label: &str, value: &str) -> Result<()> {
    if value.is_empty() || matches!(value, "." | "..") || value.contains(['/', '\\']) {
        bail!("invalid worktree {label} '{value}'");
    }
    Ok(())
}

fn path_text(path: &Path) -> Result<&str> {
    path.to_str()
        .with_context(|| format!("path {} is not valid UTF-8", path.display()))
}

fn is_worktree(folder: &Path) -> bool {
    folder.join(".git").symlink_metadata().is_ok()
}

fn has_leftover(claim: &Claim) -> bool {
    claim.state == ClaimState::Landed && claim.path.is_dir()
}

fn one_line(error: &anyhow::Error) -> String {
    format!("{error:#}")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn line_count(text: &str) -> usize {
    text.lines().filter(|line| !line.is_empty()).count()
}

fn stderr(output: &GitOutput) -> String {
    String::from_utf8_lossy(&output.stderr).trim().to_owned()
}

mod rfc3339 {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S>(value: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&value.to_rfc3339())
    }

    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        DateTime::parse_from_rfc3339(&value)
            .map(|date| date.with_timezone(&Utc))
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Arc;
    use tempfile::TempDir;

    struct Fixture {
        _temp: TempDir,
        repo: PathBuf,
        state: PathBuf,
        config: PathBuf,
        landing: Landing,
    }

    impl Fixture {
        fn new() -> Self {
            let temp = tempfile::Builder::new()
                .prefix("horch-arc-31-")
                .tempdir_in(std::env::temp_dir())
                .unwrap();
            let repo = temp.path().join("repo");
            let state = temp.path().join("state");
            let config = temp.path().join("gitconfig");
            fs::write(&config, "").unwrap();
            fs::create_dir(&repo).unwrap();
            run_git(&repo, &config, &["init", "-b", "main"]);
            fs::write(repo.join("common.txt"), "initial\n").unwrap();
            run_git(&repo, &config, &["add", "common.txt"]);
            run_git(&repo, &config, &["commit", "-m", "initial"]);
            let landing = configured_landing(&state, &config);
            Self {
                _temp: temp,
                repo,
                state,
                config,
                landing,
            }
        }

        fn create(&self, role: &str, record: Option<&str>, name: &str) -> Claim {
            self.landing.create(&self.repo, role, record, name).unwrap()
        }

        fn commit_file(&self, dir: &Path, name: &str, contents: &str, message: &str) {
            fs::write(dir.join(name), contents).unwrap();
            run_git(dir, &self.config, &["add", name]);
            run_git(dir, &self.config, &["commit", "-m", message]);
        }

        fn git(&self, dir: &Path, args: &[&str]) -> String {
            run_git(dir, &self.config, args)
        }
    }

    fn configured_landing(state: &Path, config: &Path) -> Landing {
        Landing::new(PathBuf::from("git"), state.to_path_buf())
            .with_env("GIT_CONFIG_GLOBAL", config.to_str().unwrap())
            .with_env("GIT_CONFIG_NOSYSTEM", "1")
            .with_env("GIT_AUTHOR_NAME", "Horch Test")
            .with_env("GIT_AUTHOR_EMAIL", "horch@example.invalid")
            .with_env("GIT_COMMITTER_NAME", "Horch Test")
            .with_env("GIT_COMMITTER_EMAIL", "horch@example.invalid")
    }

    fn run_git(dir: &Path, config: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", config)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Horch Test")
            .env("GIT_AUTHOR_EMAIL", "horch@example.invalid")
            .env("GIT_COMMITTER_NAME", "Horch Test")
            .env("GIT_COMMITTER_EMAIL", "horch@example.invalid")
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    #[test]
    fn arc_31_registry_round_trips() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", Some("record-1"), "one");
        let fresh = configured_landing(&fixture.state, &fixture.config);
        assert_eq!(fresh.claims(&fixture.repo).unwrap(), vec![claim]);
    }

    #[test]
    fn arc_31_create_makes_branch_and_worktree_from_base() {
        let fixture = Fixture::new();
        let base = fixture.git(&fixture.repo, &["rev-parse", "HEAD"]);
        let claim = fixture.create("worker", None, "one");
        assert_eq!(claim.base, "main");
        assert_eq!(claim.base_commit, base);
        assert!(claim.path.is_dir());
        assert_eq!(
            fixture.git(&claim.path, &["branch", "--show-current"]),
            claim.branch
        );
        assert_eq!(fixture.git(&claim.path, &["rev-parse", "HEAD"]), base);
    }

    #[test]
    fn arc_31_create_fails_on_detached_head() {
        let fixture = Fixture::new();
        fixture.git(&fixture.repo, &["checkout", "--detach"]);
        let error = fixture
            .landing
            .create(&fixture.repo, "worker", None, "one")
            .unwrap_err();
        assert!(error.to_string().contains("detached HEAD"));
    }

    #[test]
    fn arc_31_create_refuses_an_existing_name() {
        let fixture = Fixture::new();
        fixture.create("worker", None, "one");
        let error = fixture
            .landing
            .create(&fixture.repo, "worker", None, "one")
            .unwrap_err();
        assert!(error.to_string().contains("already exists"));
    }

    #[test]
    fn arc_31_land_fast_forwards_base_removes_worktree_and_branch() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let expected = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        let landed = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap();
        assert_eq!(landed.commit, expected);
        assert_eq!(landed.commits, 1);
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), expected);
        assert!(!claim.path.exists());
        assert!(!fixture
            .landing
            .ref_exists(&fixture.repo, &format!("refs/heads/{}", claim.branch))
            .unwrap());
        assert_eq!(
            fixture.landing.claims(&fixture.repo).unwrap()[0].state,
            ClaimState::Landed
        );
    }

    #[test]
    fn arc_31_land_from_inside_the_worktree_completes() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let expected = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        let landed = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap();
        assert_eq!(landed.commit, expected);
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), expected);
        assert!(!claim.path.exists());
        assert!(!fixture
            .landing
            .ref_exists(&fixture.repo, &format!("refs/heads/{}", claim.branch))
            .unwrap());
        assert_eq!(
            fixture.landing.claims(&fixture.repo).unwrap()[0].state,
            ClaimState::Landed
        );
    }

    #[test]
    fn land_keeps_the_entry_of_a_worktree_that_another_command_is_adding() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        fixture.commit_file(&fixture.repo, "base.txt", "base\n", "base");
        fixture.git(
            &fixture.repo,
            &["config", "maintenance.autoDetach", "false"],
        );
        let half_added = fixture.repo.join(".git/worktrees/half-added");
        fs::create_dir(&half_added).unwrap();
        fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap();
        assert!(half_added.is_dir());
    }

    #[test]
    fn arc_31_land_rebases_when_base_moved() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        fixture.commit_file(&fixture.repo, "base.txt", "base\n", "base");
        let landed = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap();
        assert_eq!(landed.commits, 1);
        assert!(fixture.repo.join("worker.txt").is_file());
        assert!(fixture.repo.join("base.txt").is_file());
    }

    #[test]
    fn arc_31_land_refuses_modified_or_untracked_files() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let base = fixture.git(&fixture.repo, &["rev-parse", "main"]);
        fs::write(claim.path.join("worker.txt"), "modified\n").unwrap();
        fs::write(claim.path.join("untracked.txt"), "new\n").unwrap();
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap_err();
        assert!(error
            .to_string()
            .contains("2 modified, staged, or untracked"));
        assert!(error.to_string().contains("git -C"));
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), base);
        assert!(claim.path.is_dir());
    }

    #[test]
    fn arc_31_land_rebase_conflict_aborts_and_keeps_everything() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "common.txt", "worker\n", "worker");
        let branch = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        fixture.commit_file(&fixture.repo, "common.txt", "base\n", "base");
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap_err();
        assert!(error.to_string().contains("common.txt"));
        assert_eq!(fixture.git(&claim.path, &["rev-parse", "HEAD"]), branch);
        assert!(claim.path.is_dir());
    }

    #[test]
    fn arc_31_land_failing_check_keeps_everything() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let base = fixture.git(&fixture.repo, &["rev-parse", "main"]);
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), Some("exit 9"))
            .unwrap_err();
        assert!(error.to_string().contains("check failed"));
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), base);
        assert!(claim.path.is_dir());
    }

    #[test]
    fn arc_31_failed_check_after_rebase_names_the_old_tip() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let old = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        fixture.commit_file(&fixture.repo, "base.txt", "base\n", "base");
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), Some("exit 9"))
            .unwrap_err();
        let new = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        assert_ne!(new, old, "the moved base causes a real rebase");
        assert!(
            error.to_string().contains(&format!(
                "branch {} was rebased from {old} to {new}; the old tip is {old} in the reflog",
                claim.branch
            )),
            "{error:#}"
        );
    }

    #[test]
    fn arc_31_land_refuses_base_checked_out_twice() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let second = fixture._temp.path().join("second-main");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "--force",
                second.to_str().unwrap(),
                "main",
            ],
        );
        let before = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("base main is checked out in 2 worktrees"),
            "{text}"
        );
        assert!(text.contains(&fixture.repo.display().to_string()), "{text}");
        assert!(text.contains(&second.display().to_string()), "{text}");
        assert_eq!(fixture.git(&claim.path, &["rev-parse", "HEAD"]), before);
    }

    #[test]
    fn arc_31_long_check_keeps_the_lock() {
        let fixture = Fixture::new();
        let stale = Duration::from_secs(3600);
        let landing = configured_landing(&fixture.state, &fixture.config).with_lock_timing(
            stale,
            Duration::from_millis(200),
            Duration::from_millis(20),
        );
        let claim = landing
            .create(&fixture.repo, "worker", None, "one")
            .unwrap();
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let marker = fixture._temp.path().join("check-started");
        let release = fixture._temp.path().join("check-release");
        let command = format!(
            "touch {}; while [ ! -f {} ]; do sleep 0.02; done",
            marker.display(),
            release.display()
        );
        let worker_path = claim.path.clone();
        let worker_landing = landing.clone();
        let land = std::thread::spawn(move || {
            worker_landing.land(&worker_path, "worker", Some("one"), Some(&command))
        });
        let wait_for = |what: &str, done: &dyn Fn() -> bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            while !done() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if !done() {
                fs::write(&release, "").unwrap();
                panic!("{what}");
            }
        };
        wait_for("the check started", &|| marker.exists());
        let lock = fs::read_dir(fixture.state.join("worktrees"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "lock"))
            .expect("the land holds the registry lock");
        let mtime = || fs::metadata(&lock).and_then(|m| m.modified()).ok();
        let aged = std::time::SystemTime::now() - stale * 2;
        fs::File::open(&lock).unwrap().set_modified(aged).unwrap();
        wait_for("the heartbeat refreshed the lock", &|| {
            mtime().is_some_and(|t| t > aged + stale)
        });
        let second = landing.create(&fixture.repo, "worker-2", None, "two");
        fs::write(&release, "").unwrap();
        let error = second.unwrap_err();
        assert!(error.to_string().contains("timed out"), "{error:#}");
        land.join().unwrap().unwrap();
    }

    #[test]
    fn arc_31_land_refuses_when_base_checkout_has_conflicting_edits() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "common.txt", "worker\n", "worker");
        let base = fixture.git(&fixture.repo, &["rev-parse", "main"]);
        fs::write(fixture.repo.join("common.txt"), "local\n").unwrap();
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap_err();
        assert!(error.to_string().contains("local changes"));
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), base);
        assert_eq!(
            fs::read_to_string(fixture.repo.join("common.txt")).unwrap(),
            "local\n"
        );
        assert!(claim.path.is_dir());
    }

    #[test]
    fn arc_31_land_updates_a_base_that_is_not_checked_out() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let expected = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        fixture.git(&fixture.repo, &["switch", "-c", "parking"]);
        fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap();
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), expected);
        assert_eq!(
            fixture.git(&fixture.repo, &["branch", "--show-current"]),
            "parking"
        );
    }

    #[test]
    fn arc_31_two_lands_in_parallel_both_land() {
        let fixture = Fixture::new();
        let one = fixture.create("worker-1", None, "one");
        let two = fixture.create("worker-2", None, "two");
        fixture.commit_file(&one.path, "one.txt", "one\n", "one");
        fixture.commit_file(&two.path, "two.txt", "two\n", "two");
        let landing = Arc::new(fixture.landing.clone());
        let repo = fixture.repo.clone();
        let first = {
            let landing = Arc::clone(&landing);
            let repo = repo.clone();
            std::thread::spawn(move || landing.land(&repo, "worker-1", Some("one"), None))
        };
        let second = {
            let landing = Arc::clone(&landing);
            std::thread::spawn(move || landing.land(&repo, "worker-2", Some("two"), None))
        };
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
        assert!(fixture.repo.join("one.txt").is_file());
        assert!(fixture.repo.join("two.txt").is_file());
        assert_eq!(
            fixture
                .landing
                .claims(&fixture.repo)
                .unwrap()
                .iter()
                .filter(|claim| claim.state == ClaimState::Landed)
                .count(),
            2
        );
    }

    #[test]
    fn arc_31_open_claims_are_per_record() {
        let fixture = Fixture::new();
        fixture.create("worker-1", Some("record-1"), "one");
        fixture.create("worker-2", Some("record-2"), "two");
        assert_eq!(
            fixture
                .landing
                .open_claims_for_record(&fixture.repo, "record-1")
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn arc_31_open_claim_lookup_needs_no_git() {
        let fixture = Fixture::new();
        fixture.create("worker-1", Some("record-1"), "one");
        let landing = Landing::new(
            fixture._temp.path().join("git-does-not-exist"),
            fixture.state.clone(),
        );
        assert!(landing.record_has_open_claims("record-1").unwrap());
        assert!(!landing.record_has_open_claims("record-2").unwrap());

        let no_registry = Landing::new(
            fixture._temp.path().join("git-does-not-exist"),
            fixture._temp.path().join("state-does-not-exist"),
        );
        assert!(!no_registry.record_has_open_claims("record-1").unwrap());

        let invalid_state = fixture._temp.path().join("invalid-state");
        std::fs::create_dir_all(invalid_state.join("worktrees")).unwrap();
        std::fs::write(invalid_state.join("worktrees/broken.json"), b"not json").unwrap();
        let invalid = Landing::new(
            fixture._temp.path().join("git-does-not-exist"),
            invalid_state,
        );
        assert!(invalid.record_has_open_claims("record-1").is_err());
    }

    #[test]
    fn arc_31_mark_unlanded_keeps_branch_and_worktree() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", Some("record-1"), "one");
        let updated = fixture
            .landing
            .mark_unlanded(&fixture.repo, &claim.id, "operator decision")
            .unwrap();
        assert_eq!(updated.state, ClaimState::Unlanded);
        assert_eq!(updated.reason.as_deref(), Some("operator decision"));
        assert!(claim.path.is_dir());
        assert!(fixture
            .landing
            .ref_exists(&fixture.repo, &format!("refs/heads/{}", claim.branch))
            .unwrap());
    }

    #[test]
    fn arc_31_unregistered_lists_raw_worktree_with_commits() {
        let fixture = Fixture::new();
        let path = fixture.repo.join(".worktrees/raw");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "-b",
                "raw",
                path.to_str().unwrap(),
                "main",
            ],
        );
        fixture.commit_file(&path, "raw.txt", "raw\n", "raw");
        let found = fixture.landing.unregistered(&fixture.repo).unwrap();
        assert_eq!(found.entries.len(), 1);
        assert!(found.skipped.is_empty());
        assert_eq!(found.entries[0].path, path.canonicalize().unwrap());
        assert_eq!(found.entries[0].branch.as_deref(), Some("raw"));
        assert_eq!(found.entries[0].ahead, 1);
    }

    #[test]
    fn arc_31_unregistered_skips_a_deleted_folder_and_names_it() {
        let fixture = Fixture::new();
        let gone = fixture.repo.join(".worktrees/gone");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "-b",
                "gone",
                gone.to_str().unwrap(),
                "main",
            ],
        );
        let gone_path = gone.canonicalize().unwrap();
        let kept = fixture.repo.join(".worktrees/kept");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "-b",
                "kept",
                kept.to_str().unwrap(),
                "main",
            ],
        );
        fixture.commit_file(&kept, "kept.txt", "kept\n", "kept");
        std::fs::remove_dir_all(&gone).unwrap();

        let found = fixture.landing.unregistered(&fixture.repo).unwrap();
        assert_eq!(
            found.entries.len(),
            1,
            "the readable worktree is still read"
        );
        assert_eq!(found.entries[0].path, kept.canonicalize().unwrap());
        assert_eq!(found.skipped.len(), 1, "the deleted one is named");
        assert_eq!(found.skipped[0].path, gone_path);
        assert!(
            matches!(found.skipped[0].reason, "prunable" | "folder missing"),
            "reason: {}",
            found.skipped[0].reason
        );
    }

    #[test]
    fn arc_31_unregistered_ignores_worktrees_outside_the_worktrees_folder() {
        let fixture = Fixture::new();
        let operator = fixture._temp.path().join("operator-checkout");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "-b",
                "operator",
                operator.to_str().unwrap(),
                "main",
            ],
        );
        fixture.commit_file(&operator, "operator.txt", "operator\n", "operator");
        std::fs::write(operator.join("operator.txt"), "dirty\n").unwrap();
        let found = fixture.landing.unregistered(&fixture.repo).unwrap();
        assert!(found.is_empty(), "entries: {:?}", found.entries);
        assert!(found.skipped.is_empty(), "skipped: {:?}", found.skipped);
    }

    #[test]
    fn unregistered_lists_a_worktree_in_the_root_of_a_pane() {
        let fixture = Fixture::new();
        let path = fixture._temp.path().join("horch-worktrees/0a1b2c3d/raw");
        let text = path.to_str().unwrap();
        fixture.git(
            &fixture.repo,
            &["worktree", "add", "-b", "raw", text, "main"],
        );
        fixture.commit_file(&path, "raw.txt", "raw\n", "raw");
        let found = fixture.landing.unregistered(&fixture.repo).unwrap();
        assert_eq!(found.entries.len(), 1);
        assert_eq!(found.entries[0].path, path.canonicalize().unwrap());

        let recorded = configured_landing(&fixture.state, &fixture.config)
            .with_recorded_worktrees(vec![path.canonicalize().unwrap()]);
        assert!(recorded.unregistered(&fixture.repo).unwrap().is_empty());
    }

    #[test]
    fn arc_31_unregistered_skips_recorded_worktrees() {
        let fixture = Fixture::new();
        let path = fixture.repo.join(".worktrees/T1-ledger");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "-b",
                "ledger",
                path.to_str().unwrap(),
                "main",
            ],
        );
        fixture.commit_file(&path, "ledger.txt", "ledger\n", "ledger");
        let landing = configured_landing(&fixture.state, &fixture.config)
            .with_recorded_worktrees(vec![path.canonicalize().unwrap()]);
        assert!(landing.unregistered(&fixture.repo).unwrap().is_empty());
        assert_eq!(
            fixture
                .landing
                .unregistered(&fixture.repo)
                .unwrap()
                .entries
                .len(),
            1
        );
    }

    #[test]
    fn arc_31_unregistered_skips_underscore_dirs_and_clean_detached() {
        let fixture = Fixture::new();
        let skipped = fixture.repo.join(".worktrees/_scratch");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "-b",
                "scratch",
                skipped.to_str().unwrap(),
                "main",
            ],
        );
        fixture.commit_file(&skipped, "scratch.txt", "scratch\n", "scratch");
        let detached = fixture._temp.path().join("detached");
        fixture.git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "--detach",
                detached.to_str().unwrap(),
                "main",
            ],
        );
        assert!(fixture
            .landing
            .unregistered(&fixture.repo)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn status_reads_a_live_and_a_removed_worktree() {
        let fixture = Fixture::new();
        let mut claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        fs::write(claim.path.join("untracked.txt"), "new\n").unwrap();
        let live = fixture.landing.status(&claim).unwrap();
        assert_eq!(
            live,
            ClaimStatus {
                ahead: 1,
                dirty: 1,
                contained: false,
                exists: true
            }
        );

        let path = claim.path.to_str().unwrap().to_owned();
        fixture.git(&fixture.repo, &["worktree", "remove", "--force", &path]);
        let kept = fixture.landing.status(&claim).unwrap();
        assert_eq!(
            kept,
            ClaimStatus {
                ahead: 1,
                dirty: 0,
                contained: false,
                exists: false
            },
            "the branch outlives the folder"
        );

        fixture.git(&fixture.repo, &["branch", "-D", &claim.branch]);
        let gone = fixture.landing.status(&claim).unwrap();
        assert_eq!((gone.ahead, gone.contained, gone.exists), (0, false, false));
        claim.state = ClaimState::Landed;
        assert!(
            fixture.landing.status(&claim).unwrap().contained,
            "a landed claim without its branch counts as contained"
        );

        claim.path = PathBuf::from("w3-no-such-folder");
        let error = fixture.landing.status(&claim).unwrap_err();
        assert_eq!(
            error.to_string(),
            "claim path w3-no-such-folder has no repository parent"
        );
    }

    #[test]
    fn land_needs_exactly_one_open_claim_of_the_role() {
        let fixture = Fixture::new();
        let error = fixture
            .landing
            .land(&fixture.repo, "worker", None, None)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot select one open claim for role 'worker'; found 0: []"
        );
        fixture.create("worker", None, "one");
        fixture.create("worker", None, "two");
        fixture.create("other", None, "three");
        let error = fixture
            .landing
            .land(&fixture.repo, "worker", None, None)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot select one open claim for role 'worker'; found 2: [one, two]"
        );
        let error = fixture
            .landing
            .land(&fixture.repo, "worker", Some("nine"), None)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "cannot select one open claim for role 'worker'; found 0: [one, two]"
        );
    }

    #[test]
    fn create_refuses_an_existing_branch() {
        let fixture = Fixture::new();
        fixture.git(&fixture.repo, &["branch", "wt/worker-one"]);
        let error = fixture
            .landing
            .create(&fixture.repo, "worker", None, "one")
            .unwrap_err();
        let path = fixture
            .repo
            .canonicalize()
            .unwrap()
            .join(".worktrees/worker-one");
        assert_eq!(
            error.to_string(),
            format!(
                "worktree name 'one' already exists at {} or branch wt/worker-one exists",
                path.display()
            )
        );
        assert!(!path.exists());
    }

    #[test]
    fn land_refuses_a_missing_worktree_and_keeps_the_claim_open() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        let path = claim.path.to_str().unwrap().to_owned();
        fixture.git(&fixture.repo, &["worktree", "remove", "--force", &path]);
        let error = fixture
            .landing
            .land(&fixture.repo, "worker", Some("one"), None)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(&format!("worktree {path} does not exist\nKept branch")),
            "{error}"
        );
        assert_eq!(
            fixture.landing.claims(&fixture.repo).unwrap()[0].state,
            ClaimState::Open
        );
    }

    #[test]
    fn record_has_open_claims_reads_every_registry_and_skips_other_files() {
        let fixture = Fixture::new();
        fixture.create("worker", Some("record-1"), "one");
        let registries = fixture.state.join("worktrees");
        fs::write(registries.join("notes.txt"), b"not json").unwrap();
        assert!(fixture.landing.record_has_open_claims("record-1").unwrap());
        fs::write(registries.join("broken.json"), b"not json").unwrap();
        assert!(
            fixture.landing.record_has_open_claims("record-1").is_err(),
            "a broken registry fails the read even after a match"
        );
    }

    fn land_leftover(fixture: &Fixture, record: Option<&str>, name: &str) -> Claim {
        let claim = fixture.create("worker", record, name);
        fixture.commit_file(&claim.path, &format!("{name}.txt"), "landed\n", "landed");
        fixture.git(
            &fixture.repo,
            &["worktree", "lock", claim.path.to_str().unwrap()],
        );
        let landed = fixture
            .landing
            .land(&fixture.repo, "worker", Some(name), None)
            .unwrap();
        assert!(landed.cleanup_note.is_some());
        claim
    }

    fn reconciled(fixture: &Fixture, claim: &Claim) -> Claim {
        fixture
            .landing
            .reconcile(&fixture.repo)
            .unwrap()
            .into_iter()
            .find(|found| found.id == claim.id)
            .unwrap()
    }

    fn last_event(claim: &Claim) -> (&str, &str) {
        let event = claim.events.last().expect("the claim has an event");
        (event.event.as_str(), event.text.as_str())
    }

    #[test]
    fn arc_31_land_cleanup_failure_after_fast_forward_is_a_note() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let expected = fixture.git(&claim.path, &["rev-parse", "HEAD"]);
        fixture.git(
            &fixture.repo,
            &["worktree", "lock", claim.path.to_str().unwrap()],
        );

        let landed = fixture
            .landing
            .land(&fixture.repo, "worker", Some("one"), None)
            .unwrap();

        assert_eq!(landed.commit, expected);
        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "main"]), expected);
        let note = landed.cleanup_note.expect("a cleanup note");
        assert!(
            note.contains("cleanup step worktree remove failed"),
            "{note}"
        );
        assert!(note.contains("worktree remove"), "{note}");
        assert!(!note.contains('\n'), "{note}");
        assert!(claim.path.is_dir());
        assert_eq!(
            fixture.landing.claims(&fixture.repo).unwrap()[0].state,
            ClaimState::Landed
        );
    }

    #[test]
    fn arc_31_land_with_clean_cleanup_has_no_note() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        let landed = fixture
            .landing
            .land(&fixture.repo, "worker", Some("one"), None)
            .unwrap();
        assert_eq!(landed.cleanup_note, None);
    }

    #[test]
    fn arc_31_landed_claim_with_dirty_leftover_worktree_reopens() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fs::write(claim.path.join("draft.txt"), "draft\n").unwrap();

        let reopened = reconciled(&fixture, &claim);
        assert_eq!(reopened.state, ClaimState::Open);
        assert_eq!(
            last_event(&reopened),
            (
                "reopened",
                "work after landing: 0 commits ahead, 1 uncommitted files"
            )
        );
        assert_eq!(
            fixture.landing.claims(&fixture.repo).unwrap()[0].state,
            ClaimState::Open,
            "the reopen is written to the registry"
        );
    }

    #[test]
    fn arc_31_landed_claim_with_unmerged_leftover_commit_reopens() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fixture.commit_file(&claim.path, "more.txt", "more\n", "more work");

        let reopened = reconciled(&fixture, &claim);
        assert_eq!(reopened.state, ClaimState::Open);
        assert_eq!(
            last_event(&reopened),
            (
                "reopened",
                "work after landing: 1 commits ahead, 0 uncommitted files"
            )
        );
    }

    #[test]
    fn arc_31_landed_claim_with_unmerged_detached_head_reopens() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fixture.git(&claim.path, &["switch", "--detach"]);
        fixture.commit_file(&claim.path, "detached.txt", "detached\n", "detached");

        let reopened = reconciled(&fixture, &claim);
        assert_eq!(reopened.state, ClaimState::Open);
        assert_eq!(
            last_event(&reopened).1,
            "work after landing: 1 commits ahead, 0 uncommitted files, worktree HEAD detached"
        );
    }

    #[test]
    fn arc_31_landed_claim_with_unmerged_other_branch_reopens() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fixture.git(&claim.path, &["switch", "-c", "other"]);
        fixture.commit_file(&claim.path, "other.txt", "other\n", "other");

        let reopened = reconciled(&fixture, &claim);
        assert_eq!(reopened.state, ClaimState::Open);
        assert_eq!(
            last_event(&reopened).1,
            "work after landing: 1 commits ahead, 0 uncommitted files, worktree HEAD on branch other"
        );
    }

    #[test]
    fn arc_31_landed_claim_with_clean_leftover_stays_landed() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        let landed = reconciled(&fixture, &claim);
        assert_eq!(landed.state, ClaimState::Landed);
        assert!(landed.events.is_empty());
    }

    #[test]
    fn arc_31_landed_claim_whose_worktree_is_gone_stays_landed() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        fixture
            .landing
            .land(&fixture.repo, "worker", Some("one"), None)
            .unwrap();
        assert!(!claim.path.exists());

        let landed = reconciled(&fixture, &claim);
        assert_eq!(landed.state, ClaimState::Landed);
        assert!(landed.events.is_empty());
    }

    #[test]
    fn arc_31_reopen_check_error_reopens_only_that_claim() {
        let fixture = Fixture::new();
        let broken = land_leftover(&fixture, None, "broken");
        let clean = land_leftover(&fixture, None, "clean");
        fs::write(broken.path.join(".git"), "not a gitdir\n").unwrap();

        let claims = fixture.landing.reconcile(&fixture.repo).unwrap();
        let broken = claims.iter().find(|c| c.id == broken.id).unwrap();
        let clean = claims.iter().find(|c| c.id == clean.id).unwrap();
        assert_eq!(broken.state, ClaimState::Open);
        let (event, text) = last_event(broken);
        assert_eq!(event, "reopened");
        assert!(text.starts_with("reopen check failed: "), "{text}");
        assert_eq!(clean.state, ClaimState::Landed);
    }

    #[test]
    fn arc_31_done_reconcile_reopens_a_landed_claim_of_the_record() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, Some("record-1"), "leftover");
        assert!(!fixture.landing.record_has_open_claims("record-1").unwrap());
        fs::write(claim.path.join("draft.txt"), "draft\n").unwrap();

        fixture
            .landing
            .reopen_landed_for_record("record-1")
            .unwrap();

        assert!(fixture.landing.record_has_open_claims("record-1").unwrap());
        assert!(!fixture.landing.record_has_open_claims("record-2").unwrap());
    }

    #[test]
    fn registry_file_is_named_after_the_digest_of_the_git_common_dir() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        let common = fixture.repo.canonicalize().unwrap().join(".git");
        let digest = <sha2::Sha256 as sha2::Digest>::digest(common.to_str().unwrap());
        let registry = fixture.state.join(format!("worktrees/{digest:x}.json"));
        assert!(registry.is_file(), "{}", registry.display());
        assert_eq!(fixture.landing.claims(&claim.path).unwrap(), vec![claim]);
    }

    #[test]
    fn create_names_the_role_when_its_name_is_taken() {
        let fixture = Fixture::new();
        fixture.create("worker", None, "one");
        let error = fixture
            .landing
            .create(&fixture.repo, "worker", None, "one")
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "worktree name 'one' already exists for role 'worker'"
        );
    }

    #[test]
    fn create_names_the_retry_command_when_git_fails() {
        let fixture = Fixture::new();
        fs::write(fixture.repo.join(".worktrees"), "a file\n").unwrap();
        let error = fixture
            .landing
            .create(&fixture.repo, "worker", None, "one")
            .unwrap_err();
        let top = fixture.repo.canonicalize().unwrap();
        let top = top.display();
        assert_eq!(
            error.to_string(),
            format!(
                "creating worktree {top}/.worktrees/worker-one. Git kept the base main unchanged; retry with: git -C {top} worktree add -b wt/worker-one {top}/.worktrees/worker-one main"
            )
        );
        assert!(fixture.landing.claims(&fixture.repo).unwrap().is_empty());
    }

    fn claim_with_a_quote_in_each_name(top: &Path) -> (Repo, Claim) {
        let repo = Repo {
            top: top.to_path_buf(),
            key: "key".into(),
        };
        let base = "$(b)`c`".to_string();
        let claim = Claim::open(top, "d'e\nf", "one", None, base, "0".into());
        (repo, claim)
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_to_land_by_hand_quote_the_value() {
        let (repo, claim) = claim_with_a_quote_in_each_name(Path::new("/a b"));
        let hint = hand_land_hint(&claim, &repo);
        let (path, branch) = ("'/a b/.worktrees/d'\\''e\nf-one'", "'wt/d'\\''e\nf-one'");
        let commands = format!(
            "git -C {path} status\ngit -C {path} rebase '$(b)`c`'\ngit -C '/a b' merge --ff-only {branch}\ngit -C '/a b' worktree remove {path}\ngit -C '/a b' branch -d {branch}"
        );
        assert!(hint.ends_with(&commands), "{hint}");
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_after_a_failed_step_quote_the_value() {
        let fixture = Fixture::new();
        let top = fixture.repo.join("a b");
        let (repo, claim) = claim_with_a_quote_in_each_name(&top);
        let top = top.display();
        let path = format!("'{top}/.worktrees/d'\\''e\nf-one'");

        let note = fixture.landing.clean_up(&repo, &claim, true).unwrap();
        for command in [
            "branch --set-upstream-to '$(b)`c`' 'wt/d'\\''e\nf-one'".to_string(),
            format!("worktree remove {path}"),
            "branch -d 'wt/d'\\''e\nf-one'".to_string(),
        ] {
            let line = format!("Run: git -C '{top}' {command}");
            assert!(note.contains(&line), "{line}\n{note}");
        }

        let error = fixture.landing.add_worktree(&repo, &claim).unwrap_err();
        let retry = format!("git -C '{top}' worktree add -b 'wt/d'\\''e\nf-one' {path} '$(b)`c`'");
        assert!(error.to_string().ends_with(&retry), "{error}");

        fs::write(&fixture.state, "a file\n").unwrap();
        let error = fixture.landing.register(&repo, Vec::new(), claim);
        let inspect = format!("git -C '{top}' worktree list");
        assert!(error.unwrap_err().to_string().ends_with(&inspect));
    }

    #[test]
    fn land_names_the_conflicting_files_of_a_failed_rebase() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "common.txt", "worker\n", "worker");
        fixture.commit_file(&fixture.repo, "common.txt", "base\n", "base");
        let error = fixture
            .landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "git rebase main failed: conflicting files: common.txt\nKept branch wt/worker-one"
            ),
            "{error}"
        );
    }

    #[test]
    fn reopened_claim_counts_the_commits_of_its_branch_and_of_head() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fixture.commit_file(&claim.path, "more.txt", "more\n", "more work");
        fixture.git(&claim.path, &["switch", "-c", "other", "main"]);
        fixture.commit_file(&claim.path, "other.txt", "other\n", "other");

        let reopened = reconciled(&fixture, &claim);
        assert_eq!(
            last_event(&reopened).1,
            "work after landing: 2 commits ahead, 0 uncommitted files, worktree HEAD on branch other"
        );
    }

    #[test]
    fn landed_claim_stays_landed_when_its_folder_is_no_worktree() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fs::remove_file(claim.path.join(".git")).unwrap();
        fs::write(claim.path.join("draft.txt"), "draft\n").unwrap();

        let landed = reconciled(&fixture, &claim);
        assert_eq!(landed.state, ClaimState::Landed);
        assert!(landed.events.is_empty());
    }

    #[test]
    fn a_claim_whose_folder_lost_its_git_file_leaves_the_main_checkout_alone() {
        let fixture = Fixture::new();
        let claim = fixture.create("worker", None, "one");
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        fixture.git(&fixture.repo, &["switch", "--quiet", "-c", "operator"]);
        fixture.commit_file(&fixture.repo, "operator.txt", "1\n", "operator");
        let base = ["update-ref", "refs/heads/main", &claim.branch];
        fixture.git(&fixture.repo, &base);
        let tip = fixture.git(&fixture.repo, &["rev-parse", "operator"]);
        fs::write(fixture.repo.join(".git/info/exclude"), ".worktrees/\n").unwrap();
        fs::remove_file(claim.path.join(".git")).unwrap();

        let landed = fixture
            .landing
            .land(&fixture.repo, "worker", Some("one"), None);

        assert_eq!(fixture.git(&fixture.repo, &["rev-parse", "operator"]), tip);
        let refused = landed.unwrap_err().to_string();
        assert!(refused.contains("has no .git file"), "{refused}");
        let status = fixture.landing.status(&claim).unwrap();
        assert_eq!((status.dirty, status.ahead), (0, 0));
    }

    #[test]
    fn landed_claim_reopens_with_the_git_error_when_its_base_is_gone() {
        let fixture = Fixture::new();
        let claim = land_leftover(&fixture, None, "leftover");
        fixture.git(&fixture.repo, &["switch", "-c", "parking"]);
        fixture.git(&fixture.repo, &["branch", "-D", "main"]);

        let reopened = reconciled(&fixture, &claim);
        assert_eq!(reopened.state, ClaimState::Open);
        let (_, text) = last_event(&reopened);
        assert!(
            text.starts_with("reopen check failed: git merge-base --is-ancestor failed: "),
            "{text}"
        );
    }

    #[test]
    fn unregistered_lists_a_detached_worktree_only_when_it_is_dirty() {
        let fixture = Fixture::new();
        let detached = |name: &str| {
            let path = fixture.repo.join(".worktrees").join(name);
            let text = path.to_str().unwrap();
            fixture.git(
                &fixture.repo,
                &["worktree", "add", "--detach", text, "main"],
            );
            fixture.commit_file(&path, "loose.txt", "loose\n", "loose");
            path.canonicalize().unwrap()
        };
        detached("clean");
        let dirty = detached("dirty");
        fs::write(dirty.join("draft.txt"), "draft\n").unwrap();

        let found = fixture.landing.unregistered(&fixture.repo).unwrap();
        assert_eq!(
            found.entries,
            vec![Unregistered {
                path: dirty,
                branch: None,
                ahead: 1,
                dirty: 1
            }]
        );
    }

    #[test]
    fn reopening_a_record_leaves_the_claims_of_other_records() {
        let fixture = Fixture::new();
        fixture
            .landing
            .reopen_landed_for_record("record-1")
            .expect("no registry folder is no error");
        let other = land_leftover(&fixture, Some("record-2"), "leftover");
        fs::write(other.path.join("draft.txt"), "draft\n").unwrap();
        let registries = fixture.state.join("worktrees");
        fs::write(registries.join("notes.txt"), b"not json").unwrap();

        fixture
            .landing
            .reopen_landed_for_record("record-1")
            .unwrap();
        assert_eq!(
            fixture.landing.claims(&fixture.repo).unwrap()[0].state,
            ClaimState::Landed
        );

        fs::write(registries.join("broken.json"), b"not json").unwrap();
        assert!(fixture
            .landing
            .reopen_landed_for_record("record-1")
            .is_err());
    }

    fn assert_lands_in(fixture: &Fixture, checkout: &Path) {
        let landing = &fixture.landing;
        let claim = landing.create(checkout, "worker", None, "one").unwrap();
        assert_eq!(claim.path, checkout.join(".worktrees/worker-one"));
        fixture.commit_file(&claim.path, "worker.txt", "work\n", "worker");
        landing
            .land(&claim.path, "worker", Some("one"), None)
            .unwrap();
        assert_eq!(
            fs::read_to_string(checkout.join("worker.txt")).unwrap(),
            "work\n"
        );
    }

    #[test]
    fn a_claim_of_a_submodule_lands_in_its_work_tree() {
        let fixture = Fixture::new();
        let outer = fixture.state.with_file_name("outer");
        fs::create_dir(&outer).unwrap();
        fixture.git(&outer, &["init"]);
        let from = fixture.repo.to_str().unwrap();
        let allow = "protocol.file.allow=always";
        fixture.git(&outer, &["-c", allow, "submodule", "add", from, "app"]);
        assert_lands_in(&fixture, &outer.canonicalize().unwrap().join("app"));
    }

    #[test]
    fn a_claim_with_a_separate_git_dir_lands_in_its_checkout() {
        let fixture = Fixture::new();
        let top = fixture.repo.parent().unwrap().canonicalize().unwrap();
        let store = format!("--separate-git-dir={}", top.join("store.git").display());
        fixture.git(&top, &["clone", &store, "repo", "separate"]);
        assert_lands_in(&fixture, &top.join("separate"));
    }
}
