use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use horch_core::harness::HarnessKind;
use horch_core::roster::Teammate;
use horch_core::skills::{MaterializedSkills, SkillCatalog, SkillResolution};
use serde_json::Value;

const PHASES: [&str; 4] = ["research", "plan", "implementation", "validation"];

const A0_SKILLS: [&str; 16] = [
    "brainstorm",
    "check",
    "code-analysis",
    "code-review",
    "create-plan",
    "debug",
    "document",
    "execute",
    "handoff",
    "orchestrate",
    "pre-flight",
    "research-codebase",
    "security-review",
    "skill-creator",
    "tdd",
    "trace",
];

fn a0_skills_view(text: &str) -> String {
    if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(text) {
        if let Some(skills) = v["skills"].as_array_mut() {
            skills.retain(|s| A0_SKILLS.contains(&s["name"].as_str().unwrap_or("")));
        }
        assert!(v["metadata_bytes"].is_u64() && v["metadata_tokens_estimate"].is_u64());
        v["metadata_bytes"] = serde_json::Value::Null;
        v["metadata_tokens_estimate"] = serde_json::Value::Null;
        return serde_json::to_string_pretty(&v).unwrap();
    }
    text.lines()
        .filter(|l| match l.strip_prefix("  ") {
            Some(rest) => A0_SKILLS.contains(&rest.split_whitespace().next().unwrap_or("")),
            None => true,
        })
        .map(|l| {
            if l.starts_with("Metadata: ") {
                let rest = l.split_once(" bytes (~").expect("metadata line").1;
                let tail = rest.split_once(" tokens").expect("metadata line").1;
                format!("Metadata: N bytes (~N tokens{tail}")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    git: Option<PathBuf>,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "state", "data"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("gitconfig"), "").unwrap();
        World {
            _tmp: tmp,
            root,
            git: None,
        }
    }

    fn with_git(mut self) -> World {
        let found = std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|d| d.join(format!("git{}", std::env::consts::EXE_SUFFIX)))
                .find(|p| p.is_file() && p.is_absolute())
        });
        if found.is_none() {
            assert!(
                std::env::var_os("HORCH_REQUIRE_GIT").is_none_or(|v| v != "1"),
                "HORCH_REQUIRE_GIT=1 is set but git is not on PATH"
            );
        }
        self.git = found;
        self
    }

    fn data_root(&self) -> PathBuf {
        self.root.join("data/horch")
    }

    fn command(&self, args: &[&str], git_bin: &Path) -> Command {
        let teammates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", "/oracle/project")
            .env("HORCH_TEAMMATES_DIR", teammates)
            .env("HORCH_GIT_BIN", git_bin)
            .env("GIT_CONFIG_GLOBAL", self.root.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    }

    fn horch_with(&self, args: &[&str], git_bin: &Path) -> String {
        let out = self.command(args, git_bin).output().unwrap();
        assert!(
            out.status.success(),
            "horch {args:?} failed: {}",
            text(&out)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn horch(&self, args: &[&str]) -> String {
        self.horch_with(args, Path::new("/nonexistent"))
    }

    fn git(&self, dir: &Path, args: &[&str]) {
        let mut cmd = Command::new(self.git.as_ref().unwrap());
        cmd.arg("-C")
            .arg(dir)
            .args(args)
            .env_remove("ANTHROPIC_API_KEY")
            .env("GIT_CONFIG_GLOBAL", self.root.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Horch Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@horch.invalid")
            .env("GIT_COMMITTER_NAME", "Horch Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@horch.invalid");
        horch_marketplace::git::scrub_repo_env(&mut cmd);
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "git {args:?} failed: {}", text(&out));
    }

    fn bare_skill_repo(&self) -> PathBuf {
        let bare = self.root.join("remote.git");
        let work = self.root.join("upstream");
        std::fs::create_dir_all(&bare).unwrap();
        std::fs::create_dir_all(work.join("skills/demo/references")).unwrap();
        std::fs::write(
            work.join("skills/demo/SKILL.md"),
            "---\nname: demo\ndescription: A demo skill for the CLI tests.\n---\nBody\n",
        )
        .unwrap();
        std::fs::write(work.join("skills/demo/references/notes.md"), "notes\n").unwrap();
        self.git(&bare, &["init", "--quiet", "--bare"]);
        self.git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        self.git(&work, &["init", "--quiet"]);
        self.git(&work, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        self.git(&work, &["add", "-A"]);
        self.git(&work, &["commit", "--quiet", "--no-gpg-sign", "-m", "demo"]);
        self.git(
            &work,
            &["push", "--quiet", bare.to_str().unwrap(), "main:main"],
        );
        bare
    }
}

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn oracle(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/oracles/skills")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn keys(v: &Value) -> Vec<&str> {
    let mut k: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    k.sort();
    k
}

#[test]
fn mkt_09_legacy_skills_flags_output_unchanged() {
    let w = World::new();
    for prefix in [&["skills"][..], &["skills", "list"]] {
        let run = |extra: &[&str]| {
            let mut args = prefix.to_vec();
            args.extend_from_slice(extra);
            w.horch(&args)
        };
        assert_eq!(
            a0_skills_view(&run(&[])),
            oracle("skills.txt"),
            "{prefix:?}"
        );
        assert_eq!(
            a0_skills_view(&run(&["--json"])),
            oracle("skills-json.txt"),
            "{prefix:?}"
        );
        for phase in PHASES {
            assert_eq!(
                run(&["--phase", phase]),
                oracle(&format!("skills-phase-{phase}.txt")),
                "{prefix:?} {phase}"
            );
            assert_eq!(
                run(&["--phase", phase, "--json"]),
                oracle(&format!("skills-phase-{phase}-json.txt")),
                "{prefix:?} {phase} json"
            );
        }
    }
}

#[test]
fn skills_show_prints_the_budget_exempt_reason() {
    let w = World::new();
    let shown = w.horch(&["skills", "show", "appstore-review"]);
    let want = "budget:       exempt (adapted copy; the copied SKILL.md keeps its upstream length";
    assert!(shown.contains(want), "{shown}");
    let json: Value =
        serde_json::from_str(&w.horch(&["skills", "show", "appstore-review", "--json"])).unwrap();
    assert!(
        json["copied"]["budget_exempt"]
            .as_str()
            .unwrap()
            .starts_with("adapted copy"),
        "{json}"
    );
    assert!(!w.horch(&["skills", "show", "tdd"]).contains("budget:"));
}

#[test]
fn fu_b13_skills_show_prints_the_category_of_the_logic_graph() {
    let w = World::new();
    let src = w.root.join("src/graphed");
    std::fs::create_dir_all(src.join("graph")).unwrap();
    std::fs::write(
        src.join("SKILL.md"),
        "---\nname: graphed\ndescription: A skill with a category.\n---\nBody\n",
    )
    .unwrap();
    std::fs::write(
        src.join("graph/logic.yaml"),
        "schema_version: 1\nskill: graphed\nsource_digest: x\nkind: procedure\nintent: Do it.\ncategory: rust\ntriggers: []\n",
    )
    .unwrap();
    w.horch(&["skills", "install", src.to_str().unwrap()]);
    let shown: Value =
        serde_json::from_str(&w.horch(&["skills", "show", "graphed", "--json"])).unwrap();
    assert_eq!(shown["category"], "rust");
    let text = w.horch(&["skills", "show", "graphed"]);
    assert!(text.contains("category:     rust\n"), "{text}");
    let plain: Value =
        serde_json::from_str(&w.horch(&["skills", "show", "tdd", "--json"])).unwrap();
    assert_eq!(plain["category"], "general");
    assert!(w
        .horch(&["skills", "show", "tdd"])
        .contains("category:     general\n"));
}

#[test]
fn mkt_09_cli_list_show_json() {
    let w = World::new();
    let show: Value = serde_json::from_str(&w.horch(&["skills", "show", "tdd", "--json"])).unwrap();
    assert_eq!(
        keys(&show),
        [
            "category",
            "content_digest",
            "copied",
            "description",
            "digest",
            "id",
            "install_path",
            "source",
            "version"
        ]
    );
    assert!(show["content_digest"]
        .as_str()
        .unwrap()
        .starts_with("sha256:"));
    assert_eq!(show["id"], "tdd");
    assert_eq!(show["source"], "bundled");
    assert!(show["version"].as_str().unwrap().starts_with("bundled+"));
    assert!(show["digest"].as_str().unwrap().starts_with("sha256:"));
    assert!(!show["description"].as_str().unwrap().is_empty());
    assert!(show["copied"].is_object());
    assert!(show["install_path"].is_null());

    let empty: Value = serde_json::from_str(&w.horch(&["marketplace", "list", "--json"])).unwrap();
    assert_eq!(keys(&empty), ["skills", "store"]);
    assert_eq!(empty["skills"], Value::Array(vec![]));
    assert_eq!(empty["store"], w.data_root().display().to_string());

    let src = w.root.join("src/demo");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("SKILL.md"),
        "---\nname: demo\ndescription: A local demo.\n---\nBody\n",
    )
    .unwrap();
    w.horch(&["skills", "install", src.to_str().unwrap()]);
    let list: Value = serde_json::from_str(&w.horch(&["marketplace", "list", "--json"])).unwrap();
    let entry = &list["skills"][0];
    assert_eq!(
        keys(entry),
        [
            "digest",
            "id",
            "installed_at",
            "path",
            "present",
            "requested_revision",
            "resolved_commit",
            "source",
            "version"
        ]
    );
    assert_eq!(entry["id"], "demo");
    assert_eq!(entry["present"], true);
    let shown: Value =
        serde_json::from_str(&w.horch(&["skills", "show", "demo", "--json"])).unwrap();
    assert_eq!(shown["description"], "A local demo.");
    assert_eq!(shown["install_path"], entry["path"]);
    assert_eq!(shown["version"], entry["version"]);

    let loud = w.root.join("src/loud");
    std::fs::create_dir_all(&loud).unwrap();
    std::fs::write(
        loud.join("SKILL.md"),
        "---\nname: loud\ndescription: \"\\e[31mred\\e[0m\"\n---\nBody\n",
    )
    .unwrap();
    w.horch(&["skills", "install", loud.to_str().unwrap()]);
    let shown = w.horch(&["skills", "show", "loud"]);
    assert!(!shown.contains('\u{1b}'), "{shown:?}");
    assert!(shown.contains("?[31mred?[0m"), "{shown:?}");

    let out = w
        .command(
            &[
                "skills",
                "install",
                "https://user:hunter2@example.invalid/r.git",
            ],
            Path::new("/nonexistent"),
        )
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!text(&out).contains("hunter2"), "{}", text(&out));
}

#[test]
fn mkt_08_runtime_needs_no_network() {
    let w = World::new().with_git();
    let Some(git) = w.git.clone() else {
        return;
    };
    let bare = w.bare_skill_repo();
    let spec = format!("file://{}@main", bare.display());
    w.horch_with(&["skills", "install", &spec, "--path", "skills/demo"], &git);

    let doctor = w.horch(&["skills", "doctor"]);
    assert!(doctor.contains("0 problem(s)"), "{doctor}");
    let refresh = w.horch(&["marketplace", "refresh"]);
    assert!(
        refresh.contains("1 skill(s) present and verified"),
        "{refresh}"
    );

    let catalog = SkillCatalog::installed(&w.data_root()).unwrap();
    let entry = catalog
        .lookup("demo")
        .expect("the installed skill is in the catalog");
    assert_eq!(entry.description, "A demo skill for the CLI tests.");
    let teammate = Teammate {
        name: "marketplace-user".into(),
        agent: HarnessKind::Claude,
        skills: vec!["demo".into()],
        ..Teammate::default()
    };
    let plan = SkillResolution::read(catalog.clone(), Some(&teammate), None, |_| Ok(()))
        .unwrap()
        .plan(&teammate)
        .unwrap();
    assert_eq!(plan.activated.len(), 1);
    assert!(plan.activated[0]
        .source
        .ends_with(&format!("@{}", entry_commit(&catalog))));
    let state = w.root.join("state");
    let bundle = MaterializedSkills::materialize(&plan, &catalog, &state, "exec-1")
        .unwrap()
        .expect("one activated skill");
    let dir = bundle.skills_dir().join("demo");
    assert_eq!(
        std::fs::read_to_string(dir.join("SKILL.md")).unwrap(),
        "---\nname: demo\ndescription: A demo skill for the CLI tests.\n---\nBody\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("references/notes.md")).unwrap(),
        "notes\n"
    );
    drop(bundle);

    let version = &catalog.lookup("demo").unwrap().version;
    let stored = w
        .data_root()
        .join("skills/demo")
        .join(&version.0)
        .join("SKILL.md");
    std::fs::write(&stored, "---\nname: demo\ndescription: changed\n---\n").unwrap();
    let err = MaterializedSkills::materialize(&plan, &catalog, &state, "exec-2").unwrap_err();
    assert!(format!("{err:#}").contains("the lock pins"), "{err:#}");
}

fn entry_commit(catalog: &SkillCatalog) -> String {
    match &catalog.lookup("demo").unwrap().source {
        horch_core::skills::CatalogSource::Marketplace {
            resolved_commit: Some(c),
            ..
        } => c.clone(),
        other => panic!("not a git marketplace entry: {other:?}"),
    }
}

#[test]
fn git_env_cannot_reach_another_repository() {
    use horch_marketplace::git::{repo_state, GitRunner};
    let w = World::new().with_git();
    let Some(git) = w.git.clone() else { return };
    let decoy = w.root.join("decoy");
    std::fs::create_dir(&decoy).unwrap();
    GitRunner::new(git)
        .with_env("GIT_CONFIG_GLOBAL", w.root.join("gitconfig"))
        .run(&decoy, &["init", "--quiet", "-b", "trunk"])
        .unwrap();
    let before = repo_state(&decoy.join(".git"));
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "skills_cli::git_env_decoy_child",
            "--ignored",
            "--test-threads=1",
        ])
        .env("GIT_DIR", decoy.join(".git"))
        .env("GIT_WORK_TREE", &decoy)
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{}",
        text(&out)
    );
    assert_eq!(repo_state(&decoy.join(".git")), before, "the decoy changed");
}

