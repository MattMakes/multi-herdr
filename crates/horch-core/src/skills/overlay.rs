use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::catalog::SkillCatalog;
use super::selection::{dropped_name, operator_names, phased_names};
use crate::roster::{Teammate, ORCHESTRATOR_ONLY_SKILLS};

pub const FILE: &str = ".fleet/skills.toml";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    pub add: Vec<String>,
    pub drop: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillsOverlay {
    pub path: PathBuf,
    pub project: Rules,
    pub roles: BTreeMap<String, Rules>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub teammate: Teammate,
    pub problems: Vec<String>,
}

impl SkillsOverlay {
    pub fn path_in(project: &Path) -> PathBuf {
        project.join(FILE)
    }

    pub fn read(project: &Path) -> Result<Option<Self>> {
        let path = Self::path_in(project);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("{}", path.display())),
        };
        let (project, roles) = parse(&text).with_context(|| format!("{}", path.display()))?;
        Ok(Some(Self {
            path,
            project,
            roles,
        }))
    }

    pub fn problems(&self, catalog: &SkillCatalog) -> Vec<String> {
        std::iter::once(&self.project)
            .chain(self.roles.values())
            .flat_map(|rules| self.rule_problems(rules, catalog))
            .collect()
    }

    pub fn apply(&self, teammate: &Teammate, catalog: &SkillCatalog) -> Applied {
        let mut out = Applied {
            teammate: teammate.clone(),
            problems: Vec::new(),
        };
        let role = self.roles.get(&teammate.name);
        for rules in std::iter::once(&self.project).chain(role) {
            out.problems.extend(self.rule_problems(rules, catalog));
            apply_rules(&mut out.teammate, rules, catalog);
        }
        out
    }

    fn rule_problems(&self, rules: &Rules, catalog: &SkillCatalog) -> Vec<String> {
        let add = rules
            .add
            .iter()
            .map(|id| ("add", id, add_problem(id, catalog)));
        let drop = rules
            .drop
            .iter()
            .map(|id| ("drop", id, unknown_problem(id, catalog)));
        add.chain(drop)
            .filter_map(|(key, id, why)| {
                why.map(|why| format!("{}: {key} names '{id}', {why}", self.path.display()))
            })
            .collect()
    }
}

fn unknown_problem(id: &str, catalog: &SkillCatalog) -> Option<&'static str> {
    catalog
        .lookup(id)
        .is_none()
        .then_some("which is not in the skill catalog; list skills with horch skills")
}

fn add_problem(id: &str, catalog: &SkillCatalog) -> Option<&'static str> {
    if ORCHESTRATOR_ONLY_SKILLS.contains(&id) {
        return Some("which belongs to the orchestrator only");
    }
    unknown_problem(id, catalog)
}

fn apply_rules(t: &mut Teammate, rules: &Rules, catalog: &SkillCatalog) {
    for id in &rules.add {
        if add_problem(id, catalog).is_none() {
            add(t, id);
        }
    }
    for id in &rules.drop {
        if unknown_problem(id, catalog).is_none() {
            drop(t, id);
        }
    }
}

fn add(t: &mut Teammate, id: &str) {
    t.disabled_skills.retain(|d| *d != dropped_name(id));
    t.available_skills.retain(|s| s != id);
    let expected = t.skills.iter().any(|s| s == id) || operator_names(t).any(|s| s == id);
    if !expected {
        t.skills.push(id.to_owned());
    }
}

fn drop(t: &mut Teammate, id: &str) {
    t.skills.retain(|s| s != id);
    t.available_skills.retain(|s| s != id);
    if phased_names(t, t.phase).contains(id) {
        t.disabled_skills.push(dropped_name(id));
    }
}

#[derive(Default)]
struct Parsed {
    project: Rules,
    roles: BTreeMap<String, Rules>,
    role: Option<String>,
    seen: BTreeSet<(Option<String>, String)>,
}

fn parse(text: &str) -> Result<(Rules, BTreeMap<String, Rules>)> {
    let mut out = Parsed::default();
    let mut lines = text.lines().map(code_of).enumerate();
    while let Some((at, line)) = lines.next() {
        let mut statement = line.to_owned();
        while is_open_list(&statement) {
            let Some((_, more)) = lines.next() else {
                break;
            };
            statement.push(' ');
            statement.push_str(more);
        }
        out.statement(&statement)
            .with_context(|| format!("line {}", at + 1))?;
    }
    Ok((out.project, out.roles))
}

fn code_of(line: &str) -> &str {
    line.split('#').next().unwrap_or_default().trim()
}

fn is_open_list(statement: &str) -> bool {
    statement
        .split_once('=')
        .is_some_and(|(_, value)| value.trim().starts_with('[') && !value.contains(']'))
}

