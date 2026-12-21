use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use horch_core::harness::HarnessKind;
use horch_core::ids::SkillId;
use horch_core::roster::{Phase, Roster, Teammate};
use horch_core::skills::catalog::{content_digest_dir, is_graph_path, parse_copied, Copied};
use horch_core::skills::{
    self, briefing, BriefingContext, CatalogSource, InvocationPolicy, MaterializedSkills,
    SkillActivationPlan, SkillCatalog, SkillResolution, SupportCheck, BUNDLED_SKILL_EXECUTABLES,
    BUNDLED_SKILL_FILES,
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

const PHASES: [Option<Phase>; 5] = [
    None,
    Some(Phase::Research),
    Some(Phase::Plan),
    Some(Phase::Implementation),
    Some(Phase::Validation),
];

fn repo_roster() -> Roster {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
    Roster::load_layered(None, None, Some(dir.to_str().unwrap())).unwrap()
}

fn skills_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills")
}

fn oracles() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/oracles/skills")
}

fn a0_names() -> BTreeSet<String> {
    std::fs::read_dir(oracles())
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().to_string_lossy().into_owned();
            name.strip_suffix("-research.txt").map(str::to_string)
        })
        .collect()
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

    let on_disk: BTreeSet<String> = std::fs::read_dir(skills_dir())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().join("SKILL.md").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let in_catalog: BTreeSet<String> = catalog.entries().map(|e| e.id.to_string()).collect();
    assert_eq!(in_catalog, on_disk);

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

        let c = entry.copied.as_ref().unwrap_or_else(|| panic!("{id}"));
        if REPO_ORIGINAL.contains(&id) {
            assert!(c.copied_files.is_empty(), "{id}");
            assert!(!c.verbatim, "{id}");
        } else {
            assert!(!c.copied_files.is_empty(), "{id}");
        }
    }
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

const MAX_SKILL_MD_BYTES: usize = 12 * 1024;
const MAX_SKILL_DIR_BYTES: usize = 160 * 1024;

fn budget_exempt() -> BTreeSet<String> {
    let catalog = SkillCatalog::bundled().unwrap();
    catalog
        .entries()
        .filter(|e| {
            e.copied
                .as_ref()
                .is_some_and(|c| c.verbatim || c.budget_exempt.is_some())
        })
        .map(|e| e.id.to_string())
        .collect()
}

fn skill_sizes<'a>(files: &[(&'a str, &[u8])]) -> BTreeMap<&'a str, (usize, usize)> {
    let mut sizes: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (path, bytes) in files {
        let Some((id, rel)) = path.split_once('/') else {
            continue;
        };
        if is_graph_path(rel) {
            continue;
        }
        let size = sizes.entry(id).or_default();
        size.1 += bytes.len();
        if rel == "SKILL.md" {
            size.0 = bytes.len();
        }
    }
    sizes
}

#[test]
fn skills_budget_exempt_only_over_budget() {
    let catalog = SkillCatalog::bundled().unwrap();
    let sizes = skill_sizes(BUNDLED_SKILL_FILES);
    for entry in catalog.entries() {
        if entry
            .copied
            .as_ref()
            .is_some_and(|c| c.budget_exempt.is_some())
        {
            let (md, dir) = sizes[entry.id.as_str()];
            assert!(
                md > MAX_SKILL_MD_BYTES || dir > MAX_SKILL_DIR_BYTES,
                "{}: within the budget ({md} / {dir} bytes); drop budget_exempt",
                entry.id
            );
        }
    }
}

#[test]
fn skills_bundled_size_budget() {
    let exempt = budget_exempt();
    for (id, (md, total)) in skill_sizes(BUNDLED_SKILL_FILES) {
        if !exempt.contains(id) {
            assert!(md <= MAX_SKILL_MD_BYTES, "{id}/SKILL.md: {md} bytes");
            assert!(total <= MAX_SKILL_DIR_BYTES, "{id}: {total} bytes");
        }
    }
}

#[test]
fn skills_size_budget_ignores_the_graph_folder() {
    let big = vec![b'x'; MAX_SKILL_DIR_BYTES + 1];
    let files: [(&str, &[u8]); 3] = [
        ("demo/SKILL.md", b"body"),
        ("demo/graph/logic.yaml", &big),
        ("demo/references/a.md", b"refs"),
    ];
    assert_eq!(skill_sizes(&files)["demo"], (4, 8));
}

const EXEMPT_FROM_TEXT_ONLY: &[&str] = &[
    "app-recreate",
    "blender-3d-print",
    "blender-addon-development",
    "blender-animation",
    "blender-asset-qa",
    "blender-character-rigging",
    "blender-clothing",
    "blender-core",
    "blender-environment-kits",
    "blender-export-pipelines",
    "blender-facial-shapekeys",
    "blender-game-optimization",
    "blender-geometry-nodes",
    "blender-hair-grooming",
    "blender-hardsurface-modeling",
    "blender-lighting-lookdev",
    "blender-pbr-materials",
    "blender-pipeline-automation",
    "blender-rendering",
    "blender-retopology-uv",
    "blender-scene-setup",
    "blender-sculpting",
    "blender-simulation",
    "blender-stylized-npr",
    "blender-texture-baking",
    "blender-texturing",
    "blender-time-of-day",
    "blender-video-editing",
    "blender-weather-fx",
    "ddd-orchestrate",
    "design-system",
    "hark",
    "humanize-code",
    "incremental-game-design",
    "one-page-design",
    "skill-creator",
    "skill-intake",
    "sound-sourcing",
    "video-audio",
    "video-capture",
    "video-motion",
    "video-motion-match",
    "video-produce",
    "video-qa",
    "video-render",
    "video-storyboard",
    "web-platform-guides",
];

const EXEMPT_FILES: &[&str] = &[
    "game-highlight-reel/scripts/assemble_reel.py",
    "game-highlight-reel/scripts/capture.sh",
    "godot-build-verify/scripts/godot-check.sh",
    "godot-build-verify/scripts/godot-run.sh",
    "godot-debug-levers/references/DebugBoot.gd",
    "godot-debug-levers/references/DebugLevers.gd",
    "godot-hfr-hunt/scripts/hfr_bench.py",
    "godot-visual-verification/scripts/capture.sh",
    "godot-visual-verification/scripts/input_driver.gd",
    "ship-run/scripts/pr_body.sh",
    "ui-prop-tester/scripts/ui-prop-tester",
];

#[test]
fn skills_bundled_text_only() {
    for (path, bytes) in BUNDLED_SKILL_FILES {
        let Some((id, rel)) = path.split_once('/') else {
            continue;
        };
        if EXEMPT_FROM_TEXT_ONLY.contains(&id) || EXEMPT_FILES.contains(path) {
            continue;
        }
        let graph_yaml = is_graph_path(rel) && path.ends_with(".yaml");
        assert!(
            path.ends_with(".md") || path.ends_with(".txt") || graph_yaml,
            "{path}"
        );
        assert!(std::str::from_utf8(bytes).is_ok(), "{path} is not UTF-8");
    }
}

const ALLOWED_LICENCE_FILES: &[&str] = &["ddd-orchestrate/scripts/vendor/elkjs/LICENSE"];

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
        let name = line
            .strip_prefix("| [")
            .and_then(|r| r.split_once("](").map(|(n, _)| n))
            .filter(|n| line.contains(&format!("]({n}/SKILL.md)")));
        match name {
            Some(n) => {
                table.push(n);
                all.push(n);
            }
            None => check(section, &mut table),
        }
    }
    check(section, &mut table);

    let on_disk: BTreeSet<String> = std::fs::read_dir(skills_dir())
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().join("SKILL.md").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let mut listed: Vec<String> = all.iter().map(|s| s.to_string()).collect();
    listed.sort();
    let unique: BTreeSet<String> = listed.iter().cloned().collect();
    assert_eq!(
        listed.len(),
        unique.len(),
        "a skill has more than one README row"
    );
    assert_eq!(unique, on_disk, "README rows and bundled skills differ");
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

fn without_closure<'a>(plan: &'a SkillActivationPlan, t: &Teammate) -> Vec<&'a str> {
    plan.activated
        .iter()
        .filter(|r| {
            r.policy != InvocationPolicy::Offered
                || t.available_skills.iter().any(|a| a == r.id.as_str())
        })
        .map(|r| r.id.as_str())
        .collect()
}

