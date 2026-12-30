use crate::common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;
use std::time::Instant;

use common::*;

thread_local! {
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
    static LIVE: Cell<i64> = const { Cell::new(0) };
    static PEAK: Cell<i64> = const { Cell::new(0) };
}

fn peak_reset() -> i64 {
    let live = LIVE.with(Cell::get);
    PEAK.with(|p| p.set(live));
    live
}

struct Counting;

// SAFETY: every method forwards to the `System` allocator with the caller's arguments,
// so `GlobalAlloc`'s contract holds; the counters use `try_with` and never allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCS.try_with(|n| n.set(n.get() + 1));
        if let Ok(live) = LIVE.try_with(|n| {
            n.set(n.get() + layout.size() as i64);
            n.get()
        }) {
            let _ = PEAK.try_with(|p| p.set(p.get().max(live)));
        }
        // SAFETY: `layout` comes from the caller of `alloc`, whose contract `System` upholds.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = LIVE.try_with(|n| n.set(n.get() - layout.size() as i64));
        // SAFETY: `ptr` and `layout` come from the caller, who got `ptr` from `alloc` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

#[test]
fn nfr_03_repo_roster_check_passes() {
    let dir = repo().join("teammates");
    let roster =
        horch_core::roster::Roster::load_layered(None, None, Some(&dir.to_string_lossy())).unwrap();
    let problems = roster.check();
    assert!(problems.is_empty(), "{problems:#?}");
}

fn deps(manifest: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(manifest).unwrap();
    let mut out = Vec::new();
    let mut in_deps = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_deps = line.ends_with("dependencies]")
                && !line.contains("dev-dependencies")
                && !line.contains("build-dependencies");
            continue;
        }
        if in_deps && !line.is_empty() && !line.starts_with('#') {
            if let Some((name, _)) = line.split_once('=') {
                out.push(name.trim().trim_end_matches(".workspace").to_string());
            }
        }
    }
    out
}

#[test]
fn nfr_05_no_new_runtime_crates() {
    let allowed_core = [
        "anyhow",
        "serde",
        "serde_json",
        "serde-saphyr",
        "libc",
        "sha2",
        "horch-marketplace",
        "rusqlite",
        "windows-sys",
    ];
    for d in deps(&repo().join("crates/horch-core/Cargo.toml")) {
        assert!(
            allowed_core.contains(&d.as_str()),
            "horch-core gained '{d}'"
        );
    }
    let allowed = [
        "horch-core",
        "anyhow",
        "clap",
        "serde",
        "serde_json",
        "tempfile",
        "libc",
        "sha2",
        "flate2",
        "rusqlite",
    ];
    for d in deps(&repo().join("crates/horch/Cargo.toml")) {
        assert!(allowed.contains(&d.as_str()), "horch gained '{d}'");
    }
}

fn all_deps(manifest: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(manifest).unwrap();
    let mut out = Vec::new();
    let mut in_deps = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_deps = line.trim_end_matches(']').ends_with("dependencies");
            continue;
        }
        if in_deps && !line.is_empty() && !line.starts_with('#') {
            if let Some((name, _)) = line.split_once('=') {
                out.push(name.trim().trim_end_matches(".workspace").to_string());
            }
        }
    }
    out
}

fn workspace_manifests() -> Vec<(String, std::path::PathBuf)> {
    let mut out = vec![(String::new(), repo().join("Cargo.toml"))];
    for entry in std::fs::read_dir(repo().join("crates")).unwrap().flatten() {
        let manifest = entry.path().join("Cargo.toml");
        if manifest.is_file() {
            out.push((entry.file_name().to_string_lossy().into_owned(), manifest));
        }
    }
    out
}

fn assert_no_workspace_dep(banned: &[&str], exempt: &[&str], why: &str) {
    for (krate, manifest) in workspace_manifests() {
        if exempt.contains(&krate.as_str()) {
            continue;
        }
        for d in all_deps(&manifest) {
            assert!(
                !banned.contains(&d.as_str()),
                "{why}: {} names '{d}'",
                manifest.display()
            );
        }
    }
}

