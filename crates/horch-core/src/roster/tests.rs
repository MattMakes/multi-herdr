use std::path::{Path, PathBuf};

use super::parser::{md_files, parse_base, parse_teammate};
use super::Roster;

fn manifest_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn repo_teammates() -> PathBuf {
    manifest_dir().join("../../teammates")
}

fn opus_saying(brief: &str) -> String {
    let text = std::fs::read_to_string(repo_teammates().join("opus.md")).unwrap();
    text.lines()
        .map(|line| {
            if line.starts_with("brief_description:") {
                format!("brief_description: {brief}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn write_opus(dir: &Path, brief: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("opus.md"), opus_saying(brief)).unwrap();
}

#[test]
fn a_teammate_that_says_offered_false_is_not_offered() {
    let text = "---\nname: x\nbrief_description: X\nagent: claude\nmodel: opus\n\
                offered: false\n---\nbody";
    let t = parse_teammate("x", text).unwrap();
    assert!(!t.offered);
    assert!(!super::offer::offered_in(&t, None));
}

#[test]
fn a_teammate_is_offered_by_default() {
    let text = "---\nname: x\nbrief_description: X\nagent: claude\nmodel: opus\n---\nbody";
    assert!(parse_teammate("x", text).unwrap().offered);
}

#[test]
fn the_old_hidden_key_is_refused_with_the_new_key() {
    let text = "---\nname: x\nbrief_description: X\nagent: claude\nmodel: opus\n\
                hidden: true\n---\nbody";
    let message = format!("{:#}", parse_teammate("x", text).unwrap_err());
    assert!(message.contains("write `offered: false`"), "{message}");
}

#[test]
fn arc_08_unknown_field_rejected() {
    let text = "---\nname: x\nbrief_description: X\nagent: claude\nmodel: opus\n\
                permision_mode: auto\n---\nbody";
    let err = parse_teammate("x", text).unwrap_err();
    let message = format!("{err:#}");
    assert!(message.contains("permision_mode"), "{message}");
    assert!(message.contains("unknown field"), "{message}");
}

#[test]
fn arc_08_overlay_precedence() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let roster_override = tmp.path().join("override");
    let explicit = tmp.path().join("explicit");
    write_opus(
        &home.join(".config/horch/teammates"),
        "from the user overlay",
    );
    write_opus(&roster_override, "from the roster override");
    write_opus(&explicit, "from the explicit dir");
    let explicit = explicit.to_str().unwrap();

    let brief = |r: Roster| r.require("opus").unwrap().brief_description.clone();
    let builtin = brief(Roster::builtin().unwrap());
    assert!(builtin.starts_with("Generic worker"), "{builtin}");

    let all = Roster::load_layered(Some(&home), Some(&roster_override), Some(explicit)).unwrap();
    assert_eq!(brief(all), "from the explicit dir");
    let no_explicit = Roster::load_layered(Some(&home), Some(&roster_override), None).unwrap();
    assert_eq!(brief(no_explicit), "from the roster override");
    let user = Roster::load_layered(Some(&home), None, None).unwrap();
    assert_eq!(user.sources, vec![home.join(".config/horch/teammates")]);
    assert_eq!(brief(user), "from the user overlay");
    let none = Roster::load_layered(Some(&tmp.path().join("empty-home")), None, None).unwrap();
    assert!(none.sources.is_empty());
    assert_eq!(brief(none), builtin);
}

#[test]
fn mut_12_each_roster_layer_wins_over_every_layer_before_it() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let empty_home = tmp.path().join("empty-home");
    let roster_override = tmp.path().join("override");
    let explicit = tmp.path().join("explicit");
    write_opus(&home.join(".config/horch/teammates"), "home");
    write_opus(&roster_override, "override");
    write_opus(&explicit, "explicit");
    let builtin = Roster::builtin()
        .unwrap()
        .require("opus")
        .unwrap()
        .brief_description
        .clone();
    let explicit = explicit.to_str().unwrap();

    let cases = [
        ("builtin", None, None, None),
        ("home", Some(home.as_path()), None, None),
        ("override", None, Some(roster_override.as_path()), None),
        ("explicit", None, None, Some(explicit)),
        (
            "override",
            Some(home.as_path()),
            Some(roster_override.as_path()),
            None,
        ),
        ("explicit", Some(home.as_path()), None, Some(explicit)),
        (
            "explicit",
            None,
            Some(roster_override.as_path()),
            Some(explicit),
        ),
        (
            "explicit",
            Some(home.as_path()),
            Some(roster_override.as_path()),
            Some(explicit),
        ),
    ];
    for (want, home, roster_override, explicit) in cases {
        let home = home.unwrap_or(&empty_home);
        let r = Roster::load_layered(Some(home), roster_override, explicit).unwrap();
        let got = &r.require("opus").unwrap().brief_description;
        let want = if want == "builtin" { &builtin } else { want };
        assert_eq!(
            got,
            want,
            "home={} override={roster_override:?} explicit={explicit:?}",
            home.display()
        );
    }
}

#[test]
fn arc_08_legacy_frontmatter_corpus_parses() {
    let dir = repo_teammates();
    let mut parsed = 0;
    for (stem, path) in md_files(&dir).unwrap() {
        if stem.starts_with('_') {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        parse_teammate(&stem, &text).unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
        parsed += 1;
    }
    assert!(parsed >= 33, "only {parsed} teammates parsed");
    for (stem, path) in md_files(&dir.join("_base")).unwrap() {
        let text = std::fs::read_to_string(&path).unwrap();
        parse_base(&stem, &text).unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
    }

    let fixtures = manifest_dir().join("tests/fixtures/roster");
    let text = std::fs::read_to_string(fixtures.join("pre-fallbacks/opus.md")).unwrap();
    let opus = parse_teammate("opus", &text).unwrap();
    assert!(opus.fallbacks.is_empty());
    assert_eq!(opus.effort.as_deref(), Some("medium"));

    let text = std::fs::read_to_string(fixtures.join("pre-effort/codex-sol.md")).unwrap();
    let sol = parse_teammate("codex-sol", &text).unwrap();
    assert_eq!(sol.effort, None);
    assert_eq!(sol.phase, None);
    assert!(sol.fallbacks.is_empty());
}

#[test]
fn arc_08_roster_never_calls_herdr() {
    let needles = ["herdr", "Herdr", "std::process", "std::env::var"];
    let dir = manifest_dir().join("src/roster");
    let mut scanned = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs")
            || path.file_name() == Some("tests.rs".as_ref())
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for needle in &needles {
            assert!(
                !text.contains(needle),
                "{} contains '{needle}'",
                path.display()
            );
        }
        scanned += 1;
    }
    assert!(scanned >= 9, "only {scanned} files scanned");
}

fn write_ahead(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let text = opus_saying("ahead of the binary")
        .replacen("\n---\n", "\nrequires: [no-such-tool]\n---\n", 1)
        .replace("name: opus", &format!("name: {name}"));
    let path = dir.join(format!("{name}.md"));
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn f7_builtin_roster_always_parses() {
    let r = Roster::builtin().expect("every compiled-in teammate and base parses");
    assert!(r.load_warnings().is_empty());
    assert!(r.names().len() >= 33, "{:?}", r.names());
}

#[test]
fn f7_bad_overlay_file_skips_only_that_teammate() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("teammates");
    let path = write_ahead(&dir, "newcomer");
    write_opus(&dir, "overlaid opus");

    let r = Roster::load_layered(None, Some(&dir), None).unwrap();
    assert_eq!(
        r.require("opus").unwrap().brief_description,
        "overlaid opus"
    );
    assert_eq!(r.sources, vec![dir.clone()]);
    assert!(!r.names().contains(&"newcomer"));

    let warnings = r.load_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let w = &warnings[0];
    assert!(w.contains(&path.display().to_string()), "{w}");
    assert!(w.contains("unknown variant `no-such-tool`"), "{w}");
    assert!(w.contains("teammate 'newcomer' is not available"), "{w}");

    let err = format!("{:#}", r.require("newcomer").unwrap_err());
    assert!(!err.contains("unknown teammate"), "{err}");
    assert!(err.contains("unknown variant `no-such-tool`"), "{err}");
    assert!(err.contains(&path.display().to_string()), "{err}");

    assert!(r.check().contains(w), "{:?}", r.check());
}

#[test]
fn f7_bad_override_of_builtin_falls_back_to_builtin() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("teammates");
    write_ahead(&dir, "opus");

    let r = Roster::load_layered(None, Some(&dir), None).unwrap();
    let builtin = Roster::builtin().unwrap();
    assert_eq!(
        r.require("opus").unwrap().brief_description,
        builtin.require("opus").unwrap().brief_description
    );
    let warnings = r.load_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("using the built-in 'opus' instead"),
        "{warnings:?}"
    );
    assert!(r.check().contains(&warnings[0]), "{:?}", r.check());
}

