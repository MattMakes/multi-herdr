use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const RUST: &str =
    "cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings";
const GODOT: &str =
    r#"bash "$(horch skills path godot-build-verify --script scripts/godot-check.sh)""#;
const FAKE_GODOT: &str = "#!/bin/sh\necho \"ARGS $*\"\nexit 0\n";

struct World {
    tmp: tempfile::TempDir,
}

impl World {
    fn new(files: &[&str]) -> World {
        let w = World {
            tmp: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(w.proj()).unwrap();
        for file in files {
            let path = w.proj().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "config_version=5\n").unwrap();
        }
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["commit", "-q", "--allow-empty", "-m", "init"],
        ] {
            let o = w.output(Command::new("git").args(args));
            assert!(o.status.success(), "git {args:?}: {}", text(&o));
        }
        w
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn output(&self, cmd: &mut Command) -> Output {
        let root = self.tmp.path();
        let bin = Path::new(env!("CARGO_BIN_EXE_horch")).parent().unwrap();
        cmd.current_dir(self.proj())
            .env_clear()
            .env("PATH", format!("{}:{PATH}", bin.display()))
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj())
            .env("HORCH_NO_WATCHDOG", "1")
            .env("GODOT_PATH", root.join("fake-godot"))
            .env("GIT_AUTHOR_NAME", "n")
            .env("GIT_AUTHOR_EMAIL", "a@b")
            .env("GIT_COMMITTER_NAME", "n")
            .env("GIT_COMMITTER_EMAIL", "a@b")
            .output()
            .unwrap()
    }

    fn horch(&self, args: &[&str]) -> (bool, String) {
        let o = self.output(Command::new(env!("CARGO_BIN_EXE_horch")).args(args));
        (o.status.success(), text(&o))
    }

    fn new_run(&self, args: &[&str]) -> String {
        let (ok, out) = self.horch(&[&["ledger", "run", "new", "r1"], args].concat());
        assert!(ok, "{out}");
        out
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn suggestion(out: &str) -> &str {
    let start = out.find("--check '").expect(out) + "--check '".len();
    let end = out[start..].find('\'').expect(out);
    &out[start..start + end]
}

#[test]
fn grs_14_run_new_without_a_check_prints_the_stack_check() {
    for (file, want) in [("Cargo.toml", RUST), ("project.godot", GODOT)] {
        let w = World::new(&[file]);
        let out = w.new_run(&[]);
        assert!(out.contains("NOTE: run r1 has no check. "), "{out}");
        assert_eq!(suggestion(&out), want, "{out}");
    }
}

#[test]
fn grs_14_run_new_prints_no_stack_check_with_a_check_or_with_no_known_stack() {
    for (file, args) in [
        ("Cargo.toml", &["--check", "true"][..]),
        ("README.md", &[][..]),
    ] {
        let out = World::new(&[file]).new_run(args);
        assert!(!out.contains("stack check"), "{file}: {out}");
    }
}

#[test]
fn grs_14_run_gate_without_a_check_names_the_stack_check() {
    let w = World::new(&["Cargo.toml"]);
    w.new_run(&[]);
    let (ok, out) = w.horch(&["ledger", "run", "gate", "--run", "r1"]);
    assert!(!ok, "{out}");
    assert!(out.contains("run r1 has no check."), "{out}");
    assert_eq!(
        suggestion(out.split("The stack check for").nth(1).expect(&out)),
        RUST,
        "{out}"
    );
}

#[cfg(unix)]
#[test]
fn grs_14_the_printed_godot_check_runs_in_a_game_project() {
    use std::os::unix::fs::PermissionsExt;
    for file in ["project.godot", "godot/project.godot"] {
        let w = World::new(&[file]);
        let engine = w.tmp.path().join("fake-godot");
        std::fs::write(&engine, FAKE_GODOT).unwrap();
        std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = w.new_run(&[]);
        let o = w.output(Command::new("sh").arg("-c").arg(suggestion(&out)));
        let ran = text(&o);
        assert!(o.status.success(), "{file}: {ran}");
        assert!(ran.contains("--import"), "{file}: {ran}");
        assert!(ran.contains("godot-check: ok"), "{file}: {ran}");
    }
}