#[test]
fn nfr_06_dependency_allowlist() {
    let manifest = repo().join("crates/horch-marketplace/Cargo.toml");
    if manifest.is_file() {
        let allowed = ["anyhow", "serde", "serde_json", "serde-saphyr", "sha2"];
        for d in deps(&manifest) {
            assert!(
                allowed.contains(&d.as_str()),
                "horch-marketplace gained '{d}'"
            );
        }
    }
    assert_no_workspace_dep(
        &["reqwest", "ureq", "hyper", "isahc", "attohttpc", "curl"],
        &[],
        "NFR-06: no HTTP crate",
    );
}

#[test]
fn nfr_05_check_deps_fails_on_a_package_no_release_target_builds() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("Cargo.lock");
    let lock = std::fs::read_to_string(repo().join("Cargo.lock")).unwrap();
    let extra = "\n[[package]]\nname = \"phantom\"\nversion = \"1.0.0\"\n";
    std::fs::write(&copy, lock + extra).unwrap();
    let out = std::process::Command::new(repo().join("scripts/check-deps.sh"))
        .env("HORCH_CARGO_LOCK", &copy)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "lock: Cargo.lock holds 'phantom 1.0.0', which no release target builds\n"
    );
}

#[test]
fn nfr_05_check_deps_reads_the_allowlists_of_this_file() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("nfr.rs");
    let text = std::fs::read_to_string(repo().join("crates/horch-core/tests/nfr.rs")).unwrap();
    std::fs::write(&copy, text.replacen("\"rusqlite\",", "", 1)).unwrap();
    let out = std::process::Command::new(repo().join("scripts/check-deps.sh"))
        .env("HORCH_NFR_RS", &copy)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{stdout}");
    assert!(
        stdout.contains("horch-core depends on 'rusqlite'"),
        "{stdout}"
    );
}

#[test]
fn nfr_02_live_perf_runs_on_a_head_snapshot() {
    let script = std::fs::read_to_string(repo().join("scripts/live/telemetry.sh")).unwrap();
    let l10 = &script[script.find("need just L10").unwrap()..];
    assert!(
        l10.contains("archive HEAD | tar -x"),
        "L10 must build a snapshot of HEAD"
    );
    assert!(
        !l10.contains("sleep"),
        "L10 must not wait for the shared tree"
    );
    assert!(
        !l10.contains("skip \"L10 perf"),
        "L10 must fail, not skip, when HEAD does not compile"
    );
}

#[test]
fn nfr_09_no_async_runtime_deps() {
    assert_no_workspace_dep(
        &["tokio", "async-std", "smol", "futures", "sqlx", "diesel"],
        &[],
        "NFR-09: sync only",
    );
}

#[test]
fn nfr_11_no_proptest() {
    assert_no_workspace_dep(&["proptest", "quickcheck"], &[], "NFR-11: in-repo PRNG");
}

#[test]
fn nfr_08_phase_gate_runs_every_check() {
    let gate = std::fs::read_to_string(repo().join("scripts/phase-gate.sh")).unwrap();
    let mut from = 0;
    for check in [
        "step no_spec_todo",
        "step comment_ban",
        "step dead_code",
        "cargo fmt --all --check",
        "cargo build --workspace --all-targets",
        "cargo build --workspace --bins",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "RUSTDOCFLAGS=\"-D warnings\" cargo doc --no-deps --workspace",
        "cargo test --workspace",
        "HORCH_TEAMMATES_DIR=teammates",
        "teammates --check",
        "scripts/check-req-coverage.sh",
        "scripts/check-deps.sh",
        "scripts/verify-telemetry-e2e.sh",
        "step scripts/script-tests.sh",
        "step godot_skills",
        "GATE GREEN",
    ] {
        let at = gate[from..]
            .find(check)
            .unwrap_or_else(|| panic!("phase-gate.sh lacks '{check}' (in order)"));
        from += at + check.len();
    }
    assert!(gate.contains("set -euo pipefail"));
}