#[test]
#[ignore = "run by git_env_cannot_reach_another_repository, with GIT_DIR set"]
fn git_env_decoy_child() {
    let w = World::new().with_git();
    if w.git.is_some() {
        assert!(w.bare_skill_repo().join("HEAD").is_file());
    }
}

#[test]
fn skills_doctor_reports_the_project_overlay_and_each_unknown_id() {
    let w = World::new();
    let doctor = || {
        w.command(&["skills", "doctor"], Path::new("/nonexistent"))
            .env("HORCH_PROJECT_DIR", &w.root)
            .output()
            .unwrap()
    };
    let none = doctor();
    assert!(none.status.success(), "{}", text(&none));
    assert!(text(&none).contains("overlay  none"), "{}", text(&none));

    std::fs::create_dir_all(w.root.join(".fleet")).unwrap();
    let file = w.root.join(".fleet/skills.toml");
    std::fs::write(&file, "add = [\"tdd\"]\n[role.opus]\ndrop = [\"debug\"]\n").unwrap();
    let good = doctor();
    let lines = text(&good);
    assert!(good.status.success(), "{lines}");
    assert!(
        lines.contains(&format!("overlay  {}", file.display())),
        "{lines}"
    );
    assert!(lines.contains("project add: tdd"), "{lines}");
    assert!(lines.contains("role opus drop: debug"), "{lines}");
    assert!(lines.contains("0 problem(s)"), "{lines}");

    std::fs::write(&file, "add = [\"no-a\"]\n[role.opus]\ndrop = [\"no-b\"]\n").unwrap();
    let bad = doctor();
    let lines = text(&bad);
    assert!(!bad.status.success(), "{lines}");
    for id in ["add names 'no-a'", "drop names 'no-b'", "2 problem(s)"] {
        assert!(lines.contains(id), "{id}: {lines}");
    }

    std::fs::write(&file, "adds = []\n").unwrap();
    let invalid = doctor();
    assert!(!invalid.status.success(), "{}", text(&invalid));
    assert!(
        text(&invalid).contains("unknown key 'adds'"),
        "{}",
        text(&invalid)
    );
}

