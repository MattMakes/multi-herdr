#[path = "skills_catalog/activation.rs"]
mod activation;
#[path = "skills_catalog/books.rs"]
mod books;
#[path = "skills_catalog/budget.rs"]
mod budget;
#[path = "skills_catalog/operator_skills.rs"]
mod operator_skills;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use horch_core::ids::SkillId;
use horch_core::roster::{Roster, Teammate};
use horch_core::skills::catalog::{content_digest_dir, is_graph_path, parse_copied, Copied};
use horch_core::skills::{
    CatalogSource, SkillActivationPlan, SkillCatalog, SkillResolution, SupportCheck,
    BUNDLED_SKILL_EXECUTABLES, BUNDLED_SKILL_FILES,
};
use horch_marketplace::LockEntry;

const ANY_AGENT: SupportCheck = |_| Ok(());

fn resolve(base: &SkillCatalog, t: &Teammate) -> anyhow::Result<SkillResolution> {
    SkillResolution::read(base.clone(), Some(t), None, ANY_AGENT)
}

fn plan_for(t: &Teammate, base: &SkillCatalog) -> anyhow::Result<SkillActivationPlan> {
    resolve(base, t)?.plan(t)
}

const REPO_ORIGINAL: &[&str] = &[
    "addictive-game-design-review",
    "agent-evaluation",
    "api-contracts",
    "app-recreate",
    "apple-hig-guide",
    "architecture-review",
    "audio-review",
    "blender-3d-print",
    "blender-baking",
    "blender-modeling",
    "blender-rigging",
    "blender-ue-pipeline",
    "book-37signals-way",
    "book-blue-ocean-strategy",
    "book-brand-story-messaging",
    "book-clean-architecture",
    "book-clean-code",
    "book-cold-start-problem",
    "book-continuous-discovery",
    "book-cro-methodology",
    "book-crossing-the-chasm",
    "book-ddia-systems",
    "book-design-everyday-things",
    "book-good-strategy-bad-strategy",
    "book-high-perf-browser",
    "book-hooked-ux",
    "book-inspired-product",
    "book-jobs-to-be-done",
    "book-lean-analytics",
    "book-lean-startup",
    "book-lean-ux",
    "book-made-to-stick",
    "book-microinteractions",
    "book-mom-test",
    "book-monetizing-innovation",
    "book-obviously-awesome",
    "book-pragmatic-programmer",
    "book-refactoring-patterns",
    "book-refactoring-ui",
    "book-release-it",
    "book-software-design-philosophy",
    "book-team-topologies",
    "book-tiny-habits",
    "book-ux-heuristics",
    "book-web-typography",
    "cargo-mutants",
    "change-impact-map",
    "characterization-tests",
    "ci-triage",
    "code-standard",
    "comment-pruning",
    "complexity-sweep",
    "creative-council",
    "data-migrations",
    "ddd-balance",
    "decision-options",
    "dev-docs-style",
    "drift-audit",
    "finish-gate-review",
    "game-highlight-reel",
    "game-juice",
    "game-overhaul-brief",
    "godot-build-verify",
    "godot-combat-system",
    "godot-cutscenes",
    "godot-debug-levers",
    "godot-dimension-port",
    "godot-economy-system",
    "godot-gameplay-loops",
    "godot-genre-blueprints",
    "godot-hfr-hunt",
    "godot-language-choice",
    "godot-library",
    "godot-project-context",
    "godot-quest-system",
    "godot-save-security",
    "godot-scene-files",
    "godot-sound-design",
    "godot-version-migration",
    "grill",
    "hark",
    "incident-runbooks",
    "incremental-game-design",
    "make-videos",
    "mutation-testing",
    "one-page-design",
    "orchestrate",
    "patch-around-audit",
    "perf-triage",
    "pixel-vfx",
    "pixel-vfx-library",
    "product-requirements",
    "property-testing",
    "retro",
    "rust-async",
    "rust-cargo-workspace",
    "rust-error-handling",
    "rust-fuzz",
    "rust-perf",
    "rust-testing",
    "rust-unsafe-review",
    "safe-swap",
    "schema-design-graph",
    "schema-design-nosql",
    "schema-design-relational",
    "seams-and-dependency-breaking",
    "service-observability",
    "ship-run",
    "slide-deck",
    "sound-sourcing",
    "system-design",
    "test-oracle-audit",
    "threat-model",
    "ue-build-verify",
    "ue-editor-scripting",
    "ui-prop-tester",
    "ui-refine",
    "video-art-motion",
    "video-audio",
    "video-capture",
    "video-character",
    "video-direction",
    "video-manim",
    "video-motion",
    "video-motion-craft",
    "video-motion-match",
    "video-motion-styles",
    "video-plates",
    "video-produce",
    "video-qa",
    "video-render",
    "video-storyboard",
    "video-webgl",
    "web-accessibility-audit",
    "web-discoverability",
    "web-platform-guides",
    "wf-architecture-optimization",
    "wf-create-app",
    "wf-create-website",
    "wf-design-code-architecture",
    "wf-improve-app",
    "wf-improve-code-quality",
    "wf-improve-website",
    "wf-release-readiness",
    "wf-remove-technical-debt",
    "wf-trust-the-tests",
];

