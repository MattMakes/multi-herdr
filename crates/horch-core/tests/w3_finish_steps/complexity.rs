use std::path::PathBuf;

use horch_core::taskledger::finish;
#[cfg(unix)]
use horch_core::taskledger::finish::CodexSandbox;
use horch_core::taskledger::model::StepName;

use super::{commit, git, note, step, verdict, World, RUN_BRANCH};

fn analyser(w: &mut World, body: &str) -> PathBuf {
    let cli = w.top().join("cli.js");
    std::fs::write(&cli, body).unwrap();
    w.tools.complexity_cli = Some(cli.clone());
    cli
}

#[test]
fn complexity_sweep_skips_files_the_analyser_cannot_read() {
    let mut w = World::new(&[StepName::ComplexitySweep], false);
    let (id, _) = w.task(None, "feature.rs");
    let r = w.finish(&id);
    assert!(r.complete);
    assert_eq!(step(&r, "complexity-sweep").status, "not_applicable");
    assert_eq!(
        note(&r, "complexity-sweep"),
        "no changed file is in a language that the analyser (TypeScript, JavaScript, Python), clippy (Rust) or gdcomplexity (GDScript) reads"
    );
    assert!(step(&r, "complexity-sweep").judged_rev.is_some());
}

#[test]
fn complexity_sweep_without_an_analyser_fails() {
    let mut w = World::new(&[StepName::ComplexitySweep], false);
    let (id, _) = w.task(None, "lib.ts");
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "complexity-sweep"), "no analyser");
    assert_eq!(
        note(&r, "complexity-sweep"),
        "the complexity analyser was not found. A release installs it next to horch: run horch self-update. For a source build, install the software plugin's complexity-sweep skill (and run npm install in its code/core and code/cli), or set HORCH_COMPLEXITY_CLI to its code/cli/dist/index.js"
    );
    assert_eq!(step(&r, "complexity-sweep").judged_rev, None);
}

#[test]
fn complexity_sweep_fails_when_the_analyser_prints_nothing() {
    let mut w = World::new(&[StepName::ComplexitySweep], false);
    analyser(&mut w, "echo boom >&2\n");
    let (id, _) = w.task(None, "lib.ts");
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "complexity-sweep"), "no output");
    assert_eq!(
        note(&r, "complexity-sweep"),
        "the analyser printed nothing: boom"
    );
    assert_eq!(
        step(&r, "complexity-sweep").evidence_path.as_deref(),
        Some(w.log(&id, "1-complexity.json").to_string_lossy().as_ref())
    );
    assert_eq!(step(&r, "complexity-sweep").judged_rev, None);
}

#[test]
fn complexity_sweep_passes_with_no_violation_and_names_the_files() {
    let mut w = World::new(&[StepName::ComplexitySweep], false);
    let args = w.top().join("args");
    analyser(
        &mut w,
        &format!(
            "printf '%s\\n' \"$@\" > {}\necho '{{\"files\":[],\"violations\":[]}}'\n",
            args.display()
        ),
    );
    let (id, path) = w.task(None, "lib.ts");
    commit(&path, "notes.txt", "x\n");
    commit(&path, "b.py", "x = 1\n");
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(verdict(&r, "complexity-sweep"), "0 violations");
    assert_eq!(note(&r, "complexity-sweep"), "2 files analysed");
    assert_eq!(
        std::fs::read_to_string(args).unwrap(),
        "--format\njson\n--threshold-action\nnone\nb.py\nlib.ts\n"
    );
    assert!(step(&r, "complexity-sweep").judged_rev.is_some());
}

#[test]
fn complexity_sweep_fails_on_a_violation_in_a_changed_function() {
    let mut w = World::new(&[StepName::ComplexitySweep], false);
    analyser(
        &mut w,
        r#"echo '{"files":[{"filePath":"lib.ts","functions":[{"line":1}]}],"violations":[{"functionName":"f","filePath":"lib.ts","line":1,"metric":"cyclomaticComplexity","value":12,"threshold":10}]}'
"#,
    );
    let (id, _) = w.task(None, "lib.ts");
    let r = w.finish(&id);
    let evidence = w.log(&id, "1-complexity.json");
    assert_eq!(verdict(&r, "complexity-sweep"), "1 violations");
    assert_eq!(
        note(&r, "complexity-sweep"),
        format!(
            "reduce the complexity of every function you changed, commit, then run finish again: lib.ts:1 f cyclomaticComplexity=12 (max 10). Run horch ledger complexity for the full list. Full analysis: {}",
            evidence.display()
        )
    );
    assert!(step(&r, "complexity-sweep").judged_rev.is_some());
}

const RUST_LIB: &str = "pub fn simple(x: u32) -> u32 {
    x + 1
}

pub fn tangled(v: &[u32]) -> u32 {
    let mut n = 0;
    for a in v {
        if *a > 1 {
            for b in v {
                if *b > *a && *a % 2 == 0 || *b == 3 {
                    n += 1;
                }
            }
        }
    }
    n
}
";