const GRAPH_LOGIC: &str = "schema_version: 1
skill: alpha
source_digest: DIGEST
kind: procedure
category: general
intent: Do the alpha work.
triggers:
  - phrase: alpha work
    when: a ticket names alpha
    depth: 0
    source: {file: SKILL.md, section: Alpha}
scenes:
  - id: act
    type: ACT
    goal: Do it.
    steps:
      - id: do-it
        when: the task starts
        do: do the work
        check: the work exists
        source: {file: SKILL.md, section: Alpha}
";

const ALPHA_FINDING: &str = "findings:
  - code: other
    severity: low
    detail: a test finding
";

struct GraphFixture {
    world: World,
    skills: PathBuf,
    teammates: PathBuf,
}

impl GraphFixture {
    fn new() -> GraphFixture {
        let world = World::new();
        let skills = world.root.join("fixture-skills");
        let teammates = world.root.join("fixture-teammates");
        let dir = skills.join("alpha");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&teammates).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: alpha\ndescription: The alpha skill for graph tests.\n---\n# Alpha\n",
        )
        .unwrap();
        std::fs::write(
            teammates.join("worker.md"),
            "---\nname: worker\nbrief_description: A test teammate.\nagent: claude\nmodel: opus\nskills: [alpha]\n---\nbody\n",
        )
        .unwrap();
        let f = GraphFixture {
            world,
            skills,
            teammates,
        };
        f.write_logic(GRAPH_LOGIC);
        f
    }

    fn logic_path(&self) -> PathBuf {
        self.skills.join("alpha/graph/logic.yaml")
    }

    fn write_logic(&self, logic: &str) {
        let dir = self.skills.join("alpha");
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(self.logic_path(), logic.replace("DIGEST", &digest)).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut all = vec!["skills", "graph"];
        all.extend_from_slice(args);
        all.extend_from_slice(&[
            "--skills-dir",
            self.skills.to_str().unwrap(),
            "--teammates-dir",
            self.teammates.to_str().unwrap(),
        ]);
        self.world
            .command(&all, Path::new("/nonexistent"))
            .output()
            .unwrap()
    }
}