#[test]
fn f7_bad_layer_keeps_the_earlier_layer_and_a_later_layer_heals() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let user = home.join(".config/horch/teammates");
    let roster_override = tmp.path().join("override");
    let explicit = tmp.path().join("explicit");
    write_opus(&user, "from the user overlay");
    write_ahead(&roster_override, "opus");

    let r = Roster::load_layered(Some(&home), Some(&roster_override), None).unwrap();
    assert_eq!(
        r.require("opus").unwrap().brief_description,
        "from the user overlay"
    );
    let warnings = r.load_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let earlier = format!(
        "using the earlier {} instead",
        user.join("opus.md").display()
    );
    assert!(warnings[0].contains(&earlier), "{warnings:?}");

    write_opus(&explicit, "from the explicit dir");
    let r = Roster::load_layered(
        Some(&home),
        Some(&roster_override),
        Some(explicit.to_str().unwrap()),
    )
    .unwrap();
    assert_eq!(
        r.require("opus").unwrap().brief_description,
        "from the explicit dir"
    );
    assert!(r.load_warnings().is_empty(), "{:?}", r.load_warnings());
}

#[test]
fn f7_bad_base_file_keeps_the_builtin_base() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("teammates");
    std::fs::create_dir_all(dir.join("_base")).unwrap();
    let path = dir.join("_base/fleet-worker.md");
    std::fs::write(&path, "no frontmatter here\n").unwrap();

    let r = Roster::load_layered(None, Some(&dir), None).unwrap();
    let builtin = Roster::builtin().unwrap();
    assert_eq!(
        r.base("fleet-worker").unwrap().body,
        builtin.base("fleet-worker").unwrap().body
    );
    let warnings = r.load_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("base 'fleet-worker'"), "{warnings:?}");
    assert!(
        warnings[0].contains(&path.display().to_string()),
        "{warnings:?}"
    );
    assert!(r.check().contains(&warnings[0]), "{:?}", r.check());
}