const MAX_SKILL_MD_BYTES: usize = 12 * 1024;
const MAX_SKILL_DIR_BYTES: usize = 160 * 1024;

const ALLOWED_LICENCE_FILES: &[&str] = &["ddd-orchestrate/scripts/vendor/elkjs/LICENSE"];

fn repo_roster() -> Roster {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
    Roster::load_layered(None, None, Some(dir.to_str().unwrap())).unwrap()
}

fn skills_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills")
}

fn skills_on_disk() -> BTreeSet<String> {
    std::fs::read_dir(skills_dir())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().join("SKILL.md").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

fn readme_row(line: &str) -> Option<(&str, &str)> {
    let (name, rest) = line.strip_prefix("| [")?.split_once("](")?;
    let kind = rest.strip_prefix(name)?.strip_prefix("/SKILL.md) | ")?;
    Some((name, kind.split(" |").next()?))
}

fn roster_with(t: Teammate, home: Option<&Path>) -> Roster {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
    let mut roster = Roster::load_layered(home, None, Some(dir.to_str().unwrap())).unwrap();
    match home {
        Some(home) => crate::common::insert_user_teammate(&mut roster, home, t),
        None => crate::common::insert_teammate(&mut roster, t),
    }
    roster
}

fn check_problems(t: Teammate, home: Option<&Path>) -> Vec<String> {
    let who = t.name.clone();
    roster_with(t, home)
        .check()
        .into_iter()
        .filter(|p| p.contains(&who))
        .collect()
}

fn probe() -> Teammate {
    Teammate {
        name: "probe".into(),
        ..repo_roster().require("backend-developer").unwrap().clone()
    }
}

fn operator_skill(dir: &Path, name: &str, body: &str) {
    let skill = dir.join(name);
    std::fs::create_dir_all(skill.join("references")).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Operator probe skill {name}.\n---\n{body}\n"),
    )
    .unwrap();
    std::fs::write(skill.join("references/notes.md"), "notes\n").unwrap();
}

fn operator(dir: &str, names: &[&str]) -> Option<horch_core::roster::OperatorSkills> {
    Some(horch_core::roster::OperatorSkills {
        dir: dir.into(),
        names: names.iter().map(|n| (*n).to_owned()).collect(),
    })
}

fn is_hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn lock_entry(id: &str, source: &str, version: &str) -> LockEntry {
    LockEntry {
        id: id.into(),
        source: source.into(),
        requested_revision: Some("v1".into()),
        resolved_commit: Some("ab".repeat(20)),
        version: version.into(),
        digest: format!("sha256:{}", "cd".repeat(32)),
        installed_at: "2026-10-02T12:00:00Z".into(),
    }
}

