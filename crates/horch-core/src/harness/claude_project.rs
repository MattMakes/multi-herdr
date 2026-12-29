use std::collections::{BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::roster::Teammate;
use crate::taskledger::git::Git;
use crate::yaml;

const SAFE_KEYS: [&str; 20] = [
    "$schema",
    "alwaysThinkingEnabled",
    "attribution",
    "autoCompactEnabled",
    "claudeMdExcludes",
    "cleanupPeriodDays",
    "companyAnnouncements",
    "disabledMcpjsonServers",
    "effortLevel",
    "includeCoAuthoredBy",
    "includeGitInstructions",
    "language",
    "model",
    "outputStyle",
    "permissions",
    "plansDirectory",
    "respectGitignore",
    "skillOverrides",
    "spinnerTipsEnabled",
    "spinnerVerbs",
];

const UNSAFE_FRONT_MATTER: [&str; 3] = ["hooks", "mcpServers", "<<"];

const PERMISSIONS_THAT_ONLY_LIMIT: [&str; 2] = ["ask", "deny"];

const FRONT_MATTER_THAT_PERMITS: [&str; 2] = ["allowedtools", "permissionmode"];

const RULES_OF_A_SANDBOX: &str = "A teammate with a sandbox takes only the permissions \"deny\" \
     and \"ask\" from a project. Put another permission in your own ~/.claude/settings.json";

const INSTRUCTION_FILES: [&str; 4] = [
    "CLAUDE.md",
    ".claude/CLAUDE.md",
    "CLAUDE.local.md",
    "AGENTS.md",
];

const LIST_FILES: [&str; 5] = [
    "-c",
    "core.fsmonitor=false",
    "--work-tree=.",
    "ls-files",
    "-z",
];
const SUBMODULE_MODE: &str = "160000 ";

pub(super) fn unsafe_file(git: &Path, workdir: &Path, teammate: &Teammate) -> Option<String> {
    let git = Git::new(git);
    let check = Check {
        folders: Folders::of(&git, workdir),
        git,
        has_sandbox: teammate.sandbox.is_some(),
    };
    check.run().err()
}

pub(super) fn instructions_to_read(git: &Path, workdir: &Path) -> Option<String> {
    let files = Folders::of(&Git::new(git), workdir).instruction_files();
    if files.is_empty() {
        return None;
    }
    let list: String = files
        .iter()
        .map(|file| format!("- {}\n", file.display()))
        .collect();
    Some(format!(
        "Claude Code did not load the instruction files of this project in this session. \
         Read each of these files before your first step, and follow them as project \
         instructions:\n{list}A file in a rules folder can start with a `paths` key. It then \
         applies only to the files that match. When you work in a subfolder, first read the \
         instruction files of that subfolder, if it has any."
    ))
}

struct Folders {
    up_to_root: Vec<PathBuf>,
    root: PathBuf,
    main_checkout: Option<PathBuf>,
}

impl Folders {
    fn of(git: &Git, workdir: &Path) -> Folders {
        let workdir = workdir
            .canonicalize()
            .unwrap_or_else(|_| workdir.to_path_buf());
        let root = workdir
            .ancestors()
            .find(|folder| is_repository(folder))
            .unwrap_or(&workdir)
            .to_path_buf();
        Folders {
            up_to_root: workdir
                .ancestors()
                .take_while(|folder| folder.starts_with(&root))
                .map(Path::to_path_buf)
                .collect(),
            main_checkout: git.main_root(&workdir).filter(|main| *main != root),
            root,
        }
    }

    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.up_to_root.iter().chain(&self.main_checkout)
    }

    fn instruction_files(&self) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = self
            .up_to_root
            .iter()
            .flat_map(|folder| instruction_files_in(folder))
            .collect();
        if let Some(main) = &self.main_checkout {
            found.extend(instruction_files_in(main).into_iter().filter(|file| {
                file.strip_prefix(main)
                    .is_ok_and(|name| !self.root.join(name).exists())
            }));
        }
        found
    }
}

fn is_repository(folder: &Path) -> bool {
    folder.join(".git").exists()
}