fn python_without_packages(dir: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let fake = dir.join("python");
    std::fs::write(&fake, "#!/bin/sh\nexec python3 -S \"$@\"\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    fake
}

fn hark_deps_step(python: &Path, ci: bool) -> (bool, String) {
    let mut cmd = std::process::Command::new(repo().join("scripts/script-tests.sh"));
    cmd.arg("hark-deps")
        .env("HARK_PYTHON", python)
        .env_remove("CI");
    if ci {
        cmd.env("CI", "true");
    }
    let out = cmd.output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[cfg(unix)]
#[test]
fn script_tests_hark_step_names_a_missing_pytest_and_fails_outside_ci() {
    let dir = tempfile::tempdir().unwrap();
    let fake = python_without_packages(dir.path());
    let (ok, out) = hark_deps_step(&fake, false);
    assert!(!ok, "the hark step passed without pytest: {out}");
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(out.starts_with("hark-deps-missing: "), "{out}");
    assert!(out.contains("pytest-xdist in "), "{out}");
    assert!(
        out.contains(". Fix: ")
            && out.contains(" -m pip install ")
            && out.contains(" 'pytest>=9.0.3' "),
        "{out}"
    );
}

#[cfg(unix)]
#[test]
fn script_tests_hark_step_skips_a_missing_pytest_in_ci() {
    let dir = tempfile::tempdir().unwrap();
    let fake = python_without_packages(dir.path());
    let (ok, out) = hark_deps_step(&fake, true);
    assert!(ok, "the hark step failed in CI: {out}");
    assert!(out.starts_with("skipped: hark-deps-missing: "), "{out}");
}

#[cfg(unix)]
struct SuiteRepo(tempfile::TempDir);

#[cfg(unix)]
impl SuiteRepo {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let me = SuiteRepo(tempfile::tempdir().unwrap());
        let script = std::fs::read(repo().join("scripts/script-tests.sh")).unwrap();
        for (name, body) in [
            ("scripts/script-tests.sh", script.as_slice()),
            ("bin/python3", b"#!/bin/sh\necho \"RAN $*\"\n"),
            ("bin/node", b"#!/bin/sh\necho \"RAN $*\"\n"),
        ] {
            me.write(name, body);
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(me.0.path().join(name), mode).unwrap();
        }
        me.write("tests/skills/ddd/a.test.mjs", b"");
        me.git(&["init", "--quiet", "--initial-branch=main"]);
        me.commit();
        me
    }

    fn write(&self, name: &str, body: &[u8]) {
        let path = self.0.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn command(&self, program: &str) -> std::process::Command {
        let mut cmd = std::process::Command::new(program);
        horch_marketplace::git::scrub_repo_env(&mut cmd);
        cmd.current_dir(self.0.path())
            .env("GIT_CONFIG_GLOBAL", self.0.path().join(".gitconfig"))
            .env_remove("SCRIPT_TESTS_BASE");
        cmd
    }

    fn git(&self, args: &[&str]) {
        let id = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
        let status = self.command("git").args(id).args(args).status().unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&["commit", "--quiet", "-m", "c"]);
    }

    fn suites(&self, suite: &str, base: Option<&str>) -> String {
        let path = std::env::var("PATH").unwrap();
        let mut cmd = self.command("scripts/script-tests.sh");
        cmd.arg(suite).env(
            "PATH",
            format!("{}:{path}", self.0.path().join("bin").display()),
        );
        if let Some(base) = base {
            cmd.env("SCRIPT_TESTS_BASE", base);
        }
        let out = cmd.output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{text}");
        text.lines()
            .filter(|l| l.starts_with("RAN "))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(unix)]
const SLOW_SUITES: [&str; 4] = [
    "--start scripts/skill-intake/tests",
    "--start tests/skills/app-recreate",
    "-s scripts/godot/tests",
    "--test tests/skills/ddd/a.test.mjs",
];

#[cfg(unix)]
#[test]
fn script_tests_run_a_slow_suite_only_when_its_files_change() {
    for (changed, expected) in [
        ("README.md", [false, false, false, false]),
        ("skills/skill-intake/SKILL.md", [true, true, false, false]),
        ("skills/app-recreate/SKILL.md", [false, true, false, false]),
        ("teammates/x.md", [true, false, true, false]),
        ("skills/godot-ui/SKILL.md", [false, false, true, false]),
        ("skills/ddd-code/SKILL.md", [false, false, false, true]),
    ] {
        let repo = SuiteRepo::new();
        repo.write(changed, b"new");
        let uncommitted = repo.suites("all", None);
        repo.commit();
        let committed = repo.suites("all", Some("HEAD^1"));
        for ran in [uncommitted, committed] {
            assert_eq!(
                SLOW_SUITES.map(|s| ran.contains(s)),
                expected,
                "{changed}: {ran}"
            );
            assert!(ran.contains("-s scripts/comments/tests"), "{ran}");
        }
    }
}

#[cfg(unix)]
#[test]
fn script_tests_run_every_slow_suite_when_the_runner_changes_or_no_base_is_known() {
    let repo = SuiteRepo::new();
    let ran = |base| {
        let suites = ["skill-intake", "app-recreate"];
        suites.map(|s| !repo.suites(s, base).is_empty())
    };
    assert_eq!(ran(None), [false, false]);
    assert_eq!(ran(Some("no-such-commit")), [true, true]);
    repo.git(&["branch", "--move", "topic"]);
    assert_eq!(ran(None), [true, true]);
    let script = repo.0.path().join("scripts/script-tests.sh");
    let text = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, text + "\n").unwrap();
    assert_eq!(ran(Some("HEAD")), [true, true]);
}

#[cfg(unix)]
fn repo_with_skill_suites() -> SuiteRepo {
    let repo = SuiteRepo::new();
    for name in [
        "skills/plain/SKILL.md",
        "tests/skills/plain/test_a.py",
        "tests/skills/plain/fixtures/repo/test_sample.py",
        "tests/skills/lanes/depth/test_b.py",
    ] {
        repo.write(name, b"");
    }
    repo.write("tests/skills/plain/reads.txt", b"docs/plain.md\n");
    repo.commit();
    repo
}

#[cfg(unix)]
#[test]
fn script_tests_find_each_python_suite_of_tests_skills_and_limit_its_jobs() {
    let repo = repo_with_skill_suites();
    repo.write("skills/plain/SKILL.md", b"new");
    let ran = repo.suites("other", None);
    let found: Vec<&str> = ran
        .lines()
        .filter_map(|l| l.split_once("--start tests/skills/"))
        .map(|(_, suite)| suite)
        .collect();
    let names: Vec<&str> = found.iter().map(|s| s.split(' ').next().unwrap()).collect();
    assert_eq!(names, ["lanes/depth", "plain"], "{ran}");
    assert!(found.iter().all(|s| s.contains(" --jobs ")), "{ran}");
}

#[cfg(unix)]
#[test]
fn script_tests_run_a_found_suite_only_when_its_files_change_or_no_skill_has_its_name() {
    for (changed, plain) in [
        ("README.md", false),
        ("skills/plain/SKILL.md", true),
        ("tests/skills/plain/test_a.py", true),
        ("docs/plain.md", true),
        ("scripts/skill-intake/run_recreate_tests.py", true),
    ] {
        let repo = repo_with_skill_suites();
        repo.write(changed, b"new");
        let ran = repo.suites("other", None);
        assert_eq!(
            ran.contains("--start tests/skills/plain "),
            plain,
            "{changed}: {ran}"
        );
        assert!(ran.contains("--start tests/skills/lanes/depth "), "{ran}");
    }
}

fn marker_scan(files: &[(&str, &str)]) -> Option<(bool, String)> {
    let found = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|d| d.join("git"))
            .find(|p| p.is_absolute() && p.is_file())
    });
    if found.is_none() {
        assert!(
            std::env::var_os("HORCH_REQUIRE_GIT").is_none_or(|v| v != "1"),
            "HORCH_REQUIRE_GIT=1 is set but git is not on PATH"
        );
        return None;
    }
    let gate = std::fs::read_to_string(repo().join("scripts/phase-gate.sh")).unwrap();
    let start = gate
        .find("no_spec_todo() {")
        .expect("no_spec_todo in phase-gate.sh");
    let end = start + gate[start..].find("\n}\n").unwrap() + 3;
    let tmp = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = tmp.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let git = |args: &[&str]| {
        let mut cmd = std::process::Command::new("git");
        horch_marketplace::git::scrub_repo_env(&mut cmd);
        let st = cmd
            .args(args)
            .current_dir(tmp.path())
            .env("GIT_CONFIG_GLOBAL", tmp.path().join(".gitconfig"))
            .status()
            .unwrap();
        assert!(st.success(), "git {args:?}");
    };
    git(&["init", "--quiet"]);
    git(&["add", "."]);
    let mut cmd = std::process::Command::new("bash");
    horch_marketplace::git::scrub_repo_env(&mut cmd);
    let out = cmd
        .args(["-c", &format!("{}no_spec_todo", &gate[start..end])])
        .current_dir(tmp.path())
        .env("GIT_CONFIG_GLOBAL", tmp.path().join(".gitconfig"))
        .output()
        .unwrap();
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