#[test]
fn skl_02_activation_matches_legacy_selection() {
    let catalog = SkillCatalog::bundled().unwrap();
    let roster = repo_roster();
    let mut compared = 0;
    for name in roster.names() {
        for phase in PHASES {
            let mut t = roster.get(name).unwrap().clone();
            t.phase = phase;
            let legacy = skills::selected(&t);
            let plan = plan_for(&t, &catalog);
            match (legacy, plan) {
                (Ok(legacy), Ok(plan)) => {
                    assert_eq!(without_closure(&plan, &t), legacy, "{name} {phase:?}");
                    let all: BTreeSet<&str> = plan
                        .activated
                        .iter()
                        .chain(&plan.available)
                        .map(|r| r.id.as_str())
                        .collect();
                    assert_eq!(all.len(), catalog.len(), "{name} {phase:?}");
                }
                (Err(legacy), Err(plan)) => {
                    assert_eq!(format!("{plan:#}"), format!("{legacy:#}"), "{name}")
                }
                (legacy, plan) => panic!("{name} {phase:?}: {legacy:?} vs {plan:?}"),
            }
            compared += 1;
        }
    }
    assert!(compared >= 33 * PHASES.len(), "{compared}");
}

#[test]
fn skl_03_policy_mapping() {
    let catalog = SkillCatalog::bundled().unwrap();
    let t = Teammate {
        name: "mapper".into(),
        skills: vec!["trace".into(), "tdd".into()],
        phase: Some(Phase::Implementation),
        ..Teammate::default()
    };
    let plan = plan_for(&t, &catalog).unwrap();
    let policy: BTreeMap<&str, InvocationPolicy> = plan
        .activated
        .iter()
        .chain(&plan.available)
        .map(|r| (r.id.as_str(), r.policy))
        .collect();
    assert_eq!(
        plan.activated.len() + plan.available.len(),
        policy.len(),
        "no skill appears twice"
    );
    assert_eq!(policy.len(), catalog.len());
    for (id, want) in [
        ("trace", InvocationPolicy::Explicit),
        ("tdd", InvocationPolicy::Explicit),
        ("execute", InvocationPolicy::Deterministic),
        ("debug", InvocationPolicy::Deterministic),
        ("check", InvocationPolicy::Deterministic),
        ("handoff", InvocationPolicy::Deterministic),
    ] {
        assert_eq!(policy[id], want, "{id}");
    }
    assert!(plan
        .available
        .iter()
        .all(|r| r.policy == InvocationPolicy::Available));
    assert_eq!(
        plan.activated_ids(),
        ["check", "debug", "execute", "handoff", "tdd", "trace"],
        "activated is sorted by id"
    );
    for r in plan.activated.iter().chain(&plan.available) {
        let entry = catalog.get(&r.id).unwrap();
        assert_eq!((&r.version, r.digest), (&entry.version, entry.digest));
    }

    let unphased = Teammate {
        phase: None,
        ..t.clone()
    };
    let plan = plan_for(&unphased, &catalog).unwrap();
    assert_eq!(plan.activated_ids(), ["tdd", "trace"]);

    let json = serde_json::to_string(&plan).unwrap();
    assert!(json.contains(r#""policy":"explicit""#), "{json}");
    assert_eq!(
        serde_json::from_str::<skills::SkillActivationPlan>(&json).unwrap(),
        plan
    );
}

#[test]
fn skl_07_plugin_skills_separate() {
    let catalog = SkillCatalog::bundled().unwrap();
    let plugin_skills: BTreeMap<String, Vec<String>> = [
        ("superpowers".to_string(), vec!["brainstorming".to_string()]),
        ("dev".to_string(), vec!["tdd".to_string()]),
    ]
    .into();
    let t = Teammate {
        name: "plugged".into(),
        agent: HarnessKind::Claude,
        phase: Some(Phase::Plan),
        plugin_skills: plugin_skills.clone(),
        ..Teammate::default()
    };
    let unread = SkillResolution::read(catalog.clone(), None, None, ANY_AGENT).unwrap();
    let plan = unread.plan(&t).unwrap();
    assert_eq!(plan.plugin_skills, plugin_skills);
    assert!(catalog.lookup("brainstorming").is_none());
    let ids: Vec<&str> = plan
        .activated
        .iter()
        .chain(&plan.available)
        .map(|r| r.id.as_str())
        .collect();
    assert!(!ids.contains(&"brainstorming"));
    assert_eq!(ids.len(), catalog.len());
    let tdd = plan.available.iter().find(|r| r.id.as_str() == "tdd");
    assert_eq!(tdd.unwrap().policy, InvocationPolicy::Available);
    assert_eq!(
        plan.activated_ids(),
        ["create-plan", "handoff", "pre-flight"]
    );
    let without = Teammate {
        plugin_skills: BTreeMap::new(),
        ..t.clone()
    };
    let plain = unread.plan(&without).unwrap();
    assert_eq!(
        (&plain.activated, &plain.available),
        (&plan.activated, &plan.available)
    );
}

#[test]
fn bundled_catalog_is_the_same_on_every_call() {
    let first = SkillCatalog::bundled().unwrap();
    let second = SkillCatalog::bundled().unwrap();
    assert!(!first.is_empty());
    assert_eq!(first, second);
}

#[test]
fn skl_07_named_plugin_skills_enter_the_plan_as_plugin_refs() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("code");
    std::fs::create_dir_all(root.join(".claude-plugin")).unwrap();
    std::fs::write(
        root.join(".claude-plugin/plugin.json"),
        r#"{"name":"code"}"#,
    )
    .unwrap();
    for skill in ["review", "tdd", "lint"] {
        let dir = root.join("skills").join(skill);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {skill}\ndescription: Plugin {skill}.\n---\n"),
        )
        .unwrap();
    }
    let t = Teammate {
        name: "plugged".into(),
        agent: HarnessKind::Claude,
        phase: Some(Phase::Plan),
        plugin_dirs: vec![root.to_string_lossy().into_owned()],
        plugin_skills: [(
            "code".to_string(),
            vec!["review".to_string(), "tdd".to_string()],
        )]
        .into(),
        ..Teammate::default()
    };
    let bundled = SkillCatalog::bundled().unwrap();
    let resolved = resolve(&bundled, &t).unwrap();
    let catalog = resolved.catalog();
    assert_eq!(catalog.len(), bundled.len() + 2);
    let entry = catalog.lookup("code:review").unwrap();
    assert!(entry.is_plugin());
    assert_eq!(entry.description, "Plugin review.");
    let digest = horch_marketplace::integrity::tree_digest(&root.join("skills/review")).unwrap();
    assert_eq!(entry.digest.to_string(), digest);
    assert_eq!(
        entry.version.0,
        format!("plugin+{}", &digest["sha256:".len()..][..12])
    );

    let plan = resolved.plan(&t).unwrap();
    let review = plan
        .activated
        .iter()
        .find(|r| r.id.as_str() == "code:review")
        .unwrap();
    assert_eq!(review.policy, InvocationPolicy::Explicit);
    assert_eq!(review.source, "plugin:code@inline");
    assert_eq!(
        plan.activated_ids(),
        [
            "code:review",
            "code:tdd",
            "create-plan",
            "handoff",
            "pre-flight"
        ]
    );
    let all: Vec<&str> = plan
        .activated
        .iter()
        .chain(&plan.available)
        .map(|r| r.id.as_str())
        .collect();
    assert!(!all.contains(&"code:lint"), "{all:?}");
    let tdd = plan.available.iter().find(|r| r.id.as_str() == "tdd");
    assert_eq!(tdd.unwrap().policy, InvocationPolicy::Available);

    for other in [
        Teammate {
            agent: HarnessKind::Codex,
            ..t.clone()
        },
        Teammate {
            disable_skills: true,
            ..t.clone()
        },
    ] {
        let c = resolve(&bundled, &other).unwrap();
        assert_eq!(c.catalog().len(), bundled.len());
    }
    let missing = Teammate {
        plugin_dirs: Vec::new(),
        ..t.clone()
    };
    let err = format!("{:#}", resolve(&bundled, &missing).unwrap_err());
    assert!(err.contains("plugin 'code' is neither"), "{err}");
}

fn without_outside_sentence(text: &str) -> String {
    const START: &str = " Your skills name ";
    const END: &str = " only when your step needs it.";
    match text.find(START) {
        None => text.to_string(),
        Some(i) => {
            let end = i + text[i..].find(END).expect("the sentence ends") + END.len();
            format!("{}{}", &text[..i], &text[end..])
        }
    }
}