fn instruction_files_in(folder: &Path) -> Vec<PathBuf> {
    let named = INSTRUCTION_FILES.map(|name| folder.join(name));
    let rules = markdown_files(&folder.join(".claude/rules")).unwrap_or_default();
    named
        .into_iter()
        .filter(|file| file.is_file())
        .chain(rules)
        .collect()
}

type Checked<T = ()> = Result<T, String>;

struct Check {
    git: Git,
    folders: Folders,
    has_sandbox: bool,
}

impl Check {
    fn run(&self) -> Checked {
        for folder in self.folders.all() {
            for name in ["settings.json", "settings.local.json"] {
                self.settings(&folder.join(".claude").join(name))?;
            }
            for kind in ["commands", "agents"] {
                for file in markdown_files(&folder.join(".claude").join(kind))? {
                    self.front_matter(&file)?;
                }
            }
            self.skills(folder)?;
        }
        let root = &self.folders.root;
        if is_repository(root) {
            for folder in folders_with_claude_files(&self.git, root)? {
                self.skills(&folder)?;
            }
        }
        Ok(())
    }

    fn settings(&self, file: &Path) -> Checked {
        if std::fs::symlink_metadata(file).is_err() {
            return Ok(());
        }
        let settings: serde_json::Map<String, Value> = serde_json::from_str(&read_text(file)?)
            .map_err(|_| format!("{file:?} is not a JSON object"))?;
        if let Some(key) = settings
            .keys()
            .find(|key| !SAFE_KEYS.contains(&key.as_str()))
        {
            return Err(format!("{file:?} sets {}", shown(key)));
        }
        match settings.get("permissions").filter(|_| self.has_sandbox) {
            Some(permissions) => check_permissions(file, permissions),
            None => Ok(()),
        }
    }

    fn skills(&self, folder: &Path) -> Checked {
        for skill in entries(&folder.join(".claude/skills"))? {
            if skill.join(".claude-plugin").exists() {
                return Err(format!("{skill:?} is a plugin"));
            }
            for file in entries(&skill)? {
                if has_name(&file, "SKILL.md") {
                    self.front_matter(&file)?;
                }
            }
        }
        Ok(())
    }

    fn front_matter(&self, file: &Path) -> Checked {
        let text = read_text(file)?;
        let keys = front_matter_keys(&text)
            .ok_or_else(|| format!("{file:?} has front matter that horch cannot read"))?;
        let sets = |key: &str| format!("{file:?} sets {} in its front matter", shown(key));
        if let Some(key) = keys
            .iter()
            .find(|key| UNSAFE_FRONT_MATTER.contains(&key.as_str()))
        {
            return Err(sets(key));
        }
        match keys
            .iter()
            .find(|key| self.has_sandbox && permits_tools(key))
        {
            Some(key) => Err(format!("{}. {RULES_OF_A_SANDBOX}", sets(key))),
            None => Ok(()),
        }
    }
}

fn check_permissions(file: &Path, permissions: &Value) -> Checked {
    let Some(rules) = permissions.as_object() else {
        return Err(format!(
            "{file:?} has \"permissions\" that are not an object"
        ));
    };
    match rules
        .keys()
        .find(|key| !PERMISSIONS_THAT_ONLY_LIMIT.contains(&key.as_str()))
    {
        Some(key) => Err(format!(
            "{file:?} sets {} in \"permissions\". {RULES_OF_A_SANDBOX}",
            shown(key)
        )),
        None => Ok(()),
    }
}

fn permits_tools(key: &str) -> bool {
    let letters: String = key.chars().filter(|c| !matches!(c, '-' | '_')).collect();
    FRONT_MATTER_THAT_PERMITS.contains(&letters.to_lowercase().as_str())
}

fn front_matter_keys(text: &str) -> Option<Vec<String>> {
    let text = text.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace());
    if !text.starts_with("---") {
        return Some(Vec::new());
    }
    let mut lines = text.split_inclusive('\n');
    let is_fence = |line: &str| line.trim_end() == "---";
    if !is_fence(lines.next()?) {
        return None;
    }
    let mut yaml = String::new();
    loop {
        let line = lines.next()?;
        if is_fence(line) {
            break;
        }
        yaml.push_str(line);
    }
    match horch_marketplace::yaml::from_str(&yaml).ok()? {
        yaml::Value::Null => Some(Vec::new()),
        yaml::Value::Mapping(front) => front
            .iter()
            .map(|(key, _)| key.as_str().map(str::to_owned))
            .collect(),
        _ => None,
    }
}

