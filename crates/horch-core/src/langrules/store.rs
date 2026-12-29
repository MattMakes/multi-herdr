use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use horch_marketplace::yaml;
use serde::Deserialize;

use super::rule::{self, Level, Rule, State};
use crate::fsx;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub claude_mirror: bool,
    pub prompt_max_bytes: usize,
    pub max_rule_bytes: usize,
    pub auto_apply: bool,
    pub archive_after_clean_runs: u32,
    pub remove_after_clean_runs: u32,
    pub remove_after_days: u32,
    pub reword_after_found: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            claude_mirror: true,
            prompt_max_bytes: 6000,
            max_rule_bytes: 2000,
            auto_apply: true,
            archive_after_clean_runs: 5,
            remove_after_clean_runs: 5,
            remove_after_days: 180,
            reword_after_found: 2,
        }
    }
}

#[derive(Debug, Default)]
pub struct Loaded {
    pub rules: Vec<Rule>,
    pub problems: Vec<String>,
}

const CONFIG_FORMAT: u64 = 1;
const CONFIG_FILE: &str = "config.yaml";
const PROPOSALS: &str = "proposals";
const RULE_FILE_MODE: u32 = 0o644;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    #[serde(rename = "horch-rules-config")]
    format: Option<u64>,
    claude_mirror: Option<bool>,
    prompt_max_bytes: Option<usize>,
    max_rule_bytes: Option<usize>,
    auto_apply: Option<bool>,
    archive_after_clean_runs: Option<u32>,
    remove_after_clean_runs: Option<u32>,
    remove_after_days: Option<u32>,
    reword_after_found: Option<u32>,
}

pub fn load_config(user_root: &Path, project_root: Option<&Path>) -> Result<Config> {
    let mut config = Config::default();
    for root in roots(user_root, project_root).rev() {
        if let Some(file) = read_config(&root.0.join(CONFIG_FILE))? {
            file.apply(&mut config);
        }
    }
    Ok(config)
}

pub fn load(user_root: &Path, project_root: Option<&Path>) -> Loaded {
    let mut loaded = Loaded::default();
    for (root, level) in roots(user_root, project_root) {
        for folder in [root.to_path_buf(), root.join(PROPOSALS)] {
            for path in rule_files(&folder) {
                match read_rule(&path, level) {
                    Ok(rule) => loaded.rules.push(rule),
                    Err(e) => loaded.problems.push(format!("{}: {e:#}", path.display())),
                }
            }
        }
    }
    loaded
        .rules
        .sort_by(|a, b| (a.level, &a.id).cmp(&(b.level, &b.id)));
    loaded
}

pub fn write_rule(store_root: &Path, rule: &Rule) -> Result<Rule> {
    let folder = match rule.state {
        State::Proposed => store_root.join(PROPOSALS),
        State::Active | State::Archived => store_root.to_path_buf(),
    };
    let path = folder.join(format!("{}.md", rule.id));
    let text = rule::to_text(rule, &rule.extra);
    let written = rule::parse(&rule.id, rule.level, &path, &text)?;
    let max_rule_bytes = load_config(store_root, None)?.max_rule_bytes;
    let found = rule::problems(&written, max_rule_bytes);
    if !found.is_empty() {
        bail!("rule '{}' is not written: {}", rule.id, found.join("; "));
    }
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    fsx::write_atomic(&path, text.as_bytes(), RULE_FILE_MODE)?;
    Ok(written)
}

pub fn delete_rule(store_root: &Path, id: &str) -> Result<()> {
    let path = store_root.join(format!("{id}.md"));
    fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))
}

pub fn store_root<'a>(
    level: Level,
    user_root: &'a Path,
    project_root: Option<&'a Path>,
) -> &'a Path {
    match (level, project_root) {
        (Level::Project, Some(project)) => project,
        _ => user_root,
    }
}

impl ConfigFile {
    fn apply(self, config: &mut Config) {
        fn set<T>(slot: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *slot = value;
            }
        }
        set(&mut config.claude_mirror, self.claude_mirror);
        set(&mut config.prompt_max_bytes, self.prompt_max_bytes);
        set(&mut config.max_rule_bytes, self.max_rule_bytes);
        set(&mut config.auto_apply, self.auto_apply);
        set(
            &mut config.archive_after_clean_runs,
            self.archive_after_clean_runs,
        );
        set(
            &mut config.remove_after_clean_runs,
            self.remove_after_clean_runs,
        );
        set(&mut config.remove_after_days, self.remove_after_days);
        set(&mut config.reword_after_found, self.reword_after_found);
    }
}

fn roots<'a>(
    user_root: &'a Path,
    project_root: Option<&'a Path>,
) -> impl DoubleEndedIterator<Item = (&'a Path, Level)> {
    project_root
        .map(|p| (p, Level::Project))
        .into_iter()
        .chain(std::iter::once((user_root, Level::User)))
}

fn read_config(path: &Path) -> Result<Option<ConfigFile>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    if text.trim().is_empty() {
        return Ok(Some(ConfigFile::default()));
    }
    let file: ConfigFile =
        yaml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    if let Some(format) = file.format.filter(|f| *f > CONFIG_FORMAT) {
        bail!(
            "{}: this horch is too old for rules config format {format}",
            path.display()
        );
    }
    Ok(Some(file))
}