#[test]
fn skl_08_briefing_matches_baseline_modulo_path() {
    let catalog = SkillCatalog::bundled().unwrap();
    let roster = repo_roster();
    let tmp = tempfile::tempdir().unwrap();
    let mut compared = 0;
    let a0 = a0_names();
    for name in roster.names() {
        if !a0.contains(name) {
            continue;
        }
        for phase in PHASES.into_iter().flatten() {
            let mut t = roster.get(name).unwrap().clone();
            t.phase = Some(phase);
            let execution = format!("{name}-{phase}");
            let text = match plan_for(&t, &catalog) {
                Err(e) => format!("ERROR: {e:#}\n"),
                Ok(plan) => {
                    assert!(plan.plugin_skills.is_empty(), "{name}");
                    match MaterializedSkills::materialize(&plan, &catalog, tmp.path(), &execution)
                        .unwrap()
                    {
                        None => "NO BUNDLE\n".to_string(),
                        Some(files) => {
                            assert!(files.root.ends_with(format!("skill-bundles/{execution}")));
                            for r in &plan.activated {
                                assert!(files.skills_dir().join(r.id.as_str()).is_dir());
                            }
                            for r in &plan.available {
                                assert!(!files.skills_dir().join(r.id.as_str()).exists());
                            }
                            let text = briefing::render(
                                &plan,
                                &catalog,
                                &BriefingContext {
                                    phase: t.phase,
                                    declared: &t.skills,
                                    namespace: (t.agent == HarnessKind::Claude).then_some("horch"),
                                    plugin_lines: &[],
                                    skills_dir: &files.skills_dir(),
                                },
                            );
                            let root = files.root.clone();
                            drop(files);
                            assert!(!root.exists(), "dropped bundle is removed");
                            without_outside_sentence(
                                &text.replace(&*root.to_string_lossy(), "<BUNDLE>"),
                            )
                        }
                    }
                }
            };
            let path = oracles().join(format!("{name}-{phase}.txt"));
            let want = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(text, without_outside_sentence(&want), "{name}-{phase}");
            compared += 1;
        }
    }
    assert_eq!(compared, 33 * 4);
}

#[test]
fn skl_08_materialize_rejects_path_like_execution_ids() {
    let catalog = SkillCatalog::bundled().unwrap();
    let t = Teammate {
        phase: Some(Phase::Plan),
        ..Teammate::default()
    };
    let plan = plan_for(&t, &catalog).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for bad in ["", ".", "..", "../x", "a/b", "a\\b"] {
        let err = MaterializedSkills::materialize(&plan, &catalog, tmp.path(), bad)
            .err()
            .unwrap_or_else(|| panic!("{bad:?} was accepted"));
        assert_eq!(
            err.to_string(),
            format!("execution id '{bad}' cannot name a skill bundle directory")
        );
    }
    let a = MaterializedSkills::materialize(&plan, &catalog, tmp.path(), "x").unwrap();
    assert!(a.is_some());
    assert!(
        MaterializedSkills::materialize(&plan, &catalog, tmp.path(), "x").is_err(),
        "two executions never share a directory"
    );
}

#[cfg(unix)]
#[test]
fn skl_11_materialized_bundle_keeps_the_execute_bit() {
    use std::os::unix::fs::PermissionsExt as _;
    let catalog = SkillCatalog::bundled().unwrap();
    let t = Teammate {
        name: "exec".into(),
        available_skills: vec!["godot-build-verify".into(), "godot-hfr-hunt".into()],
        phase: Some(Phase::Implementation),
        ..Teammate::default()
    };
    let plan = plan_for(&t, &catalog).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let files = MaterializedSkills::materialize(&plan, &catalog, tmp.path(), "exec")
        .unwrap()
        .unwrap();
    let mode = |rel: &str| {
        std::fs::metadata(files.skills_dir().join(rel))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode("godot-build-verify/scripts/godot-run.sh"), 0o755);
    assert_eq!(mode("godot-build-verify/scripts/godot-check.sh"), 0o755);
    assert_eq!(mode("godot-build-verify/SKILL.md") & 0o111, 0);
    assert_eq!(mode("godot-hfr-hunt/scripts/hfr_bench.py"), 0o755);
    assert_eq!(mode("godot-hfr-hunt/SKILL.md") & 0o111, 0);
}

fn check_problems(t: Teammate, home: Option<&Path>) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
    let mut roster = Roster::load_layered(home, None, Some(dir.to_str().unwrap())).unwrap();
    let who = t.name.clone();
    roster.insert_for_test(t);
    roster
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

#[test]
fn available_skills_are_materialized_and_named_without_description() {
    let catalog = SkillCatalog::bundled().unwrap();
    let t = Teammate {
        name: "offered".into(),
        skills: vec!["tdd".into()],
        available_skills: vec!["trace".into(), "debug".into()],
        phase: Some(Phase::Implementation),
        ..Teammate::default()
    };
    let plan = plan_for(&t, &catalog).unwrap();
    let policy: BTreeMap<&str, InvocationPolicy> = plan
        .activated
        .iter()
        .map(|r| (r.id.as_str(), r.policy))
        .collect();
    assert_eq!(policy["tdd"], InvocationPolicy::Explicit);
    assert_eq!(policy["trace"], InvocationPolicy::Offered);
    assert_eq!(policy["debug"], InvocationPolicy::Deterministic);
    assert!(plan.available.iter().all(|r| r.id.as_str() != "trace"));
    assert_eq!(
        skills::selected(&t).unwrap(),
        ["check", "debug", "execute", "handoff", "tdd", "trace"]
    );

    let tmp = tempfile::tempdir().unwrap();
    let files = MaterializedSkills::materialize(&plan, &catalog, tmp.path(), "offered")
        .unwrap()
        .unwrap();
    assert!(files.skills_dir().join("trace/SKILL.md").is_file());
    let text = briefing::render(
        &plan,
        &catalog,
        &BriefingContext {
            phase: t.phase,
            declared: &t.skills,
            namespace: Some("horch"),
            plugin_lines: &[],
            skills_dir: &files.skills_dir(),
        },
    );
    let also = text
        .lines()
        .find(|l| l.starts_with("Also available in this phase: "))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(also.contains("horch:trace"), "{also}");
    let trace = catalog.lookup("trace").unwrap();
    let words: String = trace
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!text.contains(&words), "no description for trace:\n{text}");
    assert!(text.contains("- horch:tdd: "), "{text}");

    let only = Teammate {
        name: "only-offered".into(),
        available_skills: vec!["trace".into()],
        ..Teammate::default()
    };
    let plan = plan_for(&only, &catalog).unwrap();
    assert_eq!(plan.activated_ids(), ["trace"]);
    let text = briefing::render(
        &plan,
        &catalog,
        &BriefingContext {
            phase: None,
            declared: &only.skills,
            namespace: None,
            plugin_lines: &[],
            skills_dir: tmp.path(),
        },
    );
    assert!(text.contains("Available native skills: trace."), "{text}");
    assert!(!text.contains(&words), "{text}");
}

#[test]
fn available_skills_check_errors() {
    let unknown = Teammate {
        available_skills: vec!["no-such-skill".into()],
        ..probe()
    };
    let problems = check_problems(unknown, None);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("unknown bundled skill 'no-such-skill'")),
        "{problems:?}"
    );

    let mut twice = probe();
    twice.available_skills = vec![twice.skills[0].clone()];
    let problems = check_problems(twice, None);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("both in skills and in available_skills")),
        "{problems:?}"
    );

    let orchestrate = Teammate {
        available_skills: vec!["orchestrate".into()],
        ..probe()
    };
    let problems = check_problems(orchestrate, None);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("'orchestrate' belongs to the orchestrator only")),
        "{problems:?}"
    );

    let fine = Teammate {
        available_skills: vec!["trace".into()],
        ..probe()
    };
    assert_eq!(check_problems(fine, None), Vec::<String>::new());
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

#[test]
fn operator_skills_check_errors() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".agents/skills");
    operator_skill(&dir, "test-modernizer", "Modernize tests.");
    operator_skill(&dir, "device-interaction", "Drive the device.");
    operator_skill(
        &dir,
        "helper",
        "You are a SUBAGENT skill. Start it with the Agent tool.",
    );
    operator_skill(&dir, "tdd", "A clash.");
    let with = |o| Teammate {
        operator_skills: o,
        ..probe()
    };
    let problems = |o| check_problems(with(o), Some(home.path())).join("\n");

    assert_eq!(
        problems(operator("~/.agents/skills", &["test-modernizer"])),
        ""
    );
    assert_eq!(
        problems(operator("~/no-such-dir", &["test-modernizer"])),
        ""
    );
    assert_eq!(problems(operator("~/.agents/skills", &["missing"])), "");
    let p = problems(operator("~/no-such-dir", &["tdd"]));
    assert!(p.contains("'tdd' has the name of a catalog skill"), "{p}");
    let p = problems(operator("~/no-such-dir", &["device-interaction"]));
    assert!(
        p.contains("'device-interaction' is a subagent skill"),
        "{p}"
    );
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    let p = problems(operator("~/.agents/skills", &["empty"]));
    assert!(
        p.contains("operator skill 'empty' in '~/.agents/skills' has no readable"),
        "{p}"
    );
    let p = problems(operator("~/.agents/skills", &["device-interaction"]));
    assert!(
        p.contains("'device-interaction' is a subagent skill"),
        "{p}"
    );
    let p = problems(operator("~/.agents/skills", &["helper"]));
    assert!(p.contains("'helper' is a subagent skill"), "{p}");
    assert!(p.contains("SUBAGENT skill"), "{p}");
    let p = problems(operator("~/.agents/skills", &["tdd"]));
    assert!(p.contains("'tdd' has the name of a catalog skill"), "{p}");
    let p = problems(operator("~/.agents/skills", &[]));
    assert!(p.contains("operator_skills names no skill"), "{p}");
    let p = problems(operator(
        "~/.agents/skills",
        &["test-modernizer", "test-modernizer"],
    ));
    assert!(p.contains("'test-modernizer' is named twice"), "{p}");

    let none = Teammate {
        agent: HarnessKind::None,
        model: None,
        skills: Vec::new(),
        phase: None,
        operator_skills: operator("~/.agents/skills", &["test-modernizer"]),
        ..probe()
    };
    let p = check_problems(none, Some(home.path())).join("\n");
    assert!(
        p.contains("cannot load with disabled skills or no agent"),
        "{p}"
    );
}