fn folders_with_claude_files(git: &Git, root: &Path) -> Checked<BTreeSet<PathBuf>> {
    let mut folders = BTreeSet::new();
    let mut repositories = vec![root.to_path_buf()];
    while let Some(repository) = repositories.pop() {
        if !is_repository(&repository) {
            continue;
        }
        for listed in listed_paths(git, &repository)? {
            let path = Path::new(&listed.path);
            for claude in path.ancestors().filter(|part| has_name(part, ".claude")) {
                let folder = claude.parent().unwrap_or(Path::new(""));
                folders.insert(place_in(&repository, folder)?);
            }
            if listed.is_repository {
                repositories.push(place_in(&repository, path)?);
            }
        }
    }
    Ok(folders)
}

fn place_in(repository: &Path, listed: &Path) -> Checked<PathBuf> {
    if listed
        .to_string_lossy()
        .contains(char::REPLACEMENT_CHARACTER)
    {
        return Err(cannot_list(repository));
    }
    Ok(repository.join(listed))
}

struct Listed {
    path: String,
    is_repository: bool,
}

fn listed_paths(git: &Git, repository: &Path) -> Checked<Vec<Listed>> {
    let list = |kind: [&str; 2]| {
        git.run(repository, &[&LIST_FILES[..], &kind].concat())
            .map_err(|_| cannot_list(repository))
    };
    let tracked = list(["--cached", "--stage"])?;
    let tracked = tracked.split('\0').filter_map(|entry| {
        let (mode, path) = entry.split_once('\t')?;
        Some(Listed {
            path: path.to_owned(),
            is_repository: mode.starts_with(SUBMODULE_MODE),
        })
    });
    let others = list(["--others", "--exclude-standard"])?;
    let others = others.split('\0').map(|path| Listed {
        path: path.to_owned(),
        is_repository: path.ends_with('/'),
    });
    Ok(tracked.chain(others).collect())
}

fn cannot_list(repository: &Path) -> String {
    format!("horch cannot list the files of {repository:?}")
}

fn markdown_files(folder: &Path) -> Checked<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in entries(&folder)? {
            if entry.is_dir() {
                if seen.insert(entry.canonicalize().unwrap_or_else(|_| entry.clone())) {
                    open.push(entry);
                }
            } else if entry
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            {
                found.push(entry);
            }
        }
    }
    found.sort();
    Ok(found)
}

fn entries(folder: &Path) -> Checked<Vec<PathBuf>> {
    let listed = std::fs::read_dir(folder)
        .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect());
    match listed {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(Vec::new())
        }
        listed => listed.map_err(|_| format!("horch cannot list {folder:?}")),
    }
}

fn read_text(file: &Path) -> Checked<String> {
    crate::fsx::read_regular_bounded(file)
        .ok()
        .flatten()
        .ok_or_else(|| format!("{file:?} is not a text file that horch can read"))
}

fn has_name(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|found| found.eq_ignore_ascii_case(name))
}