#[test]
fn opus_teammates_carry_the_sr_eng_system_prompt() {
    let source =
        std::fs::read_to_string(repo_teammates().join("system_prompt/sr_eng_system_prompt.md"))
            .unwrap();
    let builtin = Roster::builtin().unwrap();
    let opus: Vec<_> = builtin
        .teammates
        .values()
        .filter(|t| t.model.as_deref() == Some("opus"))
        .collect();
    assert!(!opus.is_empty());
    for t in opus {
        assert_eq!(
            t.system_prompt.as_deref(),
            Some("sr_eng_system_prompt"),
            "{}",
            t.name
        );
        assert_eq!(
            t.system_prompt_text.as_deref(),
            Some(source.as_str()),
            "{}",
            t.name
        );
    }

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("teammates");
    std::fs::create_dir_all(dir.join("system_prompt")).unwrap();
    std::fs::write(
        dir.join("system_prompt/sr_eng_system_prompt.md"),
        "overlaid\n",
    )
    .unwrap();
    let r = Roster::load_layered(None, Some(&dir), None).unwrap();
    assert_eq!(
        r.require("opus").unwrap().system_prompt_text.as_deref(),
        Some("overlaid\n")
    );
}

#[test]
fn check_refuses_an_unknown_or_non_claude_system_prompt() {
    let mut r = Roster::builtin().unwrap();
    r.teammates.get_mut("opus").unwrap().system_prompt = Some("nope".into());
    r.teammates.get_mut("codex-sol").unwrap().system_prompt = Some("sr_eng_system_prompt".into());
    let problems = r.check();
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("opus: system_prompt 'nope' is not a file")),
        "{problems:#?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("codex-sol:") && p.contains("system_prompt")),
        "{problems:#?}"
    );
}