fn check_warnings(t: Teammate, home: Option<&Path>) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
    let mut roster = Roster::load_layered(home, None, Some(dir.to_str().unwrap())).unwrap();
    let who = t.name.clone();
    roster.insert_for_test(t);
    horch_core::roster::validation::operator_skill_warnings(&roster)
        .into_iter()
        .filter(|w| w.starts_with(&format!("{who}: ")))
        .collect()
}

#[test]
fn operator_skills_missing_on_this_host_warn() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".agents/skills");
    operator_skill(&dir, "test-modernizer", "Modernize tests.");
    let with = |o| Teammate {
        operator_skills: o,
        ..probe()
    };
    let warnings = |o| check_warnings(with(o), Some(home.path()));

    assert_eq!(
        warnings(operator("~/.agents/skills", &["test-modernizer"])),
        Vec::<String>::new()
    );
    assert_eq!(
        warnings(operator(
            "~/.agents/skills",
            &["test-modernizer", "swiftui-whats-new-27"]
        )),
        [
            "probe: operator skill swiftui-whats-new-27 is not installed on this host \
          (no ~/.agents/skills/swiftui-whats-new-27): ask the operator to run \
          `xcrun agent skills export --output-dir <dir>` (Xcode 27 or later)"
        ]
    );
    let w = warnings(operator("~/no-such-dir", &["a-skill", "b-skill"]));
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(
        w[0].contains("operator skill a-skill is not installed"),
        "{w:?}"
    );
    assert!(w[1].contains("(no ~/no-such-dir/b-skill)"), "{w:?}");
}

#[cfg(unix)]
#[test]
fn operator_skills_unreadable_dir_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".agents/skills");
    operator_skill(&dir, "test-modernizer", "Modernize tests.");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&dir).is_ok();
    let t = Teammate {
        operator_skills: operator("~/.agents/skills", &["test-modernizer"]),
        ..probe()
    };
    let p = check_problems(t, Some(home.path())).join("\n");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        return;
    }
    assert!(
        p.contains("operator_skills dir '~/.agents/skills' cannot be read"),
        "{p}"
    );
}

#[test]
fn operator_skills_missing_on_this_host_are_skipped_with_a_briefing_note() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("exported");
    operator_skill(&dir, "test-modernizer", "Modernize tests.");
    let dir_text = dir.to_str().unwrap();
    let t = Teammate {
        name: "swifty".into(),
        skills: vec!["tdd".into()],
        operator_skills: operator(dir_text, &["swiftui-whats-new-27", "test-modernizer"]),
        ..Teammate::default()
    };
    let state = tmp.path().join("state");
    let bundle = skills::Bundle::install(&state, &t).unwrap().unwrap();
    assert_eq!(bundle.plan().activated_ids(), ["tdd", "test-modernizer"]);
    assert!(!bundle.skills_dir().join("swiftui-whats-new-27").exists());
    let brief = bundle.briefing_in(&t, None);
    assert!(
        brief.contains("- horch:test-modernizer: Operator probe skill test-modernizer."),
        "{brief}"
    );
    assert!(!brief.contains("- horch:swiftui-whats-new-27"), "{brief}");
    assert!(
        brief.contains(&format!(
            "Skipped: operator skill swiftui-whats-new-27 is not installed on this host \
             (no {dir_text}/swiftui-whats-new-27): ask the operator to run \
             `xcrun agent skills export --output-dir <dir>` (Xcode 27 or later)."
        )),
        "{brief}"
    );

    let gone = Teammate {
        operator_skills: operator(&format!("{dir_text}-gone"), &["test-modernizer"]),
        ..t.clone()
    };
    let bundle = skills::Bundle::install(&state, &gone).unwrap().unwrap();
    assert_eq!(bundle.plan().activated_ids(), ["tdd"]);
    assert!(bundle
        .briefing_in(&gone, None)
        .contains("Skipped: operator skill test-modernizer is not installed"),);
}

#[test]
fn operator_skills_materialize_with_a_digest_and_an_expected_line() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("exported");
    operator_skill(&dir, "test-modernizer", "Modernize tests.");
    let t = Teammate {
        name: "swifty".into(),
        skills: vec!["tdd".into()],
        operator_skills: operator(dir.to_str().unwrap(), &["test-modernizer"]),
        ..Teammate::default()
    };
    let state = tmp.path().join("state");
    let bundle = skills::Bundle::install(&state, &t).unwrap().unwrap();
    let plan = bundle.plan();
    let modernizer = plan
        .activated
        .iter()
        .find(|r| r.id.as_str() == "test-modernizer")
        .unwrap();
    assert_eq!(modernizer.policy, InvocationPolicy::Explicit);
    assert!(
        modernizer.version.0.starts_with("operator+"),
        "{modernizer:?}"
    );
    assert!(modernizer.source.starts_with("operator:"), "{modernizer:?}");
    let copied = bundle.skills_dir().join("test-modernizer");
    assert!(copied.join("SKILL.md").is_file());
    assert!(copied.join("references/notes.md").is_file());
    assert_eq!(
        horch_marketplace::integrity::tree_digest(&copied).unwrap(),
        modernizer.digest.to_string()
    );
    let brief = bundle.briefing_in(&t, None);
    assert!(
        brief.contains("- horch:tdd: ")
            && brief.contains("- horch:test-modernizer: Operator probe skill test-modernizer."),
        "{brief}"
    );
    assert!(dir.join("test-modernizer/SKILL.md").is_file());

    let resolved = resolve(&SkillCatalog::bundled().unwrap(), &t).unwrap();
    let catalog = resolved.catalog();
    let plan = resolved.plan(&t).unwrap();
    std::fs::write(dir.join("test-modernizer/references/notes.md"), "changed\n").unwrap();
    let err = MaterializedSkills::materialize(&plan, catalog, &state, "changed").unwrap_err();
    assert!(
        format!("{err:#}").contains("the operator directory changed"),
        "{err:#}"
    );

    let plain = SkillResolution::read(SkillCatalog::bundled().unwrap(), None, None, ANY_AGENT)
        .unwrap()
        .plan(&t)
        .unwrap();
    assert_eq!(plain.activated_ids(), ["tdd"]);
}

fn briefing_of(skill: &str) -> String {
    let catalog = SkillCatalog::bundled().unwrap();
    let t = Teammate {
        name: "named".into(),
        skills: vec![skill.into()],
        ..Teammate::default()
    };
    let plan = plan_for(&t, &catalog).unwrap();
    briefing::render(
        &plan,
        &catalog,
        &BriefingContext {
            phase: None,
            declared: &t.skills,
            namespace: None,
            plugin_lines: &[],
            skills_dir: Path::new("/bundle/skills"),
        },
    )
}

#[test]
fn skl_10_a_prose_mention_prints_nothing() {
    let text = briefing_of("godot-save-load");
    assert!(text.contains("godot-save-load"), "{text}");
    assert!(!text.contains("not in this bundle"), "{text}");
    assert!(!text.contains("Report unresolved dependencies"), "{text}");
    assert!(!text.contains("Missing dependency"), "{text}");
    assert!(
        text.ends_with("Skills do not change tool permissions.\n"),
        "{text}"
    );
}