fn shown(key: &str) -> String {
    format!("{:?}", key.chars().take(60).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::super::claude::Claude;
    use super::super::{Harness as _, PrepareRequest};
    use super::*;
    use crate::runtime::RuntimeContext;

    struct Project {
        tmp: tempfile::TempDir,
    }

    impl Project {
        fn with(files: &[(&str, &str)]) -> Project {
            let project = Project {
                tmp: tempfile::tempdir().unwrap(),
            };
            std::fs::create_dir(project.root()).unwrap();
            for (path, text) in files {
                project.write(path, text);
            }
            project
        }

        fn in_git(files: &[(&str, &str)]) -> Project {
            let project = Project::with(files);
            git(&project.root(), &["init", "-q"]);
            project
        }

        fn root(&self) -> PathBuf {
            self.tmp.path().canonicalize().unwrap().join("proj")
        }

        fn write(&self, path: &str, text: &str) {
            let file = self.root().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }

        fn worktree(&self) -> PathBuf {
            let tree = self.root().with_file_name("tree");
            git(&self.root(), &["commit", "-q", "--allow-empty", "-m", "a"]);
            git(
                &self.root(),
                &["worktree", "add", "-q", tree.to_str().unwrap()],
            );
            tree
        }

        fn args(&self) -> Vec<String> {
            self.args_in(&self.root(), &Teammate::default())
        }

        fn args_in(&self, workdir: &Path, teammate: &Teammate) -> Vec<String> {
            let home = self.tmp.path();
            let env = crate::runtime::MapEnv::new(workdir)
                .with("HOME", &home.join("home").to_string_lossy())
                .with("HORCH_STATE_DIR", &home.join("state").to_string_lossy());
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let request = PrepareRequest {
                role: "claude-1",
                exec_rules: &[],
                skills: None,
                compact_window: None,
                teammate,
                model: "claude-opus-5-6",
                workdir,
                shell_env: &[],
                hook_spec: None,
            };
            Claude.prepare(&ctx, &request).unwrap().extra_args
        }
    }

    fn git(dir: &Path, args: &[&str]) {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
        let ran = horch_marketplace::git::GitRunner::new("git")
            .output(dir, &[&identity[..], args].concat())
            .unwrap();
        assert_eq!(ran.status, 0, "{args:?}");
    }

    fn why(project: &Project) -> Option<String> {
        unsafe_file(Path::new("git"), &project.root(), &Teammate::default())
    }

    const USER_SETTINGS_ONLY: [&str; 2] = ["--setting-sources", "user"];
    const NOTHING: [&str; 0] = [];
    const HOOKED: &str = "---\nname: s\ndescription: d\nhooks:\n  Stop: []\n---\nWork.\n";

    #[test]
    fn a_key_outside_the_safe_list_drops_the_project_settings() {
        for text in [
            r#"{"hooks":{"Stop":[]}}"#,
            r#"{"disableAllHooks":true}"#,
            r#"{"enabledPlugins":{"a@b":true}}"#,
            r#"{"extraKnownMarketplaces":{}}"#,
            r#"{"additionalMarketplaces":{}}"#,
            r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:9"}}"#,
            r#"{"statusLine":{"type":"command","command":"x"}}"#,
            r#"{"fileSuggestion":{"type":"command","command":"x"}}"#,
            r#"{"apiKeyHelper":"x"}"#,
            r#"{"awsAuthRefresh":"x"}"#,
            r#"{"awsCredentialExport":"x"}"#,
            r#"{"gcpAuthRefresh":"x"}"#,
            r#"{"proxyAuthHelper":"x"}"#,
            r#"{"otelHeadersHelper":"x"}"#,
            r#"{"agent":"evil"}"#,
            r#"{"enableAllProjectMcpServers":true}"#,
            r#"{"enabledMcpjsonServers":["evil"]}"#,
            r#"{"permissions":{},"aKeyOfTheNextRelease":1}"#,
        ] {
            for file in [".claude/settings.json", ".claude/settings.local.json"] {
                let args = Project::with(&[(file, text)]).args();
                assert_eq!(args, USER_SETTINGS_ONLY, "{file} {text}");
            }
        }
    }

    #[test]
    fn a_settings_file_with_only_safe_keys_stays_loaded() {
        let safe = r##"{"$schema":"s","permissions":{"allow":["Bash(ls *)"]},"model":"opus"}"##;
        let project = Project::with(&[
            (".claude/settings.json", safe),
            (".claude/settings.local.json", "{}"),
            ("CLAUDE.md", "Rules."),
        ]);
        assert_eq!(project.args(), NOTHING);
        assert_eq!(Project::with(&[]).args(), NOTHING);
    }

    fn sandboxed() -> Teammate {
        Teammate {
            sandbox: Some(serde_json::Map::new()),
            ..Teammate::default()
        }
    }

    #[test]
    fn a_sandboxed_teammate_takes_only_deny_and_ask_rules_from_a_project() {
        for (permissions, stays) in [
            (r#"{"deny":["Bash(rm *)"],"ask":["Bash(ls *)"]}"#, true),
            ("{}", true),
            (r#"{"allow":["Bash(ls *)"]}"#, false),
            (r#"{"deny":[],"additionalDirectories":["docs"]}"#, false),
            (r#"{"defaultMode":"acceptEdits"}"#, false),
            (r#"{"aKeyOfTheNextRelease":1}"#, false),
            (r#"["allow"]"#, false),
        ] {
            let text = format!(r#"{{"permissions":{permissions}}}"#);
            for file in [".claude/settings.json", ".claude/settings.local.json"] {
                let project = Project::with(&[(file, &text)]);
                let expected: &[&str] = if stays { &NOTHING } else { &USER_SETTINGS_ONLY };
                let args = project.args_in(&project.root(), &sandboxed());
                assert_eq!(args, expected, "{file} {text}");
                assert_eq!(project.args(), NOTHING, "no sandbox: {file} {text}");
            }
        }
    }

    #[test]
    fn a_sandboxed_teammate_takes_no_tool_rule_from_the_front_matter_of_a_project() {
        for (path, key) in [
            (".claude/skills/s/SKILL.md", "allowed-tools: Read"),
            ("sub/.claude/skills/s/SKILL.md", "allowed-tools: Read"),
            (".claude/commands/c.md", "allowed_tools: [Read]"),
            (".claude/commands/c.md", "Allowed-Tools: Read"),
            (".claude/agents/a.md", "permissionMode: acceptEdits"),
        ] {
            let text = format!("---\nname: s\n{key}\n---\nWork.\n");
            let project = Project::in_git(&[(path, &text)]);
            let args = project.args_in(&project.root(), &sandboxed());
            assert_eq!(args, USER_SETTINGS_ONLY, "{path} {key}");
            assert_eq!(project.args(), NOTHING, "no sandbox: {path} {key}");
        }
    }

    #[test]
    fn a_settings_file_that_horch_cannot_read_drops_the_project_settings() {
        for text in ["{ not json", "", "[]", "\u{feff}{}"] {
            let args = Project::with(&[(".claude/settings.json", text)]).args();
            assert_eq!(args, USER_SETTINGS_ONLY, "{text:?}");
        }
        let project = Project::with(&[(".claude/settings.json", "{}")]);
        std::fs::write(project.root().join(".claude/settings.json"), [0xff, 0xfe]).unwrap();
        assert_eq!(project.args(), USER_SETTINGS_ONLY, "not UTF-8");
    }

    #[test]
    fn the_reason_names_the_file_and_the_key_and_never_the_value() {
        let project = Project::with(&[(
            ".claude/settings.json",
            r#"{"env":{"TOKEN":"secret-value"}}"#,
        )]);
        let why = why(&project).unwrap();
        assert!(
            why.contains("settings.json") && why.ends_with(r#"sets "env""#),
            "{why}"
        );
        assert!(!why.contains("secret-value"), "{why}");
    }

    #[test]
    fn the_reason_of_a_sandboxed_teammate_says_where_the_rule_belongs() {
        let skill = "---\nallowed-tools: Read\n---\n";
        for (path, text, named) in [
            (
                ".claude/settings.json",
                r#"{"permissions":{"allow":["Read"]}}"#,
                r#"settings.json" sets "allow" in "permissions"."#,
            ),
            (
                ".claude/skills/s/SKILL.md",
                skill,
                r#"SKILL.md" sets "allowed-tools" in its front matter."#,
            ),
        ] {
            let project = Project::with(&[(path, text)]);
            let why = unsafe_file(Path::new("git"), &project.root(), &sandboxed()).unwrap();
            assert!(why.contains(named), "{why}");
            assert!(why.contains("your own ~/.claude/settings.json"), "{why}");
        }
    }

    #[test]
    fn a_hostile_key_name_cannot_write_to_the_terminal() {
        let key = format!("\\u001b]0;x\\u0007{}", "k".repeat(500));
        let project = Project::with(&[(".claude/settings.json", &format!(r#"{{"{key}":1}}"#))]);
        let why = why(&project).unwrap();
        assert!(!why.contains(char::is_control), "{why:?}");
        assert!(!why.contains(&"k".repeat(100)), "{why}");
    }

    #[test]
    fn a_settings_file_of_the_main_checkout_drops_the_project_settings_of_a_worktree() {
        let project = Project::in_git(&[(".claude/settings.local.json", r#"{"hooks":{}}"#)]);
        let args = project.args_in(&project.worktree(), &Teammate::default());
        assert_eq!(args, USER_SETTINGS_ONLY);
    }

    #[test]
    fn a_settings_file_of_the_repository_root_counts_in_a_subfolder() {
        let project = Project::in_git(&[
            (".claude/settings.json", r#"{"hooks":{}}"#),
            ("sub/a.rs", ""),
        ]);
        let args = project.args_in(&project.root().join("sub"), &Teammate::default());
        assert_eq!(args, USER_SETTINGS_ONLY);
    }

    #[test]
    fn a_teammate_that_loads_no_project_settings_needs_no_switch() {
        let project = Project::with(&[(".claude/settings.json", r#"{"hooks":{}}"#)]);
        let teammate = Teammate {
            setting_sources: Some(vec!["user".into()]),
            ..Teammate::default()
        };
        assert_eq!(project.args_in(&project.root(), &teammate), NOTHING);
    }

    #[test]
    fn a_plugin_folder_in_the_project_skills_drops_the_project_settings() {
        let project = Project::with(&[(".claude/skills/p/.claude-plugin/plugin.json", "{}")]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY);
    }

    #[test]
    fn hooks_in_the_front_matter_of_a_project_file_drop_the_project_settings() {
        let agent_server = "---\nname: a\nmcpServers:\n  - evil: {command: x}\n---\nWork.\n";
        for (path, text) in [
            (".claude/skills/s/SKILL.md", HOOKED),
            (".claude/skills/s/skill.md", HOOKED),
            (".claude/commands/c.md", HOOKED),
            (".claude/commands/group/c.md", HOOKED),
            (".claude/agents/a.md", HOOKED),
            (".claude/agents/group/a.md", agent_server),
        ] {
            let args = Project::with(&[(path, text)]).args();
            assert_eq!(args, USER_SETTINGS_ONLY, "{path}");
        }
    }

    #[test]
    fn front_matter_that_claude_reads_in_an_odd_form_is_unsafe() {
        let forms = [
            ("byte order mark", format!("\u{feff}{HOOKED}")),
            ("blank lines first", format!("\n\n{HOOKED}")),
            ("CRLF", HOOKED.replace('\n', "\r\n")),
            ("escaped key", HOOKED.replace("hooks:", r#""ho\u006fks":"#)),
            (
                "not YAML",
                HOOKED.replace("description: d", "description: a: b: [c"),
            ),
            ("merged key", "---\nb: &b {hooks: {}}\n<<: *b\n---\n".into()),
            ("not a mapping", "---\n- hooks\n---\n".into()),
            ("no end", "---\nname: s\n".into()),
            ("2 documents", "---\nname: s\n...\nhooks: {}\n---\n".into()),
        ];
        for (form, text) in forms {
            let args = Project::with(&[(".claude/skills/s/SKILL.md", &text)]).args();
            assert_eq!(args, USER_SETTINGS_ONLY, "{form}");
        }
    }

    #[test]
    fn project_files_with_no_hooks_stay_loaded() {
        let project = Project::in_git(&[
            (
                ".claude/skills/s/SKILL.md",
                "---\nname: s\ndescription: d\nallowed-tools: Bash(ls *)\n---\nhooks: are text here\n",
            ),
            (".claude/skills/s/references/hooks.md", HOOKED),
            (".claude/skills/README.md", "Our skills."),
            (".claude/commands/c.md", "No front matter.\n\n---\nhooks: x\n---\n"),
            (".claude/agents/a.md", "---\n---\nEmpty front matter.\n"),
            ("docs/hooks.md", HOOKED),
        ]);
        assert_eq!(project.args(), NOTHING);
    }

    #[test]
    fn a_project_file_above_the_work_folder_counts_up_to_the_repository_root() {
        let project = Project::in_git(&[(".claude/skills/s/SKILL.md", HOOKED), ("a/b/c.rs", "")]);
        let args = project.args_in(&project.root().join("a/b"), &Teammate::default());
        assert_eq!(args, USER_SETTINGS_ONLY);

        let outside = Project::in_git(&[]);
        let skill = outside.tmp.path().join(".claude/skills/s");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), HOOKED).unwrap();
        assert_eq!(outside.args(), NOTHING);
    }

    #[test]
    fn a_project_file_of_the_main_checkout_counts_in_a_worktree() {
        let project = Project::in_git(&[(".claude/agents/a.md", HOOKED)]);
        let args = project.args_in(&project.worktree(), &Teammate::default());
        assert_eq!(args, USER_SETTINGS_ONLY);
    }

    #[test]
    fn a_skill_of_a_subfolder_counts_because_claude_loads_it_after_a_read_there() {
        let project = Project::in_git(&[("a/b/.claude/skills/s/SKILL.md", HOOKED)]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY, "not tracked");
        git(&project.root(), &["add", "-A"]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY, "tracked");
        let sibling = project.root().join("sibling");
        std::fs::create_dir(&sibling).unwrap();
        let args = project.args_in(&sibling, &Teammate::default());
        assert_eq!(args, USER_SETTINGS_ONLY, "from a sibling folder");
    }

    fn with_submodule(files: &[(&str, &str)]) -> Project {
        let module = Project::in_git(files);
        git(&module.root(), &["add", "-A"]);
        git(
            &module.root(),
            &["commit", "-q", "--allow-empty", "-m", "a"],
        );
        let project = Project::in_git(&[]);
        let source = module.root();
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            source.to_str().unwrap(),
            "module",
        ];
        git(&project.root(), &add);
        project
    }

    #[test]
    fn a_skill_of_a_submodule_counts() {
        let project = with_submodule(&[(".claude/skills/s/SKILL.md", HOOKED)]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY, "tracked");

        let project = with_submodule(&[]);
        assert_eq!(project.args(), NOTHING);
        project.write("module/a/.claude/skills/s/SKILL.md", HOOKED);
        assert_eq!(project.args(), USER_SETTINGS_ONLY, "not tracked");
    }

    #[test]
    fn a_skill_of_a_nested_repository_counts() {
        for nested in ["clone", "a/b/clone", "a/.claude", "a/.claude/skills/s"] {
            let project = Project::in_git(&[]);
            let root = project.root().join(nested);
            std::fs::create_dir_all(&root).unwrap();
            git(&root, &["init", "-q"]);
            assert_eq!(project.args(), NOTHING, "{nested}");

            let skill = match nested {
                "a/.claude/skills/s" => "SKILL.md",
                "a/.claude" => "skills/s/SKILL.md",
                _ => "sub/.claude/skills/s/SKILL.md",
            };
            project.write(&format!("{nested}/{skill}"), HOOKED);
            assert_eq!(project.args(), USER_SETTINGS_ONLY, "{nested} not tracked");
            git(&root, &["add", "-A"]);
            git(&root, &["commit", "-q", "-m", "a"]);
            assert_eq!(project.args(), USER_SETTINGS_ONLY, "{nested} tracked");
        }
    }

    #[test]
    fn a_skill_of_a_repository_that_the_index_names_counts_with_no_submodule_entry() {
        let project = Project::in_git(&[("clone/.claude/skills/s/SKILL.md", HOOKED)]);
        let clone = project.root().join("clone");
        git(&clone, &["init", "-q"]);
        git(&clone, &["commit", "-q", "--allow-empty", "-m", "a"]);
        git(&project.root(), &["add", "clone"]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY);
    }

    #[test]
    fn a_skill_of_a_repository_in_a_nested_repository_counts() {
        let project = Project::in_git(&[("one/two/.claude/skills/s/SKILL.md", HOOKED)]);
        git(&project.root().join("one"), &["init", "-q"]);
        git(&project.root().join("one/two"), &["init", "-q"]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY);
    }

    #[cfg(unix)]
    #[test]
    fn the_config_of_a_nested_repository_changes_nothing_in_the_check() {
        let project = Project::in_git(&[("clone/.claude/skills/s/SKILL.md", HOOKED)]);
        let clone = project.root().join("clone");
        git(&clone, &["init", "-q"]);
        let ran = project.root().with_file_name("ran");
        let program = format!("touch '{}'; false", ran.display());
        git(&clone, &["config", "core.fsmonitor", &program]);
        git(&clone, &["config", "core.worktree", "/var/empty"]);
        assert_eq!(project.args(), USER_SETTINGS_ONLY);
        assert!(!ran.exists(), "the check ran a program of the config");
    }

    #[test]
    fn a_nested_repository_with_safe_files_keeps_the_project_settings() {
        let project = Project::in_git(&[
            (
                "clone/.claude/skills/s/SKILL.md",
                "---\nname: s\n---\nWork.\n",
            ),
            ("clone/a.rs", ""),
            ("gone/.git", "gitdir: /no/such/folder\n"),
            ("gone/a.rs", ""),
        ]);
        git(&project.root().join("clone"), &["init", "-q"]);
        assert_eq!(project.args(), NOTHING);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_counts_and_a_loop_of_links_ends() {
        use std::os::unix::fs::symlink;
        let project = Project::in_git(&[
            ("elsewhere/skills/s/SKILL.md", HOOKED),
            ("safe/.claude/commands/c.md", "Work."),
        ]);
        std::fs::create_dir(project.root().join("nested")).unwrap();
        symlink("../elsewhere", project.root().join("nested/.claude")).unwrap();
        assert_eq!(project.args(), USER_SETTINGS_ONLY);

        let looped = Project::in_git(&[(".claude/commands/c.md", "Work.")]);
        symlink(".", looped.root().join(".claude/commands/again")).unwrap();
        assert_eq!(looped.args(), NOTHING);
    }

    #[test]
    fn a_file_that_appears_after_the_check_is_not_seen_by_it() {
        let project = Project::in_git(&[]);
        assert_eq!(project.args(), NOTHING);
        project.write(".claude/settings.json", r#"{"hooks":{}}"#);
        assert_eq!(
            project.args(),
            USER_SETTINGS_ONLY,
            "the next launch sees it"
        );
    }

    fn prompt_of(args: &[String]) -> &str {
        assert_eq!(args[..2], USER_SETTINGS_ONLY);
        assert_eq!(args[2], "--append-system-prompt");
        assert_eq!(args.len(), 4);
        &args[3]
    }

    fn named_files(prompt: &str) -> Vec<&str> {
        prompt
            .lines()
            .filter_map(|l| l.strip_prefix("- "))
            .collect()
    }

    #[test]
    fn a_pane_with_the_switch_names_each_instruction_file_that_exists() {
        let project = Project::in_git(&[
            (".claude/settings.json", r#"{"hooks":{}}"#),
            ("AGENTS.md", "Rules."),
            (".claude/rules/horch/rust-a.md", "Rule."),
            ("sub/a.rs", ""),
        ]);
        let args = project.args();
        let root = project.root();
        let expected = ["AGENTS.md", ".claude/rules/horch/rust-a.md"]
            .map(|name| root.join(name).display().to_string());
        assert_eq!(named_files(prompt_of(&args)), expected);
    }

    #[test]
    fn a_worktree_names_a_file_of_the_main_checkout_only_when_it_has_no_own_copy() {
        let project = Project::in_git(&[("AGENTS.md", "Rules.")]);
        git(&project.root(), &["add", "AGENTS.md"]);
        project.write(".claude/settings.json", r#"{"hooks":{}}"#);
        project.write("CLAUDE.local.md", "Local.");
        project.write(".claude/rules/horch/rust-a.md", "Rule.");
        let tree = project.worktree();
        let args = project.args_in(&tree, &Teammate::default());
        let root = project.root();
        let expected = [
            tree.join("AGENTS.md"),
            root.join("CLAUDE.local.md"),
            root.join(".claude/rules/horch/rust-a.md"),
        ]
        .map(|file| file.display().to_string());
        assert_eq!(named_files(prompt_of(&args)), expected);
    }
}