fn with_skill_links(links: &str) -> String {
    format!(
        "---\nname: x\nbrief_description: X\nagent: claude\nmodel: opus\n\
         skill_links:\n{links}---\nbody"
    )
}

#[test]
fn skill_links_parse_every_entry_field_and_predicate() {
    use super::teammate::{LinkWhenPredicate, SkillLinkClass, SkillLinkSpec};
    use super::Phase;
    let text = with_skill_links(
        "  tdd:\n    class: gating\n    when:\n      - always\n      \
         - file_glob: \"*.rs\"\n      - ticket_keyword: regression\n      \
         - phase: implementation\n      - event: claim\n    \
         body_source: persona_body\n    note: the persona reads it\n  \
         debug:\n    class: informational\n    when: [always]\n",
    );
    let t = parse_teammate("x", &text).unwrap();
    let tdd = SkillLinkSpec {
        class: Some(SkillLinkClass::Gating),
        when: vec![
            LinkWhenPredicate::Always,
            LinkWhenPredicate::FileGlob("*.rs".into()),
            LinkWhenPredicate::TicketKeyword("regression".into()),
            LinkWhenPredicate::Phase(Phase::Implementation),
            LinkWhenPredicate::Event("claim".into()),
        ],
        body_source: Some("persona_body".into()),
        note: Some("the persona reads it".into()),
    };
    let debug = SkillLinkSpec {
        class: Some(SkillLinkClass::Informational),
        when: vec![LinkWhenPredicate::Always],
        body_source: None,
        note: None,
    };
    assert_eq!(
        t.skill_links,
        [("debug".to_string(), debug), ("tdd".to_string(), tdd)].into()
    );
}

#[test]
fn a_teammate_without_skill_links_has_none() {
    let text = "---\nname: x\nbrief_description: X\nagent: claude\nmodel: opus\n---\nbody";
    assert!(parse_teammate("x", text).unwrap().skill_links.is_empty());
}

#[test]
fn skill_links_refuse_an_unknown_entry_key() {
    let text = with_skill_links("  tdd:\n    when: [always]\n    reason: typo\n");
    let message = format!("{:#}", parse_teammate("x", &text).unwrap_err());
    assert!(message.contains("unknown field `reason`"), "{message}");
}

#[test]
fn skill_links_refuse_an_unknown_class() {
    let text = with_skill_links("  tdd:\n    class: blocking\n    when: [always]\n");
    let message = format!("{:#}", parse_teammate("x", &text).unwrap_err());
    assert!(message.contains("unknown variant `blocking`"), "{message}");
}

#[test]
fn skill_links_refuse_an_unknown_predicate() {
    let text = with_skill_links("  tdd:\n    when:\n      - weekday: monday\n");
    let message = format!("{:#}", parse_teammate("x", &text).unwrap_err());
    assert!(message.contains("unknown predicate `weekday`"), "{message}");
}

#[test]
fn skill_links_refuse_a_predicate_with_two_keys() {
    let text = with_skill_links("  tdd:\n    when:\n      - {event: claim, phase: plan}\n");
    let message = format!("{:#}", parse_teammate("x", &text).unwrap_err());
    assert!(
        message.contains("a predicate has exactly 1 key, not [event, phase]"),
        "{message}"
    );
}

struct Coverage {
    _tmp: tempfile::TempDir,
    skills: PathBuf,
    teammates: PathBuf,
}