#[test]
fn fu_a21_a_gating_edge_outside_the_catalog_prints_a_missing_dependency_line() {
    let tmp = tempfile::tempdir().unwrap();
    operator_skill(tmp.path(), "needy", "body");
    let graph = tmp.path().join("needy/graph");
    std::fs::create_dir_all(&graph).unwrap();
    std::fs::write(
        graph.join("logic.yaml"),
        "schema_version: 1\nskill: needy\nsource_digest: \"sha256:0\"\nkind: procedure\n\
         category: general\nintent: \"probe\"\ntriggers: []\nskill_links:\n  \
         - {type: depends_on, target: ghost-skill, class: gating, reason: \"r\"}\n  \
         - {type: depends_on, target: plug:tool, class: gating, reason: \"r\"}\n  \
         - {type: depends_on, target: other-ghost, reason: \"r\"}\n  \
         - {type: depends_on, target: blender-core, class: gating, reason: \"r\"}\n",
    )
    .unwrap();
    let t = Teammate {
        name: "needs".into(),
        operator_skills: operator(&tmp.path().display().to_string(), &["needy"]),
        ..Teammate::default()
    };
    let resolved = resolve(&SkillCatalog::bundled().unwrap(), &t).unwrap();
    let plan = resolved.plan(&t).unwrap();
    assert_eq!(plan.activated_ids(), ["needy", "blender-core"]);
    let text = briefing::render(
        &plan,
        resolved.catalog(),
        &BriefingContext {
            phase: None,
            declared: &[],
            namespace: None,
            plugin_lines: &[],
            skills_dir: Path::new("/bundle/skills"),
        },
    );
    assert!(
        text.ends_with(
            "Skills do not change tool permissions.\n\
             Missing dependency: needy needs ghost-skill, which is not in the catalog.\n\
             Missing dependency: needy needs plug:tool, which is not in the catalog.\n"
        ),
        "{text}"
    );
}

fn bundled_text(path: &str) -> String {
    let (_, bytes) = BUNDLED_SKILL_FILES
        .iter()
        .find(|(p, _)| *p == path)
        .unwrap_or_else(|| panic!("{path} is not bundled"));
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("no section {heading}"));
    let body = &text[start + heading.len() + 2..];
    body.find("\n## ").map_or(body, |end| &body[..end])
}

#[test]
fn the_writer_playbook_gives_the_scaffold_job_the_paths_of_its_brief() {
    let text = bundled_text("app-recreate/roles/writer.md");
    let job = section(&text, "## Job 3: the scaffold");
    for needle in [
        "K/units/scaffold/briefs/writer-<n>.md",
        "`K/context.json`",
        "`K/contract.json`",
        "`K/out/`",
        "`K/units/scaffold/report.json`",
        "`spec-scaffold`",
        "`out/<file>`",
    ] {
        assert!(job.contains(needle), "the scaffold job names {needle}");
    }
    assert!(!job.contains("K/handoff"), "the scaffold has no spec");
    let unit_job = section(&text, "## Job 2: 1 unit");
    assert!(
        unit_job.contains("For unit `scaffold`, follow \"Job 3: the scaffold\" instead."),
        "the unit job sends the scaffold writer to its own section"
    );
}