#[test]
fn nfr_08_marker_scan_fails_on_each_marker() {
    let pending = concat!("PEND", "ING:");
    let todo = concat!("SPEC-", "TODO");
    let doc = format!("# Spec\n\n{pending} the operator inserts the text here.\n");
    let Some((ok, err)) = marker_scan(&[("docs/a.md", &doc)]) else {
        return;
    };
    assert!(!ok && err.contains("docs/a.md:3:"), "{err}");
    let indented = format!("- item\n  {pending} later\n");
    let (ok, err) = marker_scan(&[("b.md", &indented)]).unwrap();
    assert!(!ok && err.contains("b.md:2:"), "{err}");
    let code = format!("// {todo}: close this\n");
    let (ok, err) = marker_scan(&[("src/lib.rs", &code)]).unwrap();
    assert!(!ok && err.contains("src/lib.rs:1:"), "{err}");
}

#[test]
fn nfr_08_marker_scan_passes_legit_prose() {
    let pending = concat!("PEND", "ING:");
    let doc =
        format!("The gate fails on a `{pending}` placeholder.\nThe rule is pending review.\n");
    let script = format!("{pending} not a doc\n");
    let Some((ok, err)) = marker_scan(&[("docs/a.md", &doc), ("notes.txt", &script)]) else {
        return;
    };
    assert!(ok, "{err}");
}