fn rule_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    files
}

fn read_rule(path: &Path, level: Level) -> Result<Rule> {
    let text = fs::read_to_string(path).context("reading the file")?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    rule::parse(stem, level, path, &text)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn rule_text(id: &str) -> String {
        format!("---\nhorch-rule: 1\nid: {id}\nlanguage: rust\npaths: [\"**/*.rs\"]\nstate: active\n---\n# Rule {id}.\n")
    }

    fn parsed(id: &str, text: &str) -> Rule {
        rule::parse(id, Level::User, Path::new("in.md"), text).unwrap()
    }

    #[test]
    fn write_rule_refuses_a_rule_with_problems_and_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let bad = rule_text("rust-b").replace("**/*.rs", "src/*.rs");
        let err = format!(
            "{:#}",
            write_rule(home.path(), &parsed("rust-b", &bad)).unwrap_err()
        );
        assert!(err.contains("pattern 'src/*.rs'"), "{err}");
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
    }

    #[test]
    fn write_then_load_gives_the_rule() {
        let home = tempfile::tempdir().unwrap();
        let active = parsed("rust-b", &rule_text("rust-b"));
        let written = write_rule(home.path(), &active).unwrap();
        assert_eq!(written.source, home.path().join("rust-b.md"));
        let proposal = parsed(
            "rust-c",
            &rule_text("rust-c").replace("state: active", "state: proposed"),
        );
        let path = write_rule(home.path(), &proposal).unwrap().source;
        assert_eq!(path, home.path().join("proposals").join("rust-c.md"));
        let loaded = load(home.path(), None);
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        assert_eq!(loaded.rules[0], written);
        assert_eq!(loaded.rules[1].id, "rust-c");
        delete_rule(home.path(), "rust-b").unwrap();
        assert_eq!(load(home.path(), None).rules.len(), 1);
    }

    #[test]
    fn an_absent_store_loads_no_rule_and_no_problem() {
        let home = tempfile::tempdir().unwrap();
        let user = home.path().join("user");
        let project = home.path().join("project");
        let loaded = load(&user, Some(&project));
        assert!(loaded.rules.is_empty());
        assert!(loaded.problems.is_empty());
        assert_eq!(
            load_config(&user, Some(&project)).unwrap(),
            Config::default()
        );
    }

    #[test]
    fn a_project_config_key_overrides_the_user_key() {
        let home = tempfile::tempdir().unwrap();
        let (user, project) = (home.path().join("user"), home.path().join("project"));
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&project).unwrap();
        fs::write(
            user.join("config.yaml"),
            "horch-rules-config: 1\nprompt_max_bytes: 100\nmax_rule_bytes: 50\n",
        )
        .unwrap();
        fs::write(project.join("config.yaml"), "prompt_max_bytes: 300\n").unwrap();
        let config = load_config(&user, Some(&project)).unwrap();
        assert_eq!(config.prompt_max_bytes, 300);
        assert_eq!(config.max_rule_bytes, 50);
        assert!(config.claude_mirror);
    }

    #[test]
    fn an_unknown_config_key_or_a_higher_version_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("config.yaml"), "prompt_bytes: 1\n").unwrap();
        let err = format!("{:#}", load_config(home.path(), None).unwrap_err());
        assert!(err.contains("prompt_bytes"), "{err}");
        fs::write(home.path().join("config.yaml"), "horch-rules-config: 2\n").unwrap();
        let err = format!("{:#}", load_config(home.path(), None).unwrap_err());
        assert!(err.contains("too old"), "{err}");
    }

    #[test]
    fn a_file_that_does_not_parse_is_a_problem_and_the_others_load() {
        let home = tempfile::tempdir().unwrap();
        let (user, project) = (home.path().join("user"), home.path().join("project"));
        fs::create_dir_all(user.join("proposals")).unwrap();
        fs::create_dir_all(&project).unwrap();
        fs::write(user.join("rust-b.md"), rule_text("rust-b")).unwrap();
        fs::write(
            user.join("proposals").join("rust-c.md"),
            rule_text("rust-c"),
        )
        .unwrap();
        fs::write(user.join("notes.txt"), "not a rule").unwrap();
        fs::write(project.join("rust-z.md"), rule_text("rust-z")).unwrap();
        fs::write(project.join("broken.md"), "no frontmatter").unwrap();
        let loaded = load(&user, Some(&project));
        let order: Vec<(&str, Level)> = loaded
            .rules
            .iter()
            .map(|r| (r.id.as_str(), r.level))
            .collect();
        assert_eq!(
            order,
            [
                ("rust-z", Level::Project),
                ("rust-b", Level::User),
                ("rust-c", Level::User)
            ]
        );
        assert_eq!(loaded.problems.len(), 1, "{:?}", loaded.problems);
        assert!(
            loaded.problems[0].starts_with(&format!("{}: ", project.join("broken.md").display()))
        );
    }
}