#[test]
fn trf_07_complexity_sweep_runs_clippy_on_a_changed_rust_function() {
    let mut w = World::new(&[StepName::ComplexitySweep], false);
    let files = [
        (
            "Cargo.toml",
            "[package]\nname = \"fx\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        ),
        ("clippy.toml", "cognitive-complexity-threshold = 2\n"),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", RUST_LIB),
    ];
    std::fs::create_dir_all(w.root.join("src")).unwrap();
    for (f, body) in files {
        std::fs::write(w.root.join(f), body).unwrap();
        git(&w.root, &["add", f]);
    }
    git(&w.root, &["commit", "--quiet", "-m", "crate"]);
    git(&w.root, &["branch", "-f", RUN_BRANCH, "main"]);
    let id = w.claimed("opus", |_| {});
    let wt = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    let path = PathBuf::from(&wt.path);
    commit(&path, "src/lib.rs", &RUST_LIB.replace("n += 1", "n += 2"));
    let r = w.finish(&id);
    assert_eq!(verdict(&r, "complexity-sweep"), "1 violations", "{r:?}");
    let n = note(&r, "complexity-sweep");
    assert!(
        n.contains("src/lib.rs:5 tangled cognitiveComplexity=5 (max 2)"),
        "{n}"
    );
}

#[cfg(unix)]
mod codex_worker {
    use super::*;

    const BUILD_NOTE: &str = "fn main() {
    let of = |key| std::env::var(key).unwrap_or_else(|_| \"none\".into());
    let place = format!(\"{} {}\", of(\"SWEEP_PLACE\"), of(\"CARGO_HOME\"));
    std::fs::write(\"build-place\", place).unwrap();
}
";

    const SANDBOX: &str = "while [ \"$1\" != -- ]; do
  if [ \"$1\" = -C ]; then cd \"$2\" || exit 1; fi
  shift
done
shift
exec env -i HOME=\"$HOME\" PATH=\"$PATH\" SWEEP_PLACE=sandbox \"$@\"";

    fn codex_pane(w: &mut World, script: &str) -> PathBuf {
        let bin = w.top().join("codex");
        std::fs::write(&bin, format!("#!/bin/sh\n{script}\n")).unwrap();
        let mut mode = std::fs::metadata(&bin).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut mode, 0o755);
        std::fs::set_permissions(&bin, mode).unwrap();
        let state_root = w.top().join("state");
        let cargo_home = state_root.join("cargo");
        std::fs::create_dir_all(&cargo_home).unwrap();
        w.tools.codex = CodexSandbox {
            bin,
            state_root,
            personas: vec!["opus".into()],
            pane: None,
        };
        cargo_home
    }

    fn crate_with_a_build_script(w: &mut World) -> (String, PathBuf) {
        let manifest =
            "[package]\nname = \"fx\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n";
        std::fs::create_dir_all(w.root.join("native/src")).unwrap();
        for (f, body) in [
            ("native/Cargo.toml", manifest),
            ("native/.gitignore", "target\nCargo.lock\nbuild-place\n"),
            ("native/src/lib.rs", "pub fn one() -> u32 {\n    1\n}\n"),
            ("native/build.rs", BUILD_NOTE),
        ] {
            std::fs::write(w.root.join(f), body).unwrap();
            git(&w.root, &["add", f]);
        }
        git(&w.root, &["commit", "--quiet", "-m", "crate"]);
        git(&w.root, &["branch", "-f", RUN_BRANCH, "main"]);
        let id = w.claimed("opus", |_| {});
        let wt = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
        let path = PathBuf::from(&wt.path);
        commit(
            &path,
            "native/src/lib.rs",
            "pub fn one() -> u32 {\n    2\n}\n",
        );
        (id, path)
    }

    #[test]
    fn the_sweep_of_a_codex_worker_runs_in_the_sandbox_of_its_pane() {
        let mut w = World::new(&[StepName::ComplexitySweep], false);
        let cargo_home = codex_pane(&mut w, SANDBOX);
        let (id, path) = crate_with_a_build_script(&mut w);
        let r = w.finish(&id);
        assert_eq!(verdict(&r, "complexity-sweep"), "0 violations", "{r:?}");
        let place = std::fs::read_to_string(path.join("native/build-place")).unwrap();
        assert_eq!(place, format!("sandbox {}", cargo_home.display()));
    }

    #[test]
    fn a_sweep_that_the_sandbox_stops_fails_with_the_reason() {
        let mut w = World::new(&[StepName::ComplexitySweep], false);
        codex_pane(&mut w, "echo 'the sandbox stopped it' >&2\nexit 71");
        let (id, _) = crate_with_a_build_script(&mut w);
        let r = w.finish(&id);
        assert!(!r.complete, "{r:?}");
        let said = note(&r, "complexity-sweep");
        assert!(said.contains("the sandbox stopped it"), "{said}");
        assert!(said.contains("in the codex sandbox"), "{said}");
    }
}