impl Parsed {
    fn statement(&mut self, statement: &str) -> Result<()> {
        if statement.is_empty() {
            return Ok(());
        }
        if statement.starts_with('[') {
            return self.open_role(statement);
        }
        let Some((key, value)) = statement.split_once('=') else {
            bail!("'{statement}' is not a [role.<persona>] table, an add list or a drop list");
        };
        self.set(key.trim(), value.trim())
    }

    fn open_role(&mut self, header: &str) -> Result<()> {
        let persona = header
            .strip_prefix("[role.")
            .and_then(|h| h.strip_suffix(']'))
            .map(|name| quoted(name).unwrap_or(name))
            .filter(|name| !name.is_empty() && name.chars().all(is_persona_char));
        let Some(persona) = persona else {
            bail!("'{header}' is not a [role.<persona>] table");
        };
        if self.roles.contains_key(persona) {
            bail!("'{header}' is in the file 2 times");
        }
        self.roles.insert(persona.to_owned(), Rules::default());
        self.role = Some(persona.to_owned());
        Ok(())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<()> {
        if !self.seen.insert((self.role.clone(), key.to_owned())) {
            bail!("'{key}' is in the table 2 times");
        }
        let rules = match &self.role {
            Some(role) => self.roles.entry(role.clone()).or_default(),
            None => &mut self.project,
        };
        let list = match key {
            "add" => &mut rules.add,
            "drop" => &mut rules.drop,
            _ => bail!("unknown key '{key}'; known keys: add, drop"),
        };
        match ids(value) {
            Some(ids) => *list = ids,
            None => bail!("'{key}' must be a list of skill ids in quotes"),
        }
        Ok(())
    }
}

fn is_persona_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_')
}

fn ids(value: &str) -> Option<Vec<String>> {
    let body = value.strip_prefix('[')?.strip_suffix(']')?.trim();
    let body = body.strip_suffix(',').unwrap_or(body);
    if body.is_empty() {
        return (!value.contains(',')).then(Vec::new);
    }
    body.split(',')
        .map(|item| quoted(item.trim()).map(str::to_owned))
        .collect()
}