#[test]
fn the_reviewer_playbook_gives_the_scaffold_review_its_own_write_set() {
    let text = bundled_text("app-recreate/roles/reviewer.md");
    let job = section(&text, "## The scaffold unit");
    for needle in [
        "K/units/scaffold/briefs/reviewer-<n>.md",
        "`K/out/`",
        "`K/units/scaffold/report.json`",
        "`K/units/scaffold/review.json`",
        "`spec-scaffold`",
        "Do not change `K/out/`",
    ] {
        assert!(job.contains(needle), "the scaffold review names {needle}");
    }
    assert!(!job.contains("K/handoff"), "the scaffold has no spec");
    let steps = section(&text, "## Steps");
    assert!(
        steps.contains("For unit `scaffold`, follow \"The scaffold unit\" instead."),
        "the unit steps send the scaffold reviewer to its own section"
    );
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn python_text(rel: &str) -> String {
    bundled_text(&format!("skill-intake/scripts/intakelib/recreate/{rel}"))
}

fn python_string(source: &str, name: &str) -> String {
    let line = source
        .lines()
        .find(|l| l.starts_with(&format!("{name} = \"")))
        .unwrap_or_else(|| panic!("no string constant {name}"));
    line.split('"').nth(1).unwrap().to_string()
}

fn recreate_docs() -> Vec<(&'static str, String)> {
    BUNDLED_SKILL_FILES
        .iter()
        .filter(|(p, _)| p.starts_with("app-recreate/") && p.ends_with(".md"))
        .map(|(p, b)| (*p, String::from_utf8(b.to_vec()).unwrap()))
        .collect()
}

fn code_spans(text: &str) -> Vec<String> {
    flat(text)
        .split('`')
        .skip(1)
        .step_by(2)
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

const TASK_COMMANDS: &[&str] = &[
    "capabilities",
    "curate",
    "graph",
    "triage",
    "gate1",
    "brief",
    "spawn",
    "status",
    "next",
    "scan",
    "handoff",
    "contract",
    "copied-check",
    "verify",
    "report",
    "export",
    "observe-run",
    "redact",
    "web capture",
    "web scenario",
    "web har",
    "web bundle",
    "standin build",
    "standin publish",
    "apk",
    "app-graph",
    "apple-bundle",
    "binary",
    "compare-bundle",
    "compare-versions",
    "contracts",
    "dotnet",
    "electron",
    "endpoints",
    "evidence",
    "flow",
    "obligations",
    "observe-compare",
    "routes",
    "runtime-reconcile",
    "scenario-compare",
    "standin-probe",
    "trace",
    "unbundle",
    "unknowns",
    "unpack",
    "web-import",
    "web-listeners",
    "web-record",
];

fn needs_task(span: &str) -> bool {
    let Some(rest) = span.strip_prefix("recreate ") else {
        return false;
    };
    let named = TASK_COMMANDS
        .iter()
        .any(|c| rest == *c || rest.starts_with(&format!("{c} ")));
    named && rest.contains(" --")
}

#[test]
fn each_recreate_command_with_flags_in_the_skill_text_names_its_task() {
    let mut missing = Vec::new();
    for (path, text) in recreate_docs() {
        for span in code_spans(&text) {
            if needs_task(&span) && !span.contains("--task") {
                missing.push(format!("{path}: {span}"));
            }
        }
    }
    assert!(missing.is_empty(), "commands without --task: {missing:#?}");
}

#[test]
fn the_stand_in_steps_of_the_skill_give_the_parser_its_required_arguments() {
    let text = bundled_text("app-recreate/SKILL.md");
    let steps = flat(section(&text, "## Observation"));
    for needle in [
        "`recreate standin build --task C --scenario FILE [--scenario FILE]... [--secrets-file SECRETS]`",
        "`recreate spawn sanitizer --task C --unit standin`",
        "`recreate standin publish --task C [--secrets-file SECRETS]`",
        "1 or more `--scenario` or `--capture` inputs. Repeat the flag for each file.",
        "`next` lists each step with its full arguments",
        "After a build with `--secrets-file`, give the same file to `publish`.",
    ] {
        assert!(steps.contains(needle), "the stand-in steps name {needle}");
    }
    let status = python_text("cmd_status.py");
    assert!(status.contains("SECRETS_FILE = \"<secrets-file>\""));
    assert!(steps.contains("`--secrets-file <secrets-file>`"));
    let parser = python_text("cmd_standin.py");
    assert!(parser.contains("p.add_argument(\"--scenario\", action=\"append\""));
}

#[test]
fn no_recreate_doc_gives_1_flag_several_values() {
    let mut found = Vec::new();
    for (path, text) in recreate_docs() {
        for span in code_spans(&text) {
            let words: Vec<&str> = span.split(' ').collect();
            for pair in words.windows(2) {
                let flag = pair[0].len() > 2 && pair[0].starts_with("--");
                let group = pair[1].ends_with("]...") || pair[1].ends_with(")...");
                if flag && pair[1].ends_with("...") && !group {
                    found.push(format!("{path}: {span}"));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "a flag takes 1 value; repeat the flag: {found:#?}"
    );
}

#[test]
fn the_playbooks_give_the_duplicate_result_rule_of_gate_2() {
    let gate2 = python_text("gate2.py");
    assert!(gate2.contains("if found.setdefault(item, result) != result:"));
    for role in ["reviewer", "writer"] {
        let text = flat(&bundled_text(&format!("app-recreate/roles/{role}.md")));
        assert!(text.contains("different results for 1 id"), "{role}");
        assert!(
            text.contains("The same result for 1 id from 2 commands is allowed"),
            "{role}"
        );
        assert!(!text.contains("2 results for 1 id"), "{role}");
    }
}

#[test]
fn a_scenario_binds_to_a_unit_by_its_json_name() {
    let standin = python_text("standin.py");
    assert!(standin.contains("unit = units.get(scenario[\"name\"])"));
    let skill = flat(section(
        &bundled_text("app-recreate/SKILL.md"),
        "## Observation",
    ));
    assert!(skill.contains("`standin build` sets `units` from the JSON `name` of the scenario"));
    assert!(skill.contains("The file name does not count."));
    let web = flat(section(
        &bundled_text("app-recreate/references/web-observation.md"),
        "## Scenario file",
    ));
    assert!(web.contains("Set `name` to the exact capability id"));
    assert!(web.contains("{\"name\": \"cart\","));
}

#[test]
fn the_writer_finish_step_gives_each_job_the_changed_files_prefix_of_its_brief() {
    let domain = python_text("app_domain.py");
    assert!(
        domain.contains("return \"out/\" if unit == SCAFFOLD else f\"units/{unit}/out/\""),
        "the brief prefix of changed_files changed: update the writer and reviewer playbooks"
    );
    let text = bundled_text("app-recreate/roles/writer.md");
    let finish = flat(section(&text, "## Finish"));
    for needle in [
        "of a unit as `units/<unit>/out/<file>`",
        "of the scaffold as `out/<file>`",
    ] {
        assert!(
            finish.contains(needle),
            "the writer finish step names {needle}"
        );
    }
    let scaffold = section(&text, "## Job 3: the scaffold");
    assert!(!scaffold.contains("units/scaffold/out"));
}

#[test]
fn the_clean_playbooks_give_the_results_protocol_of_gate_2() {
    let gate2 = python_text("gate2.py");
    let variable = python_string(&gate2, "RESULTS_ENV");
    for role in ["writer", "reviewer"] {
        let text = flat(&bundled_text(&format!("app-recreate/roles/{role}.md")));
        for needle in [
            format!("`{variable}`"),
            "`{\"id\": \"<id>\", \"result\":".to_string(),
            "`behavior_id` and each `scenario_id`".to_string(),
            "with the id `scaffold`".to_string(),
        ] {
            assert!(text.contains(&needle), "{role}.md names {needle}");
        }
    }
}

fn paragraphs_naming<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
    text.split("\n\n").filter(|p| p.contains(needle)).collect()
}

#[test]
fn the_stand_in_test_instruction_applies_only_to_a_replayed_seam() {
    let roles = python_text("app_roles.py");
    assert!(
        roles.contains("seam.get(\"replay\") != NO_REPLAY"),
        "the replay predicate of the briefs changed: update the playbooks"
    );
    for path in [
        "app-recreate/roles/writer.md",
        "app-recreate/roles/reviewer.md",
        "app-recreate/references/process.md",
    ] {
        let text = bundled_text(path);
        let found = paragraphs_naming(&text, "RECREATE_STANDIN_URL");
        assert!(!found.is_empty(), "{path} names RECREATE_STANDIN_URL");
        for paragraph in found {
            assert!(
                paragraph.contains("\"replay\": \"none\""),
                "{path}: a stand-in paragraph does not name the replay opt-out: {paragraph}"
            );
        }
    }
}

#[test]
fn the_fix_loop_tells_the_controller_to_run_the_writer_command_of_next() {
    let skill = flat(&bundled_text("app-recreate/SKILL.md"));
    assert!(skill.contains("gets the writer command that `next` lists"));
    assert!(skill.contains("`spawn writer --unit U --fix` when `K/units/U/fixes.json` lists a fix, else `spawn writer --unit U`"));
    let process = bundled_text("app-recreate/references/process.md");
    assert!(process.contains(
        "| `needs-fix` | `spawn-writer-fix`: `spawn writer --unit U --fix`; a plain writer when `K/units/<U>/fixes.json` is empty |"
    ));
}

#[test]
fn the_pipeline_runs_triage_before_the_auditor() {
    let skill = bundled_text("app-recreate/SKILL.md");
    let pipeline = section(&skill, "## Pipeline");
    let triage = pipeline
        .find("3. `recreate triage --task C`")
        .expect("triage is step 3");
    let auditor = pipeline
        .find("4. Spawn an `auditor`")
        .expect("the auditor is step 4");
    assert!(triage < auditor);
    let auditor_role = bundled_text("app-recreate/roles/auditor.md");
    assert!(flat(&auditor_role).contains("`recreate triage` writes it before you start"));
}

fn gate2_check_names(source: &str) -> Vec<String> {
    let names: Vec<String> = source
        .lines()
        .take_while(|l| !l.starts_with("def "))
        .filter(|l| {
            ["HANDOFF, ", "SECURITY, ", "REPLAY = "]
                .iter()
                .any(|p| l.starts_with(p))
        })
        .flat_map(|l| {
            l.split('"')
                .skip(1)
                .step_by(2)
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(names.len(), 7, "the GATE 2 checks: {names:?}");
    names
}

#[test]
fn the_process_reference_lists_every_gate_2_check() {
    let process = bundled_text("app-recreate/references/process.md");
    for name in gate2_check_names(&python_text("gate2.py")) {
        assert!(
            process.contains(&format!("\n| `{name}` | ")),
            "process.md has no row for the GATE 2 check {name}"
        );
    }
    let text = flat(&process);
    assert!(text.contains(
        "When `K/out/` holds files, a unit other than `scaffold` waits until `scaffold` has a \
         `passed` or `unverified` record whose files equal the current `K/out/`."
    ));
    assert!(text.contains("A test command of `scaffold` starts in `K/out/`."));
}

#[test]
fn the_process_reference_names_the_page_and_fidelity_notes_of_gate_2() {
    let gate2 = python_text("gate2.py");
    assert!(gate2.contains("pages = scenario_compare.page_verdicts(t)"));
    let process = flat(section(
        &bundled_text("app-recreate/references/process.md"),
        "#### Stand-in replay",
    ));
    let note = python_string(&gate2, "NOT_MEASURED");
    assert!(process.contains(&format!(
        "No record: the note `{note}`, and the result is as before."
    )));
    assert!(process.contains("A record never checks an HTTP step."));
}

#[test]
fn the_web_reference_gives_the_sourcemap_command_no_task_and_no_secrets() {
    let web = python_text("cmd_web.py");
    let start = web
        .find("def _add_sourcemap(")
        .expect("the sourcemap parser");
    let body = &web[start..];
    let body = &body[..body.find("\n\n\n").unwrap_or(body.len())];
    for refused in ["--task", "--secrets-file", "_task(", "_live("] {
        assert!(!body.contains(refused), "web sourcemap takes {refused}");
    }
    let text = flat(&bundled_text("app-recreate/references/web-observation.md"));
    assert!(text.contains("Each `web` command except `web sourcemap` needs a task."));
    assert!(text.contains("`web sourcemap` takes no task and no secrets file."));
}

#[test]
fn the_skill_text_names_handoff_lost_and_the_plan_byte_order_mark_rule() {
    assert!(
        python_text("cmd_status.py").contains("return {\"handoff_lost\": lost} if lost else {}")
    );
    assert!(python_text("app_scan.py").contains("if raw.startswith(codecs.BOM_UTF8):"));
    let process = flat(section(
        &bundled_text("app-recreate/references/process.md"),
        "### status and next",
    ));
    assert!(process.contains(
        "when a handed-off spec does not match the package, it also prints `handoff_lost`: \
         each unit with its reason. Hand off the draft of each such unit again."
    ));
    let observer = flat(&bundled_text("app-recreate/roles/observer.md"));
    assert!(observer.contains(
        "Write the file as UTF-8 with no byte order mark. Settlement refuses a plan with a \
         byte order mark or a repeated key."
    ));
}

#[test]
fn the_export_reference_gives_the_committed_retained_digest_and_each_exit_2_change() {
    let export = python_text("export.py");
    assert!(export.contains("return (row[\"sha256\"], row[\"mode\"]) if e.delivered is None"));
    assert!(
        export.contains("return DELETED if rel in e.tracked and rel not in e.removed else None")
    );
    assert!(export.contains("def _same_index(e: Export, repo: Repo) -> None:"));
    let text = flat(&bundled_text(
        "app-recreate/references/export-and-compare.md",
    ));
    assert!(text.contains(
        "in `retained` each earlier file that stays in the committed tree but is not in \
         `tree/`, with the digest and mode of the committed file. A staged manifest gives \
         the digest and mode that the export record names."
    ));
    assert!(text.contains(
        "a person changed a file that the export writes or removes, a person deleted a file \
         that the export writes, a file that git does not track in HEAD is at a path that the \
         export writes or removes, or a person staged a change while the export ran |"
    ));
    assert!(!text.contains("stays in the repository but is not in `tree/`"));
}

#[test]
fn the_standin_test_exit_codes_name_sigint_sighup_and_an_unconfirmed_cleanup() {
    let standin = python_text("cmd_standin.py");
    assert!(standin.contains(
        "STOP_SIGNALS = tuple(getattr(signal, name) for name in (\"SIGTERM\", \"SIGINT\", \"SIGHUP\") if hasattr(signal, name))"
    ));
    assert!(standin.contains("for sig in STOP_SIGNALS:"));
    assert!(
        standin.contains("could not confirm that the process group of the test command is gone")
    );
    let web = flat(&bundled_text("app-recreate/references/web-observation.md"));
    assert!(web.contains(
        "143 when `standin test` itself gets SIGTERM, SIGINT or SIGHUP, and 2 for a bad bundle, a \
         command that does not exist, a host where `sandbox-exec` cannot start, or a cleanup \
         that cannot confirm that the process group of the test command is gone."
    ));
    assert!(!web.contains("itself gets SIGTERM, and 2"));
}

#[test]
fn the_export_reference_names_hard_links_the_spare_name_and_the_advice_line() {
    let export = python_text("export.py");
    assert!(export.contains(
        "os.link(src, dst, src_dir_fd=parent, dst_dir_fd=parent, follow_symlinks=False)"
    ));
    assert!(export.contains("return f\".recreate-{os.urandom(6).hex()}\""));
    assert!(export.contains(
        "print(f\"recreate export: keep exclusive access to {e.dest} while the export runs."
    ));
    let text = flat(&bundled_text(
        "app-recreate/references/export-and-compare.md",
    ));
    assert!(text
        .contains("The export prints this advice as 1 stderr line at the start of each delivery."));
    assert!(text.contains("The destination file system must support hard links."));
    assert!(text
        .contains("stays in its folder under a `.recreate-<hex>` name, and the error names it."));
}

#[test]
fn the_capture_record_comes_before_its_fingerprints_in_code_and_text() {
    let web = python_text("web_observe.py");
    assert!(web.contains(
        "        _withdraw_lost_captures(t)\n        prints = store.fingerprints(t, recorder)\n        \
         authority.record(t, t.c / rel, body)\n        authority.record(t, t.c / FINGERPRINTS, prints)\n"
    ));
    assert!(web.contains("return authority.trusted(t, path, retry=True).doc"));
    let text = flat(&bundled_text("app-recreate/references/web-observation.md"));
    assert!(text.contains(
        "records `capture.json` first and then `C/fingerprints.json`, under 1 task transition."
    ));
    assert!(text.contains(
        "it withdraws the A record of each earlier capture whose `capture.json` does not exist."
    ));
    let authority = flat(&bundled_text("app-recreate/references/authority.md"));
    assert!(authority.contains("and `web` for `C/fingerprints.json`)."));
    assert!(python_text("acquire_app.py")
        .contains("a raw commit ID is not supported for a remote with no commit on HEAD; "));
    let process = flat(&bundled_text("app-recreate/references/process.md"));
    assert!(process.contains(
        "A raw commit ID (40 or 64 hex digits) as `--ref` of a SHA-256 remote with no commit on \
         HEAD fails with exit 2: use a branch or tag name."
    ));
}

const NON_BOOK_SOURCES: [&str; 3] = ["apple-hig-guide", "dev-docs-style", "finish-gate-review"];

fn bundled_skill_ids() -> BTreeSet<&'static str> {
    BUNDLED_SKILL_FILES
        .iter()
        .filter_map(|(path, _)| path.split_once('/').map(|(id, _)| id))
        .collect()
}

fn is_book(id: &str) -> bool {
    id.starts_with("book-")
}

fn bundled_guidance() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUNDLED_SKILL_FILES.iter().filter_map(|&(path, bytes)| {
        let (_, rel) = path.split_once('/')?;
        let prose = path.ends_with(".md") || path.ends_with(".txt");
        let text = std::str::from_utf8(bytes).ok()?;
        (prose && !is_graph_path(rel)).then_some((path, text))
    })
}

#[test]
fn fu_c02_book_and_workflow_skills_carry_their_prefix() {
    let ids = bundled_skill_ids();
    let books: Vec<&str> = ids.iter().copied().filter(|id| is_book(id)).collect();
    assert_eq!(books.len() + NON_BOOK_SOURCES.len(), 36, "{books:?}");
    for id in NON_BOOK_SOURCES {
        assert!(ids.contains(id), "{id}");
    }
    assert!(ids.contains("book-tiny-habits"));
    assert!(!ids.contains("improve-retention"));
    let workflows: BTreeSet<&str> = BUNDLED_SKILL_FILES
        .iter()
        .filter_map(|(path, _)| path.strip_suffix("/references/workflow.md"))
        .collect();
    let prefixed: BTreeSet<&str> = ids
        .iter()
        .copied()
        .filter(|id| id.starts_with("wf-"))
        .collect();
    assert_eq!(workflows.len(), 10, "{workflows:?}");
    assert_eq!(workflows, prefixed);
}

#[test]
fn fu_c03_a_book_skill_is_only_an_informational_available_skill() {
    let roster = repo_roster();
    for name in roster.names() {
        let t = roster.get(name).unwrap();
        let eager: Vec<&String> = t
            .skills
            .iter()
            .chain(t.skills_when.values().flatten())
            .filter(|id| is_book(id))
            .collect();
        assert!(eager.is_empty(), "{name} loads {eager:?} eagerly");
        for id in t.available_skills.iter().filter(|id| is_book(id)) {
            let class = t
                .skill_links
                .get(id)
                .map(|spec| serde_json::to_value(spec.class).unwrap());
            assert_eq!(
                class,
                Some(serde_json::json!("informational")),
                "{name}: {id}"
            );
        }
    }
}

fn opening(text: &str) -> String {
    let body = text
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, body)| body);
    let top = body.split("\n## ").next().unwrap_or_default();
    top.split_whitespace().collect::<Vec<_>>().join(" ")
}

const PRECEDENCE: [&str; 4] = [
    "`code-standard` and the project's own rules win when this book says something else.",
    "`code-standard` and the project's own rules win when this skill says something else.",
    "Our own skills and the project's rules win when this book says something else.",
    "Our own skills and the project's rules win when this skill says something else.",
];

const MEMORY_WORDS: [&str; 5] = [
    "fleet memory",
    "fleet-memory",
    "memory seed",
    "seed id",
    "seed-id",
];

#[test]
fn fu_c04_every_book_states_precedence_at_the_top_and_names_no_fleet_memory() {
    let books: Vec<&str> = bundled_skill_ids()
        .into_iter()
        .filter(|id| is_book(id))
        .collect();
    assert!(!books.is_empty());
    for id in &books {
        let top = opening(&bundled_text(&format!("{id}/SKILL.md")));
        assert!(
            PRECEDENCE.iter().any(|s| top.contains(s)),
            "{id}/SKILL.md has no precedence sentence before its first ## heading"
        );
    }
    for (path, text) in bundled_guidance().filter(|(path, _)| is_book(path)) {
        let lower = text.to_lowercase();
        let named: Vec<&str> = MEMORY_WORDS
            .into_iter()
            .filter(|w| lower.contains(w))
            .collect();
        assert!(named.is_empty(), "{path} names {named:?}");
    }
}

fn shop_links(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut found: Vec<String> = lower
        .split(|c: char| c.is_whitespace() || "()<>[]\"'`".contains(c))
        .filter(|token| token.contains("://") || token.starts_with("amzn.to"))
        .filter(|url| is_shop_link(url))
        .map(str::to_owned)
        .collect();
    if lower.contains("wondelai00-20") && !found.iter().any(|l| l.contains("wondelai00-20")) {
        found.push("wondelai00-20".into());
    }
    found
}

fn is_shop_link(url: &str) -> bool {
    let product = url.contains("amazon.") && (url.contains("/dp/") || url.contains("/gp/product/"));
    [
        "tag=",
        "amzn.to",
        "affiliate",
        "aff_id=",
        "?ref=",
        "&ref=",
        "referral",
    ]
    .iter()
    .any(|mark| url.contains(mark))
        || (product && url.contains('?'))
}

#[test]
fn fu_c05_shop_link_finder_catches_affiliate_and_referral_links() {
    for planted in [
        "Buy it at https://www.amazon.com/dp/0132350882?tag=wondelai00-20 today.",
        "See (https://amzn.to/3xYz) for the book.",
        "Our code wondelai00-20 gives a discount.",
        "Order from https://shop.example.com/book?ref=skills now.",
        "https://example.org/books?id=4&affiliate=99",
    ] {
        assert_eq!(shop_links(planted).len(), 1, "{planted}");
    }
    for clean in [
        "https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/data-modeling-foundations.html",
        "The book is Clean Code by Robert C. Martin.",
        "Run git tag --list and git log --format=%H.",
    ] {
        assert!(shop_links(clean).is_empty(), "{clean}");
    }
}

#[test]
fn fu_c05_no_bundled_skill_file_carries_a_shop_or_affiliate_link() {
    let found: Vec<(&str, Vec<String>)> = BUNDLED_SKILL_FILES
        .iter()
        .filter_map(|&(path, bytes)| {
            let links = shop_links(std::str::from_utf8(bytes).ok()?);
            (!links.is_empty()).then_some((path, links))
        })
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}

const EXCLUDED_SKILLS: [&str; 3] = ["product-analytics", "dev-community", "production-audit"];

const AGENCY_BUSINESS_PREFIXES: [&str; 6] = [
    "marketing-",
    "sales-",
    "paid-media-",
    "finance-",
    "support-",
    "healthcare-",
];

fn is_sre_name(name: &str) -> bool {
    name.split('-').any(|part| part == "sre") || name.contains("site-reliability")
}

#[test]
fn fu_d10_no_excluded_skill_or_teammate_was_added() {
    let ids = bundled_skill_ids();
    for id in EXCLUDED_SKILLS {
        assert!(!ids.contains(id), "{id} is excluded");
    }
    let roster = repo_roster();
    let names: Vec<&str> = roster
        .names()
        .into_iter()
        .chain(ids.iter().copied())
        .collect();
    for name in names {
        assert!(!is_sre_name(name), "{name} is an excluded SRE teammate");
        assert!(
            !AGENCY_BUSINESS_PREFIXES.iter().any(|p| name.starts_with(p)),
            "{name} is an excluded agency business persona"
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Contradiction {
    ExplainingComment,
    LineCountRule,
    CoverageOrAssertRule,
    BoyScoutEdit,
}

const CONTRADICTION_PHRASES: &[(Contradiction, &str)] = &[
    (Contradiction::ExplainingComment, "comment that says why"),
    (Contradiction::ExplainingComment, "code comment says why"),
    (Contradiction::ExplainingComment, "a todo comment"),
    (Contradiction::ExplainingComment, "<!-- todo("),
    (
        Contradiction::ExplainingComment,
        "comment block at the top of",
    ),
    (
        Contradiction::ExplainingComment,
        "comments should be present where",
    ),
    (Contradiction::ExplainingComment, "leave with todo"),
    (Contradiction::ExplainingComment, "code comments include"),
    (Contradiction::LineCountRule, ">500 lines"),
    (Contradiction::LineCountRule, "functions of 4 to 6 lines"),
    (Contradiction::LineCountRule, "extract till you drop"),
    (Contradiction::CoverageOrAssertRule, "coverage target of"),
    (Contradiction::CoverageOrAssertRule, "minimum coverage of"),
    (Contradiction::CoverageOrAssertRule, "one assert per test"),
    (Contradiction::CoverageOrAssertRule, "1 assert per test"),
    (
        Contradiction::CoverageOrAssertRule,
        "one assertion per test",
    ),
    (Contradiction::CoverageOrAssertRule, "1 assertion per test"),
    (
        Contradiction::CoverageOrAssertRule,
        "single assertion per test",
    ),
    (Contradiction::BoyScoutEdit, "cleaner than you found it"),
    (Contradiction::BoyScoutEdit, "boy scout rule"),
    (Contradiction::BoyScoutEdit, "boy-scout rule"),
];

const SAMPLE_LABELS: [&str; 4] = ["good", "bad", "testable", "hard to test"];

const SET_OFF_LABELS: [&str; 20] = [
    "wrong",
    "right",
    "correct",
    "incorrect",
    "best",
    "better",
    "ok",
    "safe",
    "broken",
    "fix",
    "avoid",
    "preferred",
    "deprecated",
    "dangerous",
    "secure",
    "never",
    "before",
    "after",
    "anti-pattern",
    "do not",
];

const SHOUTED_LABELS: [&str; 3] = ["old", "new", "pattern"];

const SIGN_LABELS: [char; 3] = ['❌', '✅', '⚠'];

fn contradictions(text: &str) -> Vec<(Contradiction, String)> {
    let flat = text
        .to_lowercase()
        .replace(['`', '*'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut found: Vec<(Contradiction, String)> = CONTRADICTION_PHRASES
        .iter()
        .filter(|(_, phrase)| flat.contains(phrase))
        .map(|&(class, phrase)| (class, phrase.to_owned()))
        .collect();
    found.extend(
        labelled_sample_lines(text).map(|line| (Contradiction::ExplainingComment, line.to_owned())),
    );
    found
}

fn labelled_sample_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut fence: Option<&str> = None;
    text.lines().filter(move |line| {
        let line = line.trim();
        if let Some(language) = line.strip_prefix("```") {
            fence = fence.is_none().then_some(language);
            return false;
        }
        fence.is_some_and(|language| is_label_comment(line, language))
    })
}

fn is_label_comment(line: &str, language: &str) -> bool {
    let Some(rest) = comment_text(line, language) else {
        return false;
    };
    rest.starts_with(SIGN_LABELS)
        || (rest.starts_with(char::is_uppercase)
            && SAMPLE_LABELS
                .iter()
                .any(|label| after_word(rest, label).is_some()))
        || SET_OFF_LABELS
            .iter()
            .chain(&SHOUTED_LABELS)
            .any(|label| after_word(rest, label).is_some_and(|tail| is_set_off(rest, label, tail)))
}

fn comment_text<'a>(line: &'a str, language: &str) -> Option<&'a str> {
    if matches!(language, "" | "markdown" | "md") && line.starts_with("##") {
        return None;
    }
    ["//", "/*", "<!--", "#", "-- "]
        .iter()
        .find_map(|marker| line.strip_prefix(marker))
        .map(|rest| rest.trim_start_matches(['/', '!', '#', '*', ' ', '\t']))
}

fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    let tail = &text[word.len()..];
    (head.eq_ignore_ascii_case(word) && !tail.starts_with(char::is_alphanumeric)).then_some(tail)
}

fn is_set_off(text: &str, label: &str, tail: &str) -> bool {
    let shouted = !text[..label.len()].contains(char::is_lowercase);
    let tail = tail.trim_start();
    shouted
        || (SET_OFF_LABELS.contains(&label)
            && (tail.is_empty()
                || tail == "."
                || tail.starts_with([':', '—', '–', '(', ','])
                || tail.starts_with("- ")))
}

fn classes(text: &str) -> BTreeSet<Contradiction> {
    contradictions(text)
        .into_iter()
        .map(|(class, _)| class)
        .collect()
}

#[test]
fn fu_f05_the_contradiction_check_fails_each_planted_class() {
    let planted = [
        (Contradiction::ExplainingComment, "If you catch and continue, the code comment says why."),
        (Contradiction::ExplainingComment, "Mark the slot with a `TODO` comment in the code."),
        (Contradiction::ExplainingComment, "Write <!-- TODO(image): hero --> in the page."),
        (Contradiction::ExplainingComment, "Capture your design in a comment block at the top of\nthe root script."),
        (Contradiction::ExplainingComment, "Code comments and documentation comments should be present where the logic is not clear."),
        (Contradiction::ExplainingComment, "```ts\n// Testable\nfunction run() {}\n```"),
        (Contradiction::ExplainingComment, "```gdscript\n# GOOD: typed\nvar hp: int\n```"),
        (Contradiction::ExplainingComment, "```swift\n// WRONG - not Sendable\n```"),
        (Contradiction::ExplainingComment, "```swift\n// ✅ Correct\n```"),
        (Contradiction::ExplainingComment, "```swift\n/// Best: use a proxy\n```"),
        (Contradiction::ExplainingComment, "```cpp\n// Before\n```"),
        (Contradiction::ExplainingComment, "```text\n# after: the row moves\n```"),
        (Contradiction::LineCountRule, "Find oversized files (>500 lines)."),
        (Contradiction::LineCountRule, "Write functions of 4 to 6 lines."),
        (Contradiction::LineCountRule, "Extract till you drop."),
        (Contradiction::CoverageOrAssertRule, "Keep a coverage target of 80%."),
        (Contradiction::CoverageOrAssertRule, "Each test has one assert per test."),
        (Contradiction::CoverageOrAssertRule, "Use a single assertion per test."),
        (Contradiction::BoyScoutEdit, "Always leave the file cleaner than you found it."),
        (Contradiction::BoyScoutEdit, "Follow the Boy Scout rule."),
    ];
    for (class, text) in planted {
        assert_eq!(classes(text), BTreeSet::from([class]), "{text}");
    }
}

#[test]
fn fu_f05_the_contradiction_check_passes_legitimate_comment_text() {
    for clean in [
        "Every `unsafe` block carries a `// SAFETY:` comment that states the invariant.",
        "Use `comment-pruning` to delete comments that restate the code.",
        "A comment that explains why the project's own function exists is a deletion candidate.",
        "Reply to the review comment on the pull request and the issue comment.",
        "In YAML a comment starts with `#` and runs to the end of the line.",
        "```rust\n// SAFETY: the pointer is valid for len bytes\nlet s = unsafe { slice(p, len) };\n```",
        "```markdown\n# Goodbye notes\n```",
        "```markdown\n## After\n```",
        "```gdscript\n## good backup out.\n```",
        "```swift\n// Before iOS 17 the macro is not available\n```",
        "```bash\nbuild \\\n  --no-code-signing\n```",
        "A project can have 81% code coverage but only 16% mutation score.",
    ] {
        assert!(classes(clean).is_empty(), "{clean}");
    }
}

#[test]
fn fu_f05_no_bundled_skill_contradicts_code_standard() {
    let found: Vec<(&str, Vec<(Contradiction, String)>)> = bundled_guidance()
        .map(|(path, text)| (path, contradictions(text)))
        .filter(|(_, hits)| !hits.is_empty())
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}