#[test]
fn skills_graph_check_passes_a_valid_fixture() {
    let f = GraphFixture::new();
    let out = f.run(&["check"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).is_empty(),
        "{}",
        text(&out)
    );
}

#[test]
fn skills_graph_check_exits_1_with_the_file_and_line() {
    let f = GraphFixture::new();
    f.write_logic(&GRAPH_LOGIC.replace("kind: procedure", "kind: procedure\ncolour: red"));
    let out = f.run(&["check"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let want = format!("{}:5:", f.logic_path().display());
    assert!(text(&out).contains(&want), "{want}: {}", text(&out));

    let json = f.run(&["check", "--json"]);
    assert_eq!(json.status.code(), Some(1), "{}", text(&json));
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["problems"][0]["line"], 5);
    assert_eq!(
        v["problems"][0]["file"],
        f.logic_path().display().to_string()
    );
}

#[test]
fn skills_graph_check_warns_on_a_stale_digest_and_exits_0() {
    let f = GraphFixture::new();
    std::fs::write(
        f.skills.join("alpha/SKILL.md"),
        "---\nname: alpha\ndescription: The alpha skill for graph tests.\n---\n# Alpha\nEdited\n",
    )
    .unwrap();
    let out = f.run(&["check"]);
    assert!(out.status.success(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("stale") && stderr.contains("alpha"),
        "{}",
        text(&out)
    );
}

#[test]
fn skills_graph_check_warns_on_an_unknown_section_and_exits_0() {
    let f = GraphFixture::new();
    f.write_logic(&GRAPH_LOGIC.replacen("section: Alpha}", "section: Nope}", 1));
    let out = f.run(&["check"]);
    assert!(out.status.success(), "{}", text(&out));
    let want = format!("warning: {}:11: ", f.logic_path().display());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&want) && stderr.contains("'Nope'"),
        "{want}: {}",
        text(&out)
    );

    let json = f.run(&["check", "--json"]);
    assert!(json.status.success(), "{}", text(&json));
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(v["logic_warnings"][0]["kind"], "unknown_section");
    assert_eq!(v["logic_warnings"][0]["line"], 11);
}

