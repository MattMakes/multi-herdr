use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};

use crate::digest::sha256_bytes;
use crate::fsx;
use crate::workspace::client::WorkspaceClient;
use crate::workspace::paneshell::PaneShell;

const LONGEST_TYPED_BYTES: usize = 1000;

const RUN_CHECKED_FILE: &str = r#"tools=/usr/bin:/bin:/sbin:$PATH; line=$(PATH=$tools; cat "$1"; rm -f "$1"); sum=$(PATH=$tools; printf %s "$line" | { sha256sum 2>/dev/null || shasum -a 256; }); case $sum in "$2 "*) eval "$line";; *) echo "horch: $1 is not the launch command that horch wrote, so nothing starts" >&2; exit 1;; esac"#;

pub fn run_in_new_pane(
    host: &dyn WorkspaceClient,
    pane: &str,
    registry: &Path,
    command: &str,
) -> Result<()> {
    let line = match PaneShell::host() {
        PaneShell::Posix => TypedLine::write(registry, command)?,
        PaneShell::PowerShell => TypedLine::whole(command),
    };
    host.pane_run(pane, &line.text)
        .inspect_err(|_| line.remove_file())
}

struct TypedLine {
    text: String,
    file: Option<PathBuf>,
}

impl TypedLine {
    fn whole(command: &str) -> TypedLine {
        TypedLine {
            text: command.to_string(),
            file: None,
        }
    }

    fn write(registry: &Path, command: &str) -> Result<TypedLine> {
        if command.len() <= LONGEST_TYPED_BYTES {
            return Ok(Self::whole(command));
        }
        let file = registry.join(format!(".launch-{}", crate::mint_uuid()));
        let text = line_that_runs(&file, command);
        ensure!(
            text.len() <= LONGEST_TYPED_BYTES,
            "the path {} is too long: a new pane keeps {LONGEST_TYPED_BYTES} bytes of a line, and \
             the line that reads this file has {}",
            file.display(),
            text.len()
        );
        fsx::ensure_private_dir(registry)?;
        fsx::write_atomic(&file, command.as_bytes(), fsx::PRIVATE_FILE)
            .with_context(|| format!("writing the launch command {}", file.display()))?;
        Ok(TypedLine {
            text,
            file: Some(file),
        })
    }

    fn remove_file(&self) {
        let Some(file) = &self.file else { return };
        if let Err(e) = std::fs::remove_file(file) {
            eprintln!("horch: removing {} failed: {e}", file.display());
        }
    }
}

fn line_that_runs(file: &Path, command: &str) -> String {
    let sum = sha256_bytes(command.as_bytes()).hex();
    let file = file.to_string_lossy();
    let args = ["-c", RUN_CHECKED_FILE, "horch", &file, &sum];
    let sh = Path::new("/bin/sh");
    if command.starts_with("exec ") {
        PaneShell::Posix.command_line(sh, &args)
    } else {
        PaneShell::Posix.command_line_keep_shell(sh, &[], &args)
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Output};

    use super::*;
    use crate::workspace::testing::FakeWorkspace;

    struct Pane {
        host: FakeWorkspace,
        id: String,
        root: tempfile::TempDir,
    }

    impl Pane {
        fn new() -> Pane {
            let host = FakeWorkspace::new();
            let id = host
                .workspace_create("w", None, false)
                .unwrap()
                .root_pane_id;
            let root = tempfile::tempdir().unwrap();
            Pane { host, id, root }
        }

        fn registry(&self) -> PathBuf {
            self.root.path().join("registry of l'été")
        }

        fn type_line(&self, command: &str) -> Result<String> {
            run_in_new_pane(&self.host, &self.id, &self.registry(), command)?;
            Ok(self.host.calls().last().unwrap().args[1].clone())
        }

        fn files(&self) -> Vec<PathBuf> {
            let entries = std::fs::read_dir(self.registry()).into_iter().flatten();
            entries.map(|entry| entry.unwrap().path()).collect()
        }
    }

    fn padded(command: &str, letter: &str, bytes: usize) -> String {
        let letters = (bytes - command.len() - ": ''; ".len()) / letter.len();
        format!("{command}: '{}'; ", letter.repeat(letters))
    }

    fn sh(line: &str) -> Output {
        Command::new("/bin/sh").args(["-c", line]).output().unwrap()
    }

    #[test]
    fn a_command_that_a_terminal_keeps_is_typed_as_it_is() {
        let pane = Pane::new();
        let command = padded("", "x", LONGEST_TYPED_BYTES);
        assert_eq!(command.len(), LONGEST_TYPED_BYTES);
        assert_eq!(pane.type_line(&command).unwrap(), command);
        assert_eq!(pane.files(), Vec::<PathBuf>::new());
    }

    #[test]
    fn the_limit_counts_bytes_and_not_characters() {
        let pane = Pane::new();
        let command = padded("", "é", LONGEST_TYPED_BYTES + 100);
        assert!(command.chars().count() < LONGEST_TYPED_BYTES);
        let typed = pane.type_line(&command).unwrap();
        assert!(typed.len() <= LONGEST_TYPED_BYTES, "{typed}");
        assert_eq!(pane.files().len(), 1);
    }

    #[test]
    fn a_long_command_waits_in_a_private_file_that_the_pane_deletes() {
        let pane = Pane::new();
        let typed = pane
            .type_line(&padded("printf '%s' \"it's $((40+2))\"; ", "é", 3000))
            .unwrap();
        let files = pane.files();
        assert_eq!(files.len(), 1);
        let mode = std::fs::metadata(&files[0]).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let out = sh(&typed);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "it's 42", "{out:?}");
        assert_eq!(pane.files(), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_long_command_replaces_the_shell_only_when_it_says_exec() {
        for (command, after) in [("exec /bin/echo ran ", "ran"), ("echo ran ", "ran\nstayed")] {
            let pane = Pane::new();
            let long = format!("{command}{}", " ".repeat(2000));
            let typed = pane.type_line(&long).unwrap();
            let out = sh(&format!("{typed}\necho stayed"));
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), after);
        }
    }

    #[test]
    fn a_file_with_another_command_starts_nothing() {
        let pane = Pane::new();
        let typed = pane.type_line(&padded("echo ran; ", "x", 2000)).unwrap();
        std::fs::write(&pane.files()[0], "echo changed").unwrap();
        let out = sh(&typed);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "");
        assert!(String::from_utf8_lossy(&out.stderr).contains("nothing starts"));
    }

    #[test]
    fn a_registry_path_that_is_too_long_is_refused_and_types_nothing() {
        let pane = Pane::new();
        let deep = pane.registry().join("d".repeat(LONGEST_TYPED_BYTES));
        let long = padded("", "x", 2000);
        let refused = run_in_new_pane(&pane.host, &pane.id, &deep, &long).unwrap_err();
        assert!(refused.to_string().contains("is too long"), "{refused:#}");
        assert!(!pane.host.calls().iter().any(|c| c.method == "pane_run"));
    }

    #[test]
    fn a_line_that_the_host_refuses_leaves_no_file() {
        let pane = Pane::new();
        pane.host.fail_next("pane_run", "pane closed");
        pane.type_line(&padded("", "x", 2000)).unwrap_err();
        assert_eq!(pane.files(), Vec::<PathBuf>::new());
    }
}