fn perf_corpus(w: &World, sessions: usize, bytes_per_file: u64) {
    let template =
        std::fs::read_to_string(fixtures().join(format!("claude/-work-alpha/{A2}.jsonl"))).unwrap();
    let assistant: Vec<&str> = template
        .lines()
        .filter(|l| l.contains("\"assistant\""))
        .collect();
    let mut ledger = Vec::new();
    for n in 0..sessions {
        let sid = format!("{n:08}-0000-4000-8000-000000000000");
        let path = w.home.join(format!(".claude/projects/-perf/{sid}.jsonl"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        let mut written = 0u64;
        let mut i = 0u64;
        while written < bytes_per_file {
            let line = assistant[(i % assistant.len() as u64) as usize]
                .replace("msg_d", &format!("msg_{i}_d"))
                .replace("msg_e", &format!("msg_{i}_e"));
            written += line.len() as u64 + 1;
            std::io::Write::write_all(&mut f, line.as_bytes()).unwrap();
            std::io::Write::write_all(&mut f, b"\n").unwrap();
            i += 1;
        }
        ledger.push(serde_json::json!({
            "record_id": format!("perf-{n}"), "session_id": sid, "agent": "claude", "tier": "sonnet",
            "model": "sonnet", "role": format!("sonnet-{n}"), "status": "working", "task": "perf",
            "history": [], "created_at": "2026-09-28T17:00:00Z", "updated_at": "2026-09-28T17:00:00Z"
        }));
    }
    std::fs::write(
        w.state.join("-perf.json"),
        serde_json::to_string(&ledger).unwrap(),
    )
    .unwrap();
}

#[test]
#[ignore]
fn nfr_02_tick_budget() {
    let w = world(Part::Whole);
    let mb: u64 = std::env::var("HORCH_PERF_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    perf_corpus(&w, 50, mb * 1024 * 1024 / 50);
    let now = horch_core::clock::parse("2026-09-28T18:00:00Z").unwrap();
    let mut c = open_collector(&w.state, w.loc.clone(), now);
    if let Some(batch) = std::env::var("HORCH_PERF_BATCH")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        c.batch = batch;
    }
    let (cold, cold_cpu) = (Instant::now(), thread_cpu());
    c.tick(now).unwrap();
    let (cold, cold_cpu) = (cold.elapsed(), thread_cpu() - cold_cpu);
    let (cold_events, cold_peak) = (c.store.len(), c.peak_pending);
    let (warm, warm_cpu) = (Instant::now(), thread_cpu());
    c.tick(now).unwrap();
    let (warm, warm_cpu) = (warm.elapsed(), thread_cpu() - warm_cpu);
    eprintln!(
        "cold {cold:?} ({cold_cpu:?} CPU), steady {warm:?} ({warm_cpu:?} CPU), {} events, \
         at most {} new events held, RSS {:.1} MiB",
        c.store.len(),
        c.peak_pending,
        rss_mib()
    );
    assert!(
        cold_events > c.batch,
        "the corpus is {cold_events} events, too few for 2 batches of {}",
        c.batch
    );
    assert!(
        cold_peak <= c.batch,
        "a cold tick held {cold_peak} new events, the batch is {}",
        c.batch
    );
    assert_eq!(
        c.store.len(),
        cold_events,
        "a steady tick stored new events"
    );
    assert_eq!(c.peak_pending, cold_peak, "a steady tick held new events");
}

#[test]
fn nfr_02_steady_tick_allocates_nothing_per_event() {
    let now = horch_core::clock::parse("2026-09-28T18:00:00Z").unwrap();
    let steady = |bytes_per_file: u64| {
        let w = world(Part::Whole);
        perf_corpus(&w, 5, bytes_per_file);
        let mut c = open_collector(&w.state, w.loc.clone(), now);
        c.tick(now).unwrap();
        let before = ALLOCS.with(Cell::get);
        c.tick(now).unwrap();
        let allocs = ALLOCS.with(Cell::get) - before;
        (c.store.len() as u64, allocs)
    };
    let (small_events, small) = steady(50_000);
    let (big_events, big) = steady(500_000);
    assert!(
        big_events >= 5 * small_events,
        "{small_events} vs {big_events} events"
    );
    let extra = big.saturating_sub(small);
    assert!(
        extra * 100 < big_events - small_events,
        "a steady tick allocates per stored event: {small} allocations at {small_events} \
         events, {big} at {big_events}"
    );
}

#[test]
fn nfr_02_the_store_keeps_little_per_event() {
    let now = horch_core::clock::parse("2026-09-28T18:00:00Z").unwrap();
    let held = |bytes_per_file: u64| {
        let w = world(Part::Whole);
        perf_corpus(&w, 5, bytes_per_file);
        let mut c = open_collector(&w.state, w.loc.clone(), now);
        c.tick(now).unwrap();
        drop(c);
        let before = LIVE.with(Cell::get);
        let c = open_collector(&w.state, w.loc.clone(), now);
        let held = LIVE.with(Cell::get) - before;
        (c.store.len() as i64, held)
    };
    let (small_events, small) = held(50_000);
    let (big_events, big) = held(500_000);
    let per_event = (big - small) / (big_events - small_events);
    assert!(
        per_event <= 320,
        "the store keeps {per_event} B per event ({small} B at {small_events} events, \
         {big} B at {big_events})"
    );
}

fn stored(state: &Path) -> (Vec<String>, usize) {
    let dir = horch_core::telemetry::dir(state);
    let root = state.parent().unwrap().to_string_lossy().into_owned();
    let mut events: Vec<String> = horch_core::telemetry::store::read_all(&dir)
        .iter()
        .map(|e| serde_json::to_string(e).unwrap().replace(&root, "<root>"))
        .collect();
    events.sort();
    let lines = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("events-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap().lines().count())
        .sum();
    (events, lines)
}

#[test]
fn nfr_02_a_cold_read_holds_one_batch() {
    const BATCH: usize = 256;
    let now = horch_core::clock::parse("2026-09-28T18:00:00Z").unwrap();
    let open = |w: &World, batch: usize| {
        let mut c = open_collector(&w.state, w.loc.clone(), now);
        c.batch = batch;
        c
    };

    let whole = world(Part::Whole);
    perf_corpus(&whole, 5, 400_000);
    let mut c = open(&whole, usize::MAX);
    c.tick(now).unwrap();
    let want = stored(&whole.state);
    assert!(
        c.peak_pending > 4 * BATCH,
        "the corpus is {} events, too few for 4 batches",
        c.peak_pending
    );
    assert_eq!(want.0.len(), want.1);

    let w = world(Part::Whole);
    perf_corpus(&w, 5, 400_000);
    let mut c = open(&w, BATCH);
    c.fail_after_append = true;
    assert!(c.tick(now).is_err(), "the fault stops the first batch");
    let first = stored(&w.state).0.len();
    assert!(
        first > 0 && first < want.0.len(),
        "1 batch is stored: {first}"
    );
    drop(c);

    let mut c = open(&w, BATCH);
    c.tick(now).unwrap();
    assert!(
        c.peak_pending <= BATCH,
        "a cold tick held {} new events, the batch is {BATCH}",
        c.peak_pending
    );
    let got = stored(&w.state);
    let missing: Vec<&String> = want.0.iter().filter(|e| !got.0.contains(e)).collect();
    let extra: Vec<&String> = got.0.iter().filter(|e| !want.0.contains(e)).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "lost {missing:#?}, gained {extra:#?}"
    );
    assert_eq!(got.1, want.1, "an event stored twice");
}

fn rss_mib() -> f64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    let kib: f64 = String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .unwrap_or(0.0);
    kib / 1024.0
}

#[cfg(unix)]
fn max_rss_mib() -> f64 {
    // SAFETY: an all-zero `rusage` is valid, and `u` is a valid out pointer.
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `u` is the zeroed `rusage` above, a valid out pointer for the call.
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    let div = if cfg!(target_os = "macos") {
        1048576.0
    } else {
        1024.0
    };
    u.ru_maxrss as f64 / div
}

#[cfg(not(unix))]
fn max_rss_mib() -> f64 {
    0.0
}

#[cfg(unix)]
fn thread_cpu() -> std::time::Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is a valid out pointer for the call.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    std::time::Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

#[cfg(not(unix))]
fn thread_cpu() -> std::time::Duration {
    std::time::Duration::ZERO
}

fn perf_ticks() -> u32 {
    std::env::var("HORCH_PERF_TICKS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8)
}

#[test]
#[ignore]
fn nfr_02_live_store_rss() {
    let Some(state) = std::env::var_os("HORCH_PERF_STATE") else {
        eprintln!("HORCH_PERF_STATE is not set: nothing to measure");
        return;
    };
    let env = horch_core::runtime::ProcessEnv;
    let inherited = horch_core::runtime::Inherited::from_env(&env);
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let loc = horch_core::usage::Locations::under_home(&home, &inherited);
    let now = horch_core::clock::now();
    let live = || LIVE.with(Cell::get);
    let mib = |b: i64| b as f64 / 1048576.0;
    let part = |name: &str, f: &mut dyn FnMut()| {
        let base = peak_reset();
        f();
        eprintln!(
            "part {name}: {:.1} MiB held, peak +{:.1} MiB",
            mib(live() - base),
            mib(PEAK.with(Cell::get) - base)
        );
    };
    let tel = horch_core::telemetry::dir(Path::new(&state));
    if std::env::var_os("HORCH_PERF_PARTS").is_some() {
        part("store", &mut || {
            let s = horch_core::telemetry::store::Store::open(&tel, now, 35).unwrap();
            eprintln!("  {} events", s.len());
            std::mem::forget(s);
        });
        part("cursors", &mut || {
            let c = horch_core::telemetry::store::load_cursors(&tel);
            eprintln!("  {} cursors", c.len());
            std::mem::forget(c);
        });
        part("ledgers", &mut || {
            let r = horch_core::telemetry::collect::read_ledgers(Path::new(&state));
            eprintln!("  {} records", r.len());
            std::mem::forget(r);
        });
        eprintln!(
            "parts (leaked): RSS {:.1} MiB, max RSS {:.1} MiB",
            rss_mib(),
            max_rss_mib()
        );
        return;
    }

    let before = peak_reset();
    let mut c = open_collector(Path::new(&state), loc, now);
    let held = live() - before;
    let events = c.store.len().max(1);
    eprintln!(
        "open: {events} events, {:.1} MiB held ({} B per event), peak +{:.1} MiB, RSS {:.1} MiB",
        mib(held),
        held / events as i64,
        mib(PEAK.with(Cell::get) - before),
        rss_mib()
    );
    let mut worst = std::time::Duration::ZERO;
    let mut steady = Vec::new();
    for n in 1..=perf_ticks() {
        let (t, cpu) = (Instant::now(), thread_cpu());
        c.tick(horch_core::clock::now()).unwrap();
        let (took, cpu) = (t.elapsed(), thread_cpu() - cpu);
        if n > 1 {
            worst = worst.max(took);
        }
        eprintln!(
            "tick {n}: {took:?} ({cpu:?} CPU), {:.1} MiB held, peak {:.1} MiB held, \
             RSS {:.1} MiB, max RSS {:.1} MiB",
            mib(live() - before),
            mib(PEAK.with(Cell::get) - before),
            rss_mib(),
            max_rss_mib()
        );
        eprintln!("  {}", c.timing.line());
        if n > 1 {
            steady.push(c.timing.clone());
        }
    }
    eprintln!("steady tick, worst after the first: {worst:?}");
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
    for p in horch_core::telemetry::timing::PHASES {
        let m = median(
            steady
                .iter()
                .map(|t| t.sample(String::new()).phases[p])
                .collect(),
        );
        eprintln!("median {p}: {m:.2} ms");
    }
    eprintln!(
        "median total: {:.2} ms",
        median(steady.iter().map(|t| ms(t.total)).collect())
    );
    for (i, f) in horch_core::telemetry::timing::FILES.iter().enumerate() {
        let sum: u64 = steady.iter().map(|t| t.bytes[i]).sum();
        eprintln!("steady bytes {f}: {sum} B in {} ticks", steady.len());
    }
}
