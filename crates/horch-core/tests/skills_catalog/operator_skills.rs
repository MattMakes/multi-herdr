use std::path::Path;

use horch_core::harness::HarnessKind;
use horch_core::roster::{Roster, Teammate};
use horch_core::skills::{
    self, InvocationPolicy, MaterializedSkills, SkillCatalog, SkillResolution,
};

use super::{check_problems, operator, operator_skill, probe, resolve, ANY_AGENT};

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
    crate::common::insert_teammate(&mut roster, t);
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
    assert_eq!(
        crate::common::activated_ids(bundle.plan()),
        ["tdd", "test-modernizer"]
    );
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
    assert_eq!(crate::common::activated_ids(bundle.plan()), ["tdd"]);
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
    assert_eq!(crate::common::activated_ids(&plain), ["tdd"]);
}
