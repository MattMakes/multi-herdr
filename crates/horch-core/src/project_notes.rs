use crate::taskledger::git::Git;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::digest::sha256_bytes;

pub const MAX_FACTS: usize = 100;
pub const MAX_FACT_BYTES: usize = 2048;
pub fn path(state_root: &Path, project: &Path) -> Result<PathBuf> {
    let root = identity(project)?;
    let key = sha256_bytes(root.to_string_lossy().as_bytes()).hex();
    Ok(state_root.join("facts").join(format!("{key}.txt")))
}
fn identity(project: &Path) -> Result<PathBuf> {
    let project = project
        .canonicalize()
        .context("resolving project for facts")?;
    for dir in project.ancestors() {
        let dotgit = dir.join(".git");
        if dotgit.is_dir() {
            return Ok(dir.to_owned());
        }
        if dotgit.is_file() {
            let text = std::fs::read_to_string(&dotgit)?;
            if let Some(gitdir) = text.trim().strip_prefix("gitdir: ") {
                let gitdir = dir.join(gitdir);
                if let Ok(common) = std::fs::read_to_string(gitdir.join("commondir")) {
                    let common = gitdir.join(common.trim()).canonicalize()?;
                    if common.file_name().is_some_and(|n| n == ".git") {
                        return Ok(common.parent().context("git common parent")?.to_owned());
                    }
                    return Ok(Git::new("git").main_root(dir).unwrap_or(common));
                }
                return Ok(dir.to_owned());
            }
        }
    }
    Ok(project)
}
pub fn read(state_root: &Path, project: &Path) -> Result<Vec<String>> {
    let path = path(state_root, project)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(s
            .lines()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}
pub fn record(state_root: &Path, project: &Path, fact: &str) -> Result<bool> {
    let fact = fact.trim();
    if fact.is_empty() || fact.contains(['\n', '\r']) || fact.len() > MAX_FACT_BYTES {
        bail!("a fact must be one nonempty line of at most {MAX_FACT_BYTES} bytes");
    }
    let file = path(state_root, project)?;
    let dir = file.parent().context("facts directory")?;
    std::fs::create_dir_all(dir)?;
    let key = file.file_stem().context("facts key")?.to_string_lossy();
    let _lock =
        crate::fsx::DirLock::acquire(dir, &key, Duration::from_secs(10), Duration::from_secs(60))?;
    let mut facts = read(state_root, project)?;
    if facts.iter().any(|f| f == fact) {
        return Ok(false);
    }
    facts.push(fact.to_owned());
    if facts.len() > MAX_FACTS {
        facts.drain(..facts.len() - MAX_FACTS);
    }
    crate::fsx::write_atomic(
        &file,
        format!("{}\n", facts.join("\n")).as_bytes(),
        crate::fsx::PRIVATE_FILE,
    )?;
    Ok(true)
}
pub fn display(state_root: &Path, project: &Path) -> Result<String> {
    let facts = read(state_root, project)?;
    Ok(if facts.is_empty() {
        "(No project facts recorded.)".into()
    } else {
        facts
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n")
    })
}
pub fn host_line(shell: Option<&str>) -> String {
    let tools = if cfg!(target_os = "macos") {
        "BSD tools; no GNU timeout; sed -i requires a backup suffix"
    } else if cfg!(target_os = "linux") {
        "GNU tools; check availability before using timeout or sed -i"
    } else {
        "host tools vary; check command support before use"
    };
    let zsh = if shell.is_some_and(|s| Path::new(s).file_name().is_some_and(|n| n == "zsh")) {
        r#"; zsh: quote a word that starts with "=" ; a glob with no match is an error (test with ls or use (N)); $var does not split (use an array or ${=var})"#
    } else {
        ""
    };
    format!(
        "{} / {}; {tools}{zsh}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}
#[cfg(test)]
mod tests {
    use super::*;

    const ZSH: &str = r#"zsh: quote a word that starts with "=" ; a glob with no match is an error (test with ls or use (N)); $var does not split (use an array or ${=var})"#;

    #[test]
    fn host_line_adds_the_zsh_facts_for_a_zsh_shell() {
        let line = host_line(Some("/bin/zsh"));
        assert_eq!(line, format!("{}; {ZSH}", host_line(None)));
    }

    #[test]
    fn host_line_has_no_zsh_facts_for_another_shell() {
        assert_eq!(host_line(Some("/bin/bash")), host_line(None));
        assert!(!host_line(None).contains("zsh"));
    }

    #[test]
    fn a_submodule_and_its_linked_worktree_share_their_facts() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let run = |args: &[&str]| {
            let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
            let args = [&identity, args].concat();
            Git::new("git").run(&top, &args).unwrap();
        };
        run(&["init", "-q", "source"]);
        run(&["-C", "source", "commit", "-q", "--allow-empty", "-m", "a"]);
        run(&["init", "-q", "outer"]);
        let source = top.join("source");
        let allow = "protocol.file.allow=always";
        let add = ["-C", "outer", "-c", allow, "submodule", "add", "-q"];
        run(&[&add[..], &[source.to_str().unwrap(), "app"]].concat());
        run(&["-C", "outer/app", "worktree", "add", "-q", "../../linked"]);

        let state = top.join("state");
        record(&state, &top.join("outer/app"), "a fact").unwrap();
        assert_eq!(read(&state, &top.join("linked")).unwrap(), ["a fact"]);
    }
}
