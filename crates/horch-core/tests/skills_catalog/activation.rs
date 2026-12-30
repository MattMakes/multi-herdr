use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use horch_core::harness::{HarnessKind, SkillExposure};
use horch_core::roster::{Phase, Teammate};
use horch_core::skills::{
    self, briefing, BriefingContext, InvocationPolicy, MaterializedSkills, SkillActivationPlan,
    SkillCatalog, SkillResolution,
};

use super::{
    check_problems, operator, operator_skill, plan_for, probe, repo_roster, resolve, ANY_AGENT,
};

const PHASES: [Option<Phase>; 5] = [
    None,
    Some(Phase::Research),
    Some(Phase::Plan),
    Some(Phase::Implementation),
    Some(Phase::Validation),
];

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

fn declared_and_phase_skills(t: &Teammate, catalog: &SkillCatalog) -> Vec<String> {
    let phase_only = Teammate {
        phase: t.phase,
        disabled_skills: t.disabled_skills.clone(),
        ..Teammate::default()
    };
    let phase_plan = plan_for(&phase_only, catalog).unwrap();
    let names: BTreeSet<String> = without_closure(&phase_plan, &phase_only)
        .into_iter()
        .map(str::to_owned)
        .chain(t.skills.iter().cloned())
        .chain(t.available_skills.iter().cloned())
        .collect();
    names.into_iter().collect()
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
            let expected = declared_and_phase_skills(&t, &catalog);
            let exposure = t.agent.capabilities().skill_exposure;
            let loads = exposure != SkillExposure::None && !t.disable_skills;
            match plan_for(&t, &catalog) {
                Ok(plan) => {
                    assert!(loads || expected.is_empty(), "{name} {phase:?}");
                    assert_eq!(without_closure(&plan, &t), expected, "{name} {phase:?}");
                    let all: BTreeSet<&str> = plan
                        .activated
                        .iter()
                        .chain(&plan.available)
                        .map(|r| r.id.as_str())
                        .collect();
                    assert_eq!(all.len(), catalog.len(), "{name} {phase:?}");
                }
                Err(e) => {
                    assert!(!loads && !expected.is_empty(), "{name} {phase:?}: {e:#}");
                    assert_eq!(
                        format!("{e:#}"),
                        format!(
                            "teammate '{name}': selected skills cannot load with disabled skills or no agent"
                        )
                    );
                }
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
        crate::common::activated_ids(&plan),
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
    assert_eq!(crate::common::activated_ids(&plan), ["tdd", "trace"]);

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
        crate::common::activated_ids(&plan),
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
        crate::common::activated_ids(&plan),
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
        without_closure(&plan, &t),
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
    assert_eq!(crate::common::activated_ids(&plan), ["trace"]);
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
    assert_eq!(
        crate::common::activated_ids(&plan),
        ["needy", "blender-core"]
    );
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