fn quoted(text: &str) -> Option<&str> {
    ['"', '\'']
        .into_iter()
        .find_map(|q| text.strip_prefix(q)?.strip_suffix(q))
        .filter(|inner| !inner.contains(['"', '\'', '\\']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::Phase;
    use crate::skills::{Bundle, SkillResolution};

    const GODOT: &str = "godot-build-verify";

    fn project(text: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let path = SkillsOverlay::path_in(tmp.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        tmp
    }

    fn persona() -> Teammate {
        Teammate {
            name: "opus".into(),
            phase: Some(Phase::Plan),
            skills: vec!["tdd".into()],
            available_skills: vec!["trace".into()],
            ..Teammate::default()
        }
    }

    fn applied(text: &str) -> Applied {
        let dir = project(text);
        SkillsOverlay::read(dir.path())
            .unwrap()
            .unwrap()
            .apply(&persona(), &SkillCatalog::bundled().unwrap())
    }

    fn activated(t: &Teammate) -> Vec<String> {
        let skills =
            SkillResolution::read(SkillCatalog::bundled().unwrap(), Some(t), None, |_| Ok(()))
                .unwrap();
        let plan = skills.plan(t).unwrap();
        let ids: Vec<String> = plan.activated_ids().into_iter().map(String::from).collect();
        assert_eq!(ids, crate::skills::selected(t).unwrap());
        ids
    }

    #[test]
    fn add_puts_the_skill_in_the_bundle_and_in_the_expected_list() {
        let out = applied("add = [\"godot-build-verify\", \"trace\", \"pre-flight\", \"tdd\"]\n");
        assert_eq!(out.problems, Vec::<String>::new());
        assert_eq!(out.teammate.skills, ["tdd", GODOT, "trace", "pre-flight"]);
        assert_eq!(
            activated(&out.teammate),
            [
                "create-plan",
                GODOT,
                "handoff",
                "pre-flight",
                "tdd",
                "trace"
            ]
        );
        let state = tempfile::tempdir().unwrap();
        let bundle = Bundle::install(state.path(), &out.teammate)
            .unwrap()
            .unwrap();
        assert!(bundle.skills_dir().join(GODOT).join("SKILL.md").is_file());
        let brief = bundle.briefing_in(&out.teammate, None);
        for id in &out.teammate.skills {
            assert!(
                brief.contains(&format!("\n- horch:{id}: ")),
                "{id}: {brief}"
            );
        }
    }

    #[test]
    fn drop_removes_expected_available_and_phase_skills() {
        let out = applied("drop = [\"tdd\", \"trace\", \"pre-flight\", \"debug\"]\n");
        assert_eq!(out.problems, Vec::<String>::new());
        assert_eq!(activated(&out.teammate), ["create-plan", "handoff"]);
        assert_eq!(out.teammate.disabled_skills, ["horch:pre-flight"]);
    }

    #[test]
    fn drop_wins_over_add_in_the_same_table() {
        let out = applied("add = [\"trace\"]\ndrop = [\"trace\"]\n");
        assert!(!activated(&out.teammate).contains(&"trace".into()));
    }

    #[test]
    fn the_role_table_applies_after_the_project_rules_and_only_to_its_persona() {
        let out = applied(
            "add = [\"debug\"]\ndrop = [\"pre-flight\", \"tdd\"]\n\
             [role.opus]\nadd = [\"pre-flight\", \"godot-build-verify\"]\ndrop = [\"debug\"]\n\
             [role.sonnet-2]\ndrop = [\"handoff\"]\n",
        );
        assert_eq!(out.problems, Vec::<String>::new());
        assert_eq!(
            activated(&out.teammate),
            ["create-plan", GODOT, "handoff", "pre-flight", "trace"]
        );
        assert_eq!(out.teammate.skills, ["pre-flight", GODOT]);
    }

    #[test]
    fn an_unknown_id_is_a_problem_with_the_path_and_the_other_ids_apply() {
        let dir = project(
            "add = [\"no-such-add\", \"debug\", \"orchestrate\"]\ndrop = [\"no-such-drop\"]\n\
             [role.sonnet]\nadd = [\"no-such-role-skill\"]\n",
        );
        let overlay = SkillsOverlay::read(dir.path()).unwrap().unwrap();
        let catalog = SkillCatalog::bundled().unwrap();
        let out = overlay.apply(&persona(), &catalog);
        assert_eq!(out.teammate.skills, ["tdd", "debug"]);
        let path = overlay.path.display().to_string();
        assert!(path.ends_with("skills.toml"), "{path}");
        let names = ["no-such-add", "orchestrate", "no-such-drop"];
        assert_eq!(out.problems.len(), names.len(), "{:?}", out.problems);
        for (problem, name) in out.problems.iter().zip(names) {
            assert!(problem.starts_with(&path), "{problem}");
            assert!(problem.contains(&format!("'{name}'")), "{problem}");
        }
        let all = overlay.problems(&catalog);
        assert_eq!(all.len(), 4, "{all:?}");
        assert!(all[3].contains("'no-such-role-skill'"), "{all:?}");
    }

    #[test]
    fn the_file_refuses_ddd_orchestrate_because_it_belongs_to_the_orchestrator() {
        let out = applied("add = [\"ddd-orchestrate\", \"debug\"]\n");
        assert_eq!(out.teammate.skills, ["tdd", "debug"]);
        assert_eq!(out.problems.len(), 1, "{:?}", out.problems);
        assert!(
            out.problems[0].ends_with("'ddd-orchestrate', which belongs to the orchestrator only"),
            "{:?}",
            out.problems
        );
    }

    #[test]
    fn a_project_without_the_file_has_no_overlay() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(SkillsOverlay::read(tmp.path()).unwrap(), None);
    }

    #[test]
    fn comments_quotes_and_lists_on_several_lines_are_read() {
        let dir = project(
            "# skills\nadd = [ # both\n  \"tdd\", # first\n  'trace',\n]\ndrop = []\n\n\
             [role.\"opus\"]\ndrop=[\"debug\"]\n",
        );
        let overlay = SkillsOverlay::read(dir.path()).unwrap().unwrap();
        assert_eq!(overlay.project.add, ["tdd", "trace"]);
        assert!(overlay.project.drop.is_empty());
        assert_eq!(overlay.roles["opus"].drop, ["debug"]);
    }

    #[test]
    fn a_file_that_is_not_an_overlay_is_an_error_with_the_path() {
        for (text, why) in [
            ("add = [", "'add' must be a list"),
            ("add = [,]", "'add' must be a list"),
            ("add = \"tdd\"\n", "'add' must be a list"),
            ("add = [\"a\" \"b\"]\n", "'add' must be a list"),
            ("drop = [1]\n", "'drop' must be a list"),
            ("adds = [\"tdd\"]\n", "unknown key 'adds'"),
            (
                "add = []\nadd = []\n",
                "line 2: 'add' is in the table 2 times",
            ),
            ("role = 1\n", "unknown key 'role'"),
            ("[role]\n", "'[role]' is not a [role.<persona>] table"),
            ("[role.a.b]\n", "is not a [role.<persona>] table"),
            ("[role.a]\n[role.a]\n", "is in the file 2 times"),
            ("[role.opus]\nkeep = [\"tdd\"]\n", "unknown key 'keep'"),
            ("tdd\n", "'tdd' is not a"),
        ] {
            let dir = project(text);
            let err = format!("{:#}", SkillsOverlay::read(dir.path()).unwrap_err());
            assert!(err.contains(why), "{text}: {err}");
            assert!(err.contains("skills.toml"), "{text}: {err}");
        }
    }
}