#[test]
fn skills_graph_check_requires_named_and_all_graphs() {
    let f = GraphFixture::new();
    let named = f.run(&["check", "--skill", "alpha", "--skill", "nope"]);
    assert_eq!(named.status.code(), Some(1), "{}", text(&named));
    assert!(text(&named).contains("nope"), "{}", text(&named));
    let teammate = f.run(&["check", "--teammate", "worker"]);
    assert_eq!(teammate.status.code(), Some(1), "{}", text(&teammate));
    assert!(
        text(&teammate).contains("skill_links"),
        "{}",
        text(&teammate)
    );
    let all = f.run(&["check", "--require-all"]);
    assert_eq!(all.status.code(), Some(1), "{}", text(&all));
}

#[test]
fn skills_graph_gaps_prints_text_and_json() {
    let f = GraphFixture::new();
    f.write_logic(&format!("{GRAPH_LOGIC}{ALPHA_FINDING}"));
    let out = f.run(&["gaps"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        stdout.contains("other") && stdout.contains("skill:alpha origin=user"),
        "{stdout}"
    );
    assert_eq!(stdout, String::from_utf8_lossy(&f.run(&["gaps"]).stdout));

    let json = f.run(&["gaps", "--json"]);
    assert!(json.status.success(), "{}", text(&json));
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    let entry = &v["entries"][0];
    assert_eq!(entry["kind"], "other");
    assert_eq!(entry["severity"], "low");
    assert_eq!(entry["node"], "skill:alpha");
    assert_eq!(entry["origin"], "user");
}

impl GraphFixture {
    fn with_unlinked_beta() -> GraphFixture {
        let f = GraphFixture::new();
        let dir = f.skills.join("beta");
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: beta\ndescription: The beta skill for graph tests.\n---\n# Alpha\n",
        )
        .unwrap();
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        let logic = GRAPH_LOGIC
            .replace("skill: alpha", "skill: beta")
            .replace("phrase: alpha work", "phrase: brass bell")
            .replace("DIGEST", &digest);
        std::fs::write(dir.join("graph/logic.yaml"), logic).unwrap();
        f
    }
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn skills_graph_check_prints_each_findability_query_rank_and_verdict() {
    let f = GraphFixture::with_unlinked_beta();
    let out = f.run(&["check", "--skill", "alpha", "--skill", "beta"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = stdout_of(&out);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        [
            "findability skill alpha: findable [pass]",
            "  worker query \"alpha work\": alpha rank 1, pass",
            "  orchestrator query \"alpha work\": worker rank 1, pass",
            "findability skill beta: missing: no link from an offered teammate [warning]",
            "  worker query \"brass bell\": beta rank 1, pass",
        ],
        "{}",
        text(&out)
    );
    let json = f.run(&["check", "--skill", "beta", "--json"]);
    let v: Value = serde_json::from_slice(&json.stdout).unwrap();
    let item = &v["findability"][0];
    assert_eq!(item["name"], "beta");
    assert_eq!(item["outcome"], "warning");
    assert_eq!(item["verdict"]["reason"], "no_link");
    assert_eq!(item["probes"][0]["rank"], 1);
}

#[test]
fn skills_graph_gaps_takes_a_skill_filter_and_shows_a_not_findable_row() {
    let f = GraphFixture::with_unlinked_beta();
    f.write_logic(&format!("{GRAPH_LOGIC}{ALPHA_FINDING}"));
    let out = f.run(&["gaps", "--skill", "beta"]);
    assert!(out.status.success(), "{}", text(&out));
    let stdout = stdout_of(&out);
    let rows: Vec<&str> = stdout.lines().filter(|l| !l.ends_with("gap(s)")).collect();
    assert!(rows.iter().all(|l| l.contains(" skill:beta ")), "{stdout}");
    assert!(
        rows.iter()
            .any(|l| l.contains("not_findable") && l.contains("origin=user")),
        "{stdout}"
    );
    assert!(
        stdout.ends_with(&format!("{} gap(s)\n", rows.len())),
        "{stdout}"
    );
    let all = stdout_of(&f.run(&["gaps"]));
    assert!(all.contains(" skill:alpha "), "{all}");

    let unknown = f.run(&["gaps", "--skill", "nope"]);
    assert_eq!(unknown.status.code(), Some(1), "{}", text(&unknown));
    assert!(
        text(&unknown).contains("no skill 'nope'"),
        "{}",
        text(&unknown)
    );
}

const SEARCH_SKILLS: [(&str, &str, &str); 4] = [
    (
        "audio-review",
        "Review game audio.",
        "triggers:
  - phrase: sound pass
    when: a sound change lands
    depth: 0
    source: {file: SKILL.md}
  - phrase: loudness normalization
    when: the mix is too quiet or too loud
    depth: 2
    source: {file: SKILL.md}
",
    ),
    (
        "complexity-sweep",
        "Reduce function complexity.",
        "triggers:
  - phrase: cyclomatic score
    when: the analyzer flags a function
    depth: 0
    source: {file: SKILL.md}
skill_links:
  - type: depends_on
    target: code-analysis
    reason: the sweep reads the analyzer report
",
    ),
    (
        "code-analysis",
        "Run the static analyzer and collect metrics.",
        "triggers: []
",
    ),
    (
        "code-review",
        "Review code changes for bugs and style.",
        "triggers:
  - phrase: review a pull request
    when: a pull request is ready
    depth: 0
    source: {file: SKILL.md}
",
    ),
];

const SEARCH_TEAMMATES: [(&str, &str); 3] = [
    ("audio-dev", "skills: [audio-review]\n"),
    ("sweeper", "skills: [complexity-sweep, code-analysis]\n"),
    (
        "reviewer",
        "skills: [audio-review]\navailable_skills: [code-review]\nskills_when:\n  \"*.godot\": [complexity-sweep]\n",
    ),
];

const SEARCH_BENCHMARK: [(&str, &[&str]); 4] = [
    (
        "the mix is too quiet after the last change",
        &["audio-review"],
    ),
    (
        "loudness normalization of the menu music",
        &["audio-review"],
    ),
    (
        "reduce the cyclomatic score of the parser",
        &["complexity-sweep", "code-analysis"],
    ),
    ("review a pull request for style", &["code-review"]),
];

struct SearchFixture {
    world: World,
    skills: PathBuf,
    teammates: PathBuf,
}

impl SearchFixture {
    fn new() -> SearchFixture {
        let world = World::new();
        let f = SearchFixture {
            skills: world.root.join("search-skills"),
            teammates: world.root.join("search-teammates"),
            world,
        };
        std::fs::create_dir_all(&f.teammates).unwrap();
        for (id, description, body) in SEARCH_SKILLS {
            f.write_skill(id, description, body);
        }
        for (name, front) in SEARCH_TEAMMATES {
            std::fs::write(
                f.teammates.join(format!("{name}.md")),
                format!("---\nname: {name}\nbrief_description: A search teammate.\nagent: claude\nmodel: opus\n{front}---\nbody\n"),
            )
            .unwrap();
        }
        f
    }

    fn write_skill(&self, id: &str, description: &str, body: &str) {
        let dir = self.skills.join(id);
        std::fs::create_dir_all(dir.join("graph")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {id}\ndescription: {description}\n---\n# {id}\n"),
        )
        .unwrap();
        let digest = horch_core::skills::catalog::content_digest_dir(&dir)
            .unwrap()
            .hex();
        std::fs::write(
            dir.join("graph/logic.yaml"),
            format!("schema_version: 1\nskill: {id}\nsource_digest: {digest}\nkind: procedure\ncategory: general\nintent: The {id} work.\n{body}"),
        )
        .unwrap();
    }

    fn run(&self, query: &str, args: &[&str]) -> Output {
        let mut all = vec!["skills", "search", query];
        all.extend_from_slice(args);
        all.extend_from_slice(&[
            "--skills-dir",
            self.skills.to_str().unwrap(),
            "--teammates-dir",
            self.teammates.to_str().unwrap(),
        ]);
        self.world
            .command(&all, Path::new("/nonexistent"))
            .output()
            .unwrap()
    }

    fn json(&self, query: &str, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        all.push("--json");
        let out = self.run(query, &all);
        assert!(out.status.success(), "{}", text(&out));
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn top_ids(v: &Value, key: &str, field: &str) -> Vec<String> {
    v[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h[field].as_str().unwrap().to_owned())
        .collect()
}

fn skill_lines(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .skip_while(|l| !l.starts_with("skills ("))
        .skip(1)
        .take_while(|l| !l.starts_with("teammates ("))
        .collect()
}

fn assert_json_hits(v: &Value, query: &str, expected: &[&str]) {
    let ids = top_ids(v, "skills", "id");
    for want in expected {
        let at = ids.iter().position(|id| id == want);
        assert!(
            at.is_some_and(|at| at < 3),
            "{query}: {want} not in top 3 of {ids:?}"
        );
    }
    for hit in v["skills"].as_array().unwrap() {
        assert!(!hit["reason"].as_str().unwrap().is_empty(), "{hit}");
        assert_eq!(
            keys(&hit["components"]),
            ["graph", "lexical", "persona", "project", "specificity"]
        );
        assert_eq!(
            hit["node"],
            format!("skill:{}", hit["id"].as_str().unwrap())
        );
    }
}

fn assert_text_hits(stdout: &str, query: &str, expected: &[&str]) {
    let lines = skill_lines(stdout);
    for want in expected {
        let found = lines
            .iter()
            .take(3)
            .any(|l| l.split_whitespace().nth(1) == Some(*want));
        assert!(found, "{query}: {want} not in the top 3 of\n{stdout}");
    }
    for line in lines {
        assert!(line.split_whitespace().count() > 3, "no reason: {line}");
    }
}

#[test]
fn skills_search_ranks_the_benchmark_corpus_in_text_and_json() {
    let f = SearchFixture::new();
    for (query, expected) in SEARCH_BENCHMARK {
        let out = f.run(query, &[]);
        assert!(out.status.success(), "{}", text(&out));
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert_text_hits(&stdout, query, expected);
        assert_eq!(stdout.as_bytes(), f.run(query, &[]).stdout.as_slice());
        assert_json_hits(&f.json(query, &[]), query, expected);
    }
}

#[test]
fn skills_search_names_the_deep_branch_and_the_teammate() {
    let f = SearchFixture::new();
    let v = f.json("the mix is too quiet", &[]);
    let reason = v["skills"][0]["reason"].as_str().unwrap();
    assert!(
        reason.contains("loudness normalization") && reason.contains("depth 2"),
        "{reason}"
    );
    assert_eq!(v["teammates"][0]["node"], "teammate:audio-dev");
}

#[test]
fn skills_search_takes_persona_project_and_limit() {
    let f = SearchFixture::new();
    let plain = f.json("review", &[]);
    assert_eq!(plain["skills"][0]["components"]["persona"], 0.0);
    let persona = f.json("review", &["--persona", "reviewer"]);
    let audio = &persona["skills"][0];
    assert_eq!(audio["id"], "audio-review", "{persona}");
    assert!(audio["reason"]
        .as_str()
        .unwrap()
        .contains("persona reviewer"));

    let project = f.world.root.join("game");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("main.godot"), "").unwrap();
    let v = f.json("function", &["--project", project.to_str().unwrap()]);
    let sweep = &v["skills"][0];
    assert_eq!(sweep["id"], "complexity-sweep", "{v}");
    assert!(
        sweep["components"]["project"].as_f64().unwrap() > 0.0,
        "{v}"
    );
    assert!(sweep["reason"].as_str().unwrap().contains("*.godot"));

    let limited = f.json("review", &["--limit", "1"]);
    assert_eq!(limited["skills"].as_array().unwrap().len(), 1);
}

#[test]
fn skills_search_refuses_an_unknown_persona() {
    let f = SearchFixture::new();
    let out = f.run("review", &["--persona", "nobody"]);
    assert!(!out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("nobody"), "{}", text(&out));
}

#[test]
fn skills_search_warns_on_a_teammate_file_that_does_not_parse_and_ranks_the_others() {
    let f = SearchFixture::new();
    let broken = f.teammates.join("sound-engineer.md");
    std::fs::write(
        &broken,
        "---\nname: sound-engineer\nskills: [audio-review\n---\nbody\n",
    )
    .unwrap();
    let out = f.run("the mix is too quiet", &[]);
    assert!(out.status.success(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    let warnings: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("warning: "))
        .collect();
    assert_eq!(warnings.len(), 1, "{stderr}");
    assert!(
        warnings[0].contains(&broken.display().to_string()),
        "{stderr}"
    );
    let v = f.json("the mix is too quiet", &[]);
    assert_eq!(
        top_ids(&v, "teammates", "name"),
        ["audio-dev", "reviewer"],
        "{v}"
    );
}

#[test]
fn skills_search_reads_the_installed_catalog_and_roster_by_default() {
    let w = World::new();
    let out = w.horch(&[
        "skills",
        "search",
        "regression test before implementing",
        "--json",
    ]);
    let v: Value = serde_json::from_str(&out).unwrap();
    let ids = top_ids(&v, "skills", "id");
    assert!(ids.iter().take(3).any(|id| id == "tdd"), "{ids:?}");
    assert!(!v["teammates"].as_array().unwrap().is_empty(), "{v}");
}