impl Coverage {
    fn new() -> Coverage {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let skills = root.join("skills");
        let dir = skills.join("zeta");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: zeta\ndescription: The zeta skill for coverage tests.\n---\n# Zeta\nBody\n",
        )
        .unwrap();
        let teammates = root.join("teammates");
        std::fs::create_dir_all(&teammates).unwrap();
        Coverage {
            _tmp: tmp,
            skills,
            teammates,
        }
    }

    fn with_teammate(self, extra: &str) -> Coverage {
        let text = format!(
            "---\nname: zeta-user\nbrief_description: Uses zeta.\noffered: false\n\
             base: fleet-worker\nagent: claude\nmodel: sonnet\ncategories: [general]\n{extra}---\nbody\n"
        );
        std::fs::write(self.teammates.join("zeta-user.md"), text).unwrap();
        self
    }

    fn catalog(&self) -> crate::skills::SkillCatalog {
        let holder = super::Teammate {
            name: "skills-dir".into(),
            operator_skills: Some(super::OperatorSkills {
                dir: self.skills.display().to_string(),
                names: vec!["zeta".into()],
            }),
            ..super::Teammate::default()
        };
        crate::skills::SkillCatalog::bundled()
            .unwrap()
            .with_host_skills(&holder, None)
            .unwrap()
    }

    fn roster(&self) -> Roster {
        let dir = self.teammates.to_str().unwrap();
        Roster::load_layered(None, None, Some(dir))
            .unwrap()
            .with_skill_catalog(self.catalog())
    }

    fn gaps(&self) -> crate::skill_graph::GapReport {
        use crate::skill_graph::{assemble, build_gap_report, Inputs, SkillsFrom, TeammatesFrom};
        let catalog = self.catalog();
        let roster = self.roster();
        let inputs = Inputs::load(
            SkillsFrom::Catalog(&catalog),
            TeammatesFrom::Roster(&roster),
        )
        .unwrap();
        build_gap_report(&assemble(&inputs), None)
    }
}

fn unlinked_zeta(problems: &[String]) -> bool {
    problems
        .iter()
        .any(|p| p.contains("'zeta'") && p.contains("no teammate link"))
}

fn assert_linked(gaps: &crate::skill_graph::GapReport) {
    let unlinked = gaps
        .entries
        .iter()
        .any(|e| e.kind == crate::skill_graph::GapKind::UnlinkedSkill && e.node == "skill:zeta");
    assert!(!unlinked, "{gaps:#?}");
}

#[test]
fn check_refuses_a_skill_that_no_teammate_links() {
    let problems = Coverage::new().roster().check();
    assert!(unlinked_zeta(&problems), "{problems:#?}");
}

#[test]
fn check_does_not_count_a_disabled_skill_as_a_link() {
    let coverage = Coverage::new().with_teammate("disabled_skills: [\"horch:zeta\"]\n");
    let problems = coverage.roster().check();
    assert!(unlinked_zeta(&problems), "{problems:#?}");
}

#[test]
fn check_accepts_a_skill_offered_only_and_the_gap_report_counts_it_as_linked() {
    let coverage = Coverage::new()
        .with_teammate("available_skills: [zeta]\nskill_links:\n  zeta:\n    when: [always]\n");
    let problems = coverage.roster().check();
    assert!(problems.is_empty(), "{problems:#?}");
    assert_linked(&coverage.gaps());
}

#[test]
fn check_accepts_a_skill_named_only_in_the_body_and_the_gap_report_counts_it_as_linked() {
    let coverage = Coverage::new().with_teammate(
        "skill_links:\n  zeta:\n    when: [always]\n    body_source: persona_body\n",
    );
    let problems = coverage.roster().check();
    assert!(problems.is_empty(), "{problems:#?}");
    assert_linked(&coverage.gaps());
}

#[test]
fn check_refuses_a_skill_link_to_an_unknown_skill() {
    let coverage = Coverage::new().with_teammate(
        "available_skills: [zeta]\nskill_links:\n  zeta:\n    when: [always]\n  \
         nope:\n    when: [always]\n    body_source: persona_body\n",
    );
    let problems = coverage.roster().check();
    let unknown = "zeta-user: skill_links names 'nope', which is not a catalog skill";
    assert!(problems.iter().any(|p| p == unknown), "{problems:#?}");
}

#[test]
fn check_refuses_a_skill_link_without_body_source_that_nothing_activates() {
    let coverage = Coverage::new().with_teammate(
        "available_skills: [zeta]\nskill_links:\n  zeta:\n    when: [always]\n  \
         blender-sculpting:\n    when: [always]\n",
    );
    let problems = coverage.roster().check();
    let phantom = "zeta-user: skill_links 'blender-sculpting'";
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with(phantom) && p.contains("body_source")),
        "{problems:#?}"
    );
}