#[test]
fn skl_01_bundled_catalog_versions_and_digests() {
    let catalog = SkillCatalog::bundled().unwrap();
    assert_eq!(catalog, SkillCatalog::bundled().unwrap(), "stable digests");

    let in_catalog: BTreeSet<String> = catalog.entries().map(|e| e.id.to_string()).collect();
    assert_eq!(in_catalog, skills_on_disk());

    let tmp = tempfile::tempdir().unwrap();
    for entry in catalog.entries() {
        let id = entry.id.as_str();
        let short = entry.version.0.strip_prefix("bundled+").unwrap();
        assert_eq!(short.len(), 12, "{id}: {}", entry.version);
        assert!(is_hex(short), "{id}: {}", entry.version);
        assert_eq!(short, entry.digest.short12(), "{id}");
        assert_eq!(entry.source, CatalogSource::Bundled);
        assert_eq!(entry.source_label(), "bundled");
        assert!(!entry.description.trim().is_empty(), "{id}");

        if BUNDLED_SKILL_EXECUTABLES
            .iter()
            .any(|p| p.starts_with(&format!("{id}/")))
        {
            continue;
        }
        let dir = tmp.path().join(id);
        for (path, bytes) in BUNDLED_SKILL_FILES {
            if let Some(rel) = path.strip_prefix(&format!("{id}/")) {
                let target = dir.join(rel);
                std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                std::fs::write(target, bytes).unwrap();
            }
        }
        assert_eq!(
            horch_marketplace::integrity::tree_digest(&dir).unwrap(),
            entry.digest.to_string(),
            "{id}"
        );
    }
}

fn origin_problem(id: &str, entry: Option<&Copied>, kind: Option<&str>) -> Option<&'static str> {
    let copied = entry.is_some_and(|c| !c.copied_files.is_empty());
    let own_row = kind.is_some_and(|k| k.starts_with("own text"));
    let empty_entry = entry.is_some_and(|c| !copied && c.budget_exempt.is_none());
    if entry.is_some_and(|c| c.verbatim) && !copied {
        Some("the entry is verbatim and lists no copied file")
    } else if REPO_ORIGINAL.contains(&id) && copied {
        Some("REPO_ORIGINAL says own text, and the entry lists copied files")
    } else if empty_entry && !REPO_ORIGINAL.contains(&id) {
        Some("the entry lists no copied file: list the files, or delete the entry of an own-text skill")
    } else if copied && (kind.is_none() || own_row) {
        Some("the entry lists copied files: give the skill a README row with its kind")
    } else if !copied && kind.is_some() && !own_row {
        Some("the README row says that the skill is a copy, and no entry lists its copied files")
    } else {
        None
    }
}

