use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::searches::SearchRecord;
use horch_core::telemetry::query::skill_graph::read_searches;

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const QUERY: &str = "SENTINEL-QUERY write a failing rust test first";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

struct Out {
    success: bool,
    stdout: String,
    stderr: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "ledger", "proj/tickets"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["commit", "-q", "--allow-empty", "-m", "init"][..],
        ] {
            let git = Command::new("git")
                .args(args)
                .current_dir(root.join("proj"))
                .env_clear()
                .env("PATH", PATH)
                .env("HOME", root.join("home"))
                .env("GIT_AUTHOR_NAME", "n")
                .env("GIT_AUTHOR_EMAIL", "a@b")
                .env("GIT_COMMITTER_NAME", "n")
                .env("GIT_COMMITTER_EMAIL", "a@b")
                .status()
                .unwrap();
            assert!(git.success(), "git {args:?}");
        }
        World { _tmp: tmp, root }
    }

    fn db(&self) -> PathBuf {
        self.root.join("ledger/ledger.sqlite3")
    }

    fn run_with(&self, args: &[&str], envs: &[(&str, &str)]) -> Out {
        let out = Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.root.join("proj"))
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.db())
            .env("HORCH_PROJECT_DIR", self.root.join("proj"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .envs(envs.iter().copied())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        Out {
            success: out.status.success(),
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn ok_with(&self, args: &[&str], envs: &[(&str, &str)]) -> String {
        let out = self.run_with(args, envs);
        assert!(out.success, "{args:?}: {}{}", out.stdout, out.stderr);
        out.stdout
    }

    fn ok(&self, args: &[&str]) -> String {
        self.ok_with(args, &[])
    }

    fn write_ticket(&self, title: &str) {
        let text = format!(
            "# 01: {title}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer`\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`\n\n## Goal\n\nWrite a failing rust test first, SENTINEL-QUERY.\n"
        );
        std::fs::write(self.root.join("proj/tickets/a.md"), text).unwrap();
    }

    fn worker(&self) -> String {
        self.ok(&["ledger", "run", "new", "r1"]);
        self.ok(&[
            "ledger",
            "add",
            "--file",
            "tickets/a.md",
            "--primary",
            "rust-developer",
        ]);
        self.ok(&[
            "ledger",
            "worker",
            "new",
            "--persona",
            "rust-developer",
            "--role",
            "rust-developer-1",
        ])
        .trim()
        .to_owned()
    }

    fn searches(&self) -> Vec<SearchRecord> {
        read_searches(&self.db()).unwrap()
    }

    fn assert_no_query_text(&self) {
        for dir in ["ledger", "state/telemetry"] {
            let found = files_holding(&self.root.join(dir), "SENTINEL-QUERY");
            assert_eq!(found, Vec::<PathBuf>::new());
        }
    }
}

fn files_holding(dir: &Path, needle: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for path in entries.map(|e| e.unwrap().path()) {
        if path.is_dir() {
            found.extend(files_holding(&path, needle));
        } else if std::fs::read(&path)
            .unwrap()
            .windows(needle.len())
            .any(|w| w == needle.as_bytes())
        {
            found.push(path);
        }
    }
    found
}

fn result_ids(search: &SearchRecord) -> Vec<&str> {
    search.hits.iter().map(|h| h.result_id.as_str()).collect()
}

fn followed(search: &SearchRecord) -> Vec<(&str, Option<&str>)> {
    search
        .hits
        .iter()
        .filter(|h| h.followed_at.is_some())
        .map(|h| (h.result_id.as_str(), h.followed_via.as_deref()))
        .collect()
}

fn json_names(rows: &serde_json::Value, key: &str) -> Vec<String> {
    let names = rows.as_array().unwrap().iter();
    names.map(|r| r[key].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_worker_skill_search_is_recorded_and_the_skills_it_loads_are_marked() {
    let w = World::new();
    w.write_ticket("Test");
    let id = w.worker();
    let as_worker = [("HORCH_WORKER_ID", id.as_str())];
    w.ok_with(&["ledger", "claim", "--json"], &as_worker);
    let printed = w.ok_with(&["skills", "search", QUERY, "--json"], &as_worker);

    let printed: serde_json::Value = serde_json::from_str(&printed).unwrap();
    let rows = w.searches();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    assert_eq!(
        (row.kind.as_str(), row.source.as_str()),
        ("skill", "skills_search")
    );
    assert_eq!(row.worker_id.as_deref(), Some(id.as_str()));
    assert_eq!(row.role.as_deref(), Some("rust-developer-1"));
    assert_eq!(row.persona.as_deref(), Some("rust-developer"));
    assert_eq!(row.run_slug.as_deref(), Some("r1"));
    assert!(row.task_id.is_some());
    assert_eq!(result_ids(row), json_names(&printed["skills"], "id"));
    assert_eq!(
        row.hits[0].score,
        printed["skills"][0]["score"].as_f64().unwrap()
    );

    w.ok_with(&["skills", "read", "horch:rust-fuzz"], &as_worker);
    w.ok_with(
        &["ledger", "step", "rust-testing", "read-existing-tests"],
        &as_worker,
    );
    let mut marked = followed(&w.searches()[0])
        .iter()
        .map(|(s, v)| (s.to_string(), v.map(str::to_owned)))
        .collect::<Vec<_>>();
    marked.sort();
    assert_eq!(
        marked,
        [
            ("rust-fuzz".to_owned(), Some("skills_read".to_owned())),
            ("rust-testing".to_owned(), Some("skill_step".to_owned())),
        ]
    );
    w.ok(&["skills", "search", "SENTINEL-QUERY"]);
    assert_eq!(w.searches()[1].worker_id, None);
}

#[test]
fn no_search_command_writes_the_query_text() {
    let w = World::new();
    std::fs::write(
        w.root.join("proj/tickets/a.md"),
        "# 1: SENTINEL-QUERY\n\n## Goal\n\nWrite a rust test, SENTINEL-QUERY.\n",
    )
    .unwrap();
    w.ok(&["skills", "search", QUERY]);
    w.ok(&["skills", "read", "tdd"]);
    w.ok(&["teammates", "search", QUERY]);
    w.ok(&["teammates", "search", QUERY, "--file", "tickets/a.md"]);
    let rows = w.searches();
    assert_eq!(rows.len(), 3);
    assert_ne!(
        rows[1].query_sha256, rows[2].query_sha256,
        "the ticket is part of the query"
    );
    assert!(rows[2].query_terms > rows[1].query_terms);
    w.assert_no_query_text();
}

#[test]
fn a_teammate_search_records_the_ranked_teammates_and_then_the_fallbacks() {
    let w = World::new();
    std::fs::write(w.root.join("proj/Cargo.toml"), "").unwrap();
    let out = w.ok_with(
        &["teammates", "search", QUERY, "--json"],
        &[("HORCH_ROLE", "orchestrator")],
    );
    let printed: serde_json::Value = serde_json::from_str(&out).unwrap();

    let row = w.searches().remove(0);
    assert_eq!(
        (row.kind.as_str(), row.source.as_str()),
        ("teammate", "teammates_search")
    );
    assert_eq!(
        (row.role.as_deref(), row.run_id.as_deref()),
        (Some("orchestrator"), None)
    );
    assert_eq!(row.project.as_deref(), w.root.join("proj").to_str());
    let mut expected = Vec::new();
    for hit in printed["teammates"].as_array().unwrap() {
        let together = printed["start_together"]
            .as_array()
            .unwrap()
            .contains(&hit["name"]);
        expected.push((hit["name"].as_str(), hit["class"].as_str(), together));
    }
    for hit in printed["fallbacks"].as_array().unwrap() {
        expected.push((hit["name"].as_str(), Some("fallback"), false));
    }
    let stored: Vec<_> = row
        .hits
        .iter()
        .map(|h| {
            (
                Some(h.result_id.as_str()),
                h.hit_class.as_deref(),
                h.in_start_together,
            )
        })
        .collect();
    assert_eq!(stored, expected);
    assert!(
        stored.iter().any(|(_, _, together)| *together),
        "{stored:?}"
    );
    assert!(
        stored
            .iter()
            .any(|(_, class, _)| *class == Some("fallback")),
        "{stored:?}"
    );
}

#[test]
fn a_claim_records_the_title_search_and_a_step_marks_the_skill_it_reports() {
    let w = World::new();
    w.write_ticket("Write a failing rust test first");
    let id = w.worker();
    let as_worker = [("HORCH_WORKER_ID", id.as_str())];
    let claim = w.ok_with(&["ledger", "claim"], &as_worker);
    assert!(claim.contains("LOAD FIRST: "), "{claim}");

    let rows = w.searches();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    assert_eq!(
        (row.kind.as_str(), row.source.as_str()),
        ("skill", "claim_load_first")
    );
    assert_eq!(row.worker_id.as_deref(), Some(id.as_str()));
    assert!(row.task_id.is_some());
    assert!(result_ids(row).contains(&"rust-testing"), "{row:?}");
    assert_eq!(followed(row), [], "an offer is not a load");

    w.ok_with(
        &[
            "ledger",
            "step",
            "horch:rust-testing",
            "read-existing-tests",
        ],
        &as_worker,
    );
    assert_eq!(
        followed(&w.searches()[0]),
        [("rust-testing", Some("skill_step"))]
    );
}

#[test]
fn a_claim_whose_ticket_names_every_skill_runs_no_search_to_record() {
    let w = World::new();
    w.write_ticket("Write a failing rust test first");
    let path = w.root.join("proj/tickets/a.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let skills = "**Skills:** `tdd`, `check`, `debug`\n**Own:**";
    std::fs::write(&path, text.replace("**Own:**", skills)).unwrap();
    let id = w.worker();
    let claim = w.ok_with(&["ledger", "claim"], &[("HORCH_WORKER_ID", id.as_str())]);
    assert!(claim.contains("each of: tdd, check, debug."), "{claim}");
    assert_eq!(w.searches(), []);
}

#[test]
fn probes_and_override_folders_record_nothing() {
    let w = World::new();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let skills = repo.join("skills").display().to_string();
    let teammates = repo.join("teammates").display().to_string();
    w.ok(&["skills", "search", "rust"]);
    assert_eq!(w.searches().len(), 1);
    let commands: [&[&str]; 6] = [
        &["skills", "search", "rust", "--skills-dir", &skills],
        &["skills", "search", "rust", "--teammates-dir", &teammates],
        &["teammates", "search", "rust", "--skills-dir", &skills],
        &["teammates", "search", "rust", "--teammates-dir", &teammates],
        &["skills", "graph", "check", "--skill", "tdd"],
        &["skills", "graph", "gaps", "--skill", "tdd"],
    ];
    std::thread::scope(|scope| {
        for args in commands {
            scope.spawn(|| w.ok(args));
        }
    });
    assert_eq!(w.searches().len(), 1);
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[test]
fn a_ledger_that_cannot_be_written_changes_no_search_output() {
    let w = World::new();
    let commands: [&[&str]; 3] = [
        &["skills", "search", QUERY],
        &["teammates", "search", QUERY],
        &["skills", "read", "tdd"],
    ];
    let writable: Vec<String> = commands.iter().map(|args| w.ok(args)).collect();
    let recorded = w.searches();
    set_mode(&w.db(), 0o444);
    set_mode(&w.root.join("ledger"), 0o555);
    let read_only: Vec<Out> = commands.iter().map(|args| w.run_with(args, &[])).collect();
    set_mode(&w.root.join("ledger"), 0o755);
    set_mode(&w.db(), 0o644);

    for (out, expected) in read_only.iter().zip(&writable) {
        assert!(out.success, "{}", out.stderr);
        assert_eq!(&out.stdout, expected);
        assert!(!out.stderr.contains("SENTINEL-QUERY"), "{}", out.stderr);
    }
    assert!(
        read_only[0].stderr.contains("the search is not recorded"),
        "{}",
        read_only[0].stderr
    );
    assert_eq!(w.searches(), recorded);
}
