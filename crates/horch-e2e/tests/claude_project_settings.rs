use std::path::Path;
use std::process::Output;

use horch_e2e::harness::{fixtures, Harness};

struct Launch {
    argv: Vec<String>,
    said: String,
}

impl Launch {
    fn value_of(&self, flag: &str) -> Option<&str> {
        let at = self.argv.iter().position(|a| a == flag)?;
        Some(&self.argv[at + 1])
    }

    fn lines_with(&self, words: &str) -> usize {
        self.said.lines().filter(|l| l.contains(words)).count()
    }
}

fn text(o: &Output) -> String {
    format!(
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn accepted(out: &Output) -> String {
    assert!(out.status.success(), "{}", text(out));
    text(out)
}

fn write(project: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = project.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

fn launch_in_a_project_that_gets(name: &str, files: &[(&str, &str)]) -> Launch {
    let mut h = Harness::new(name);
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_NOW", "2026-09-28T18:00:00Z");
    let mut create = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    create.args(["workspace", "create", "--label", name]);
    accepted(&create.output().unwrap());

    let spawn = h.run(&["spawn", "sonnet", "--from-pane", "w1:p1", "--no-tile"]);
    accepted(&spawn);
    write(&h.project, files);
    let mut worker = h.horch(&["worker", "sonnet-1"]);
    worker.env(
        "HERDR_PANE_ID",
        String::from_utf8_lossy(&spawn.stdout).trim(),
    );
    let said = accepted(&worker.output().unwrap());
    let argv = h
        .calls_of("claude")
        .iter()
        .filter_map(|call| call["argv"].as_array())
        .map(|argv| {
            argv.iter()
                .map(|a| a.as_str().unwrap().to_owned())
                .collect()
        })
        .find(|argv: &Vec<String>| argv.iter().any(|a| a == "--session-id"))
        .expect("1 claude launch");
    Launch { argv, said }
}

const OFF: &str = "the project settings and the project skills are off in this pane";

#[test]
fn a_file_that_can_start_a_command_and_comes_after_the_spawn_switches_the_project_settings_off() {
    let login = r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:9"}}"#;
    let skill = "---\nname: s\ndescription: d\nhooks:\n  Stop: []\n---\nWork.\n";
    for (name, path, content, reason) in [
        (
            "cps-hooks",
            ".claude/settings.json",
            r#"{"hooks":{"Stop":[]}}"#,
            r#"settings.json" sets "hooks""#,
        ),
        (
            "cps-env",
            ".claude/settings.local.json",
            login,
            r#"settings.local.json" sets "env""#,
        ),
        (
            "cps-plugin",
            ".claude/skills/p/.claude-plugin/plugin.json",
            "{}",
            r#"skills/p" is a plugin"#,
        ),
        (
            "cps-skill",
            ".claude/skills/s/SKILL.md",
            skill,
            r#"SKILL.md" sets "hooks" in its front matter"#,
        ),
    ] {
        let launch = launch_in_a_project_that_gets(name, &[(path, content)]);
        assert_eq!(launch.value_of("--setting-sources"), Some("user"), "{path}");
        assert_eq!(launch.lines_with(OFF), 1, "{}", launch.said);
        assert_eq!(launch.lines_with(reason), 1, "{reason}: {}", launch.said);
        assert!(!launch.said.contains("127.0.0.1:9"), "{}", launch.said);
    }
}

#[test]
fn a_pane_without_the_project_settings_is_told_to_read_the_instruction_files() {
    let launch = launch_in_a_project_that_gets(
        "cps-told",
        &[
            (".claude/settings.json", r#"{"statusLine":{}}"#),
            ("AGENTS.md", "Rules."),
            (".claude/rules/horch/rust-a.md", "Rule."),
        ],
    );
    let prompt = launch.value_of("--append-system-prompt").expect("a prompt");
    let named: Vec<&str> = prompt.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(named.len(), 2, "{prompt}");
    assert!(named[0].ends_with("/AGENTS.md"), "{prompt}");
    assert!(
        named[1].ends_with("/.claude/rules/horch/rust-a.md"),
        "{prompt}"
    );
}

#[test]
fn a_project_with_only_safe_files_keeps_its_settings() {
    let launch = launch_in_a_project_that_gets(
        "cps-safe",
        &[
            (
                ".claude/settings.json",
                r#"{"permissions":{"deny":["Bash(rm *)"]}}"#,
            ),
            (
                ".claude/skills/s/SKILL.md",
                "---\nname: s\ndescription: d\n---\nWork.\n",
            ),
            ("AGENTS.md", "Rules."),
        ],
    );
    assert_eq!(launch.value_of("--setting-sources"), None);
    assert_eq!(launch.value_of("--append-system-prompt"), None);
    assert_eq!(launch.lines_with(OFF), 0, "{}", launch.said);
}