#[test]
fn skills_origin_problem_finds_each_wrong_declaration() {
    let entry = |json: &str| {
        let text = format!(r#"{{"skills": [{{"name": "s", {json}}}]}}"#);
        parse_copied(&text).unwrap().remove("s")
    };
    let files = entry(r#""copied_files": ["SKILL.md"]"#);
    let empty = entry(r#""copied_files": []"#);
    let verbatim = entry(r#""copied_files": [], "verbatim": true"#);
    let exempt = entry(r#""copied_files": [], "budget_exempt": "a big table""#);
    let own = Some("own text (clean-room)");
    let found = |id: &str, entry: &Option<Copied>, kind| origin_problem(id, entry.as_ref(), kind);

    assert_eq!(found("new", &None, None), None);
    assert_eq!(found("new", &exempt, None), None);
    assert_eq!(found("new", &files, Some("adapted")), None);
    assert_eq!(found("grill", &empty, own), None);

    for (id, entry, kind, part) in [
        ("new", &None, Some("adapted"), "no entry lists"),
        ("new", &empty, None, "delete the entry"),
        ("new", &files, None, "README row with its kind"),
        ("new", &files, own, "README row with its kind"),
        (
            "new",
            &verbatim,
            Some("verbatim"),
            "is verbatim and lists no",
        ),
        (
            "grill",
            &files,
            Some("adapted"),
            "REPO_ORIGINAL says own text",
        ),
    ] {
        let problem = found(id, entry, kind).unwrap_or_default();
        assert!(
            problem.contains(part),
            "{id} {entry:?} {kind:?}: {problem:?}"
        );
    }
}

#[test]
fn skills_origin_agrees_in_copied_json_and_the_readme() {
    let raw = std::fs::read_to_string(skills_dir().join("copied.json")).unwrap();
    let copied = parse_copied(&raw).unwrap();
    let readme = std::fs::read_to_string(skills_dir().join("README.md")).unwrap();
    let kinds: BTreeMap<&str, &str> = readme.lines().filter_map(readme_row).collect();
    let problems: Vec<String> = skills_on_disk()
        .iter()
        .filter_map(|id| {
            let problem = origin_problem(id, copied.get(id), kinds.get(id.as_str()).copied())?;
            Some(format!("{id}: {problem}"))
        })
        .collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

fn write_bundled_skill(dir: &Path, id: &str) {
    let prefix = format!("{id}/");
    for (path, bytes) in BUNDLED_SKILL_FILES {
        let Some(rel) = path.strip_prefix(&prefix) else {
            continue;
        };
        let target = dir.join(rel);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, bytes).unwrap();
        #[cfg(unix)]
        if BUNDLED_SKILL_EXECUTABLES.contains(path) {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

#[test]
fn skills_content_digest_is_the_tree_digest_without_the_graph_folder() {
    let catalog = SkillCatalog::bundled().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for entry in catalog.entries() {
        let id = entry.id.as_str();
        let dir = tmp.path().join(id);
        write_bundled_skill(&dir, id);
        assert_eq!(
            content_digest_dir(&dir).unwrap(),
            entry.content_digest,
            "{id}"
        );
    }

    let dir = tmp.path().join("tdd");
    let before = content_digest_dir(&dir).unwrap();
    let full = horch_marketplace::integrity::tree_digest(&dir).unwrap();
    std::fs::create_dir_all(dir.join("graph")).unwrap();
    std::fs::write(dir.join("graph/logic.yaml"), "nodes: []\n").unwrap();
    assert_eq!(content_digest_dir(&dir).unwrap(), before);
    assert_ne!(
        horch_marketplace::integrity::tree_digest(&dir).unwrap(),
        full
    );

    std::fs::write(dir.join("SKILL.md"), "changed\n").unwrap();
    assert_ne!(content_digest_dir(&dir).unwrap(), before);
}

#[test]
fn skills_graph_path_is_the_graph_folder_only() {
    assert!(is_graph_path("graph/logic.yaml"));
    assert!(is_graph_path("graph/nested/x.md"));
    assert!(!is_graph_path("graph.md"));
    assert!(!is_graph_path("references/graph/x.md"));
    assert!(!is_graph_path("SKILL.md"));
}

#[test]
fn skills_copied_parses() {
    let text = r#"{
      "skills": [
        {"name": "copy", "copied_files": ["SKILL.md", "references/a.md"], "verbatim": true},
        {"name": "part", "copied_files": ["SKILL.md"]},
        {"name": "own", "copied_files": []}
      ]
    }"#;
    let parsed = parse_copied(text).unwrap();
    assert_eq!(parsed["copy"].copied_files, ["SKILL.md", "references/a.md"]);
    assert!(parsed["copy"].verbatim);
    assert!(!parsed["part"].verbatim, "verbatim defaults to false");
    assert!(parsed["own"].copied_files.is_empty());

    for bad in ["../x.md", "/abs.md", ""] {
        let text = text.replace("references/a.md", bad);
        assert!(parse_copied(&text).is_err(), "{bad:?}");
    }
    let unknown = text.replace(r#""verbatim": true"#, r#""verbatim": true, "extra": 1"#);
    assert!(parse_copied(&unknown).is_err());
    let dup = text.replace(r#""name": "own""#, r#""name": "part""#);
    assert!(parse_copied(&dup).is_err());

    assert_eq!(parsed["part"].budget_exempt, None);
    let part = r#"{"name": "part", "copied_files": ["SKILL.md"]}"#;
    let exempt = |field: &str| text.replace(part, &part.replace('}', &format!(", {field}}}")));
    let ok = parse_copied(&exempt(r#""budget_exempt": "combined upstream base""#)).unwrap();
    assert_eq!(
        ok["part"].budget_exempt.as_deref(),
        Some("combined upstream base")
    );
    assert!(parse_copied(&exempt(r#""budget_exempt": " ""#)).is_err());
    let both = text.replace(
        r#""verbatim": true"#,
        r#""verbatim": true, "budget_exempt": "x""#,
    );
    assert!(parse_copied(&both).is_err());
}

#[test]
fn skills_verbatim_lists_every_file() {
    let catalog = SkillCatalog::bundled().unwrap();
    let mut verbatim = 0;
    for entry in catalog.entries() {
        let Some(c) = entry.copied.as_ref().filter(|c| c.verbatim) else {
            continue;
        };
        verbatim += 1;
        let strays = verbatim_strays(entry.id.as_str(), c, BUNDLED_SKILL_FILES);
        assert!(
            strays.is_empty(),
            "verbatim skill holds files that are not in copied_files: {strays:?}"
        );
    }
    assert!(verbatim > 0);
}

fn verbatim_strays(id: &str, copied: &Copied, files: &[(&str, &[u8])]) -> Vec<String> {
    let prefix = format!("{id}/");
    files
        .iter()
        .filter_map(|(path, _)| path.strip_prefix(&prefix))
        .filter(|rel| !is_graph_path(rel))
        .filter(|rel| !copied.copied_files.iter().any(|f| f == rel))
        .map(|rel| format!("{prefix}{rel}"))
        .collect()
}

#[test]
fn skills_verbatim_ignores_the_graph_folder() {
    let copied = Copied {
        copied_files: vec!["SKILL.md".into()],
        verbatim: true,
        budget_exempt: None,
    };
    let files: [(&str, &[u8]); 3] = [
        ("demo/SKILL.md", b"body"),
        ("demo/graph/logic.yaml", b"nodes: []"),
        ("other/SKILL.md", b"body"),
    ];
    assert!(verbatim_strays("demo", &copied, &files).is_empty());
    let with_stray: [(&str, &[u8]); 3] = [
        ("demo/SKILL.md", b"body"),
        ("demo/graph/logic.yaml", b"nodes: []"),
        ("demo/references/extra.md", b"extra"),
    ];
    assert_eq!(
        verbatim_strays("demo", &copied, &with_stray),
        ["demo/references/extra.md"]
    );
}

#[test]
fn skills_own_reference_files_are_named_in_their_skill() {
    let catalog = SkillCatalog::bundled().unwrap();
    let mut unnamed = Vec::new();
    for entry in catalog.entries() {
        let prefix = format!("{}/", entry.id);
        let files: Vec<(&str, String)> = BUNDLED_SKILL_FILES
            .iter()
            .filter_map(|&(path, bytes)| {
                let rel = path.strip_prefix(&prefix)?;
                Some((rel, String::from_utf8_lossy(bytes).into_owned()))
            })
            .collect();
        let copied = entry.copied.as_ref();
        for (rel, _) in &files {
            let own = !copied.is_some_and(|c| c.copied_files.iter().any(|f| f == rel));
            if !own || !rel.starts_with("references/") || !rel.ends_with(".md") {
                continue;
            }
            let path = Path::new(rel);
            let name = path.file_name().unwrap().to_string_lossy();
            let folder = format!("{}/", path.parent().unwrap().to_string_lossy());
            let named = files.iter().any(|(other, text)| {
                other != rel
                    && (text.contains(&*name)
                        || (folder != "references/" && text.contains(&folder)))
            });
            if !named {
                unnamed.push(format!("{prefix}{rel}"));
            }
        }
    }
    assert!(
        unnamed.is_empty(),
        "no file of its skill names these reference files, so no agent is told to read them: {unnamed:#?}"
    );
}

#[test]
fn skills_bundled_no_licence_files() {
    for (path, _) in BUNDLED_SKILL_FILES {
        if ALLOWED_LICENCE_FILES.contains(path) {
            continue;
        }
        let name = path.rsplit('/').next().unwrap().to_ascii_uppercase();
        assert!(
            !["LICENSE", "LICENCE", "NOTICE", "COPYING"]
                .iter()
                .any(|p| name.starts_with(p)),
            "{path}"
        );
    }
}

#[test]
fn skills_copied_sorted_by_name() {
    let raw = std::fs::read_to_string(skills_dir().join("copied.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let names: Vec<&str> = doc["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "copied.json skills are not sorted by name");
}

#[test]
fn skills_readme_tables_sorted_one_row_per_skill() {
    let readme = std::fs::read_to_string(skills_dir().join("README.md")).unwrap();
    let mut section = "";
    let mut table: Vec<&str> = Vec::new();
    let mut all: Vec<&str> = Vec::new();
    let check = |section: &str, table: &mut Vec<&str>| {
        if section != "Source mapping" {
            let mut sorted = table.clone();
            sorted.sort_unstable();
            assert_eq!(
                *table, sorted,
                "README table under '{section}' is not sorted"
            );
        }
        table.clear();
    };
    for line in readme.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            check(section, &mut table);
            section = h;
        }
        match readme_row(line) {
            Some((n, _)) => {
                table.push(n);
                all.push(n);
            }
            None => check(section, &mut table),
        }
    }
    check(section, &mut table);

    let mut listed: Vec<String> = all.iter().map(|s| s.to_string()).collect();
    listed.sort();
    let unique: BTreeSet<String> = listed.iter().cloned().collect();
    assert_eq!(
        listed.len(),
        unique.len(),
        "a skill has more than one README row"
    );
    let on_disk = skills_on_disk();
    let gone: Vec<&String> = unique.difference(&on_disk).collect();
    assert!(gone.is_empty(), "README rows of no bundled skill: {gone:?}");
}

#[test]
fn skills_bundled_skip_dotfiles() {
    assert!(skills_dir().join(".dotfile-fixture").is_file());
    for (path, _) in BUNDLED_SKILL_FILES {
        assert!(
            !path.split('/').any(|part| part.starts_with('.')),
            "{path} is a dotfile"
        );
    }
}

#[test]
fn skl_01_lock_entries_merge_by_the_override_rule() {
    let bundled = SkillCatalog::bundled().unwrap();
    let tdd = SkillId::new("tdd").unwrap();
    let merged = bundled
        .clone()
        .with_lock(&[
            lock_entry("tdd", "bundled:tdd", "bundled+000000000000"),
            lock_entry("debug", "https://example.com/r.git", "git+abababababab"),
            lock_entry("fresh", "https://example.com/r.git", "git+abababababab"),
        ])
        .unwrap();
    assert_eq!(merged.get(&tdd), bundled.get(&tdd));
    let debug = merged.lookup("debug").unwrap();
    assert_eq!(debug.version.0, "git+abababababab");
    assert_eq!(
        debug.source_label(),
        format!("https://example.com/r.git@{}", "ab".repeat(20))
    );
    assert!(matches!(debug.source, CatalogSource::Marketplace { .. }));
    assert!(merged.lookup("fresh").is_some());
    assert_eq!(merged.len(), bundled.len() + 1);

    for bad in [
        lock_entry("../escape", "https://example.com/r.git", "git+abababababab"),
        lock_entry("ok", "https://example.com/r.git", ""),
        LockEntry {
            digest: "md5:00".into(),
            ..lock_entry("ok", "https://example.com/r.git", "git+abababababab")
        },
    ] {
        assert!(bundled.clone().with_lock(&[bad]).is_err());
    }
}

#[test]
fn bundled_catalog_is_the_same_on_every_call() {
    let first = SkillCatalog::bundled().unwrap();
    let second = SkillCatalog::bundled().unwrap();
    assert!(!first.is_empty());
    assert_eq!(first, second);
}
