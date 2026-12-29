use std::path::Path;

use super::*;

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    fn user_dir(&self) -> std::path::PathBuf {
        self.0.path().join(".config/horch/teammates")
    }

    fn roster(&self, project: Option<&Path>) -> Roster {
        Roster::load_layered(Some(self.0.path()), project, None).unwrap()
    }
}

fn write_base(dir: &Path, hooks: &str) {
    std::fs::create_dir_all(dir.join("_base")).unwrap();
    let text = format!("---\nname: hook-base\nhooks: {hooks}\n---\nbody\n");
    std::fs::write(dir.join("_base/hook-base.md"), text).unwrap();
}

fn write_teammate(dir: &Path, agent: &str, extra: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let text = format!(
        "---\nname: hooked\nbrief_description: d\noffered: false\nbase: hook-base\n\
         agent: {agent}\nmodel: m\n{extra}\n---\nbody\n"
    );
    std::fs::write(dir.join("hooked.md"), text).unwrap();
}

fn hook_problems(roster: &Roster) -> Vec<String> {
    let mut problems = roster.check();
    problems.retain(|p| p.contains("hooks"));
    problems
}

fn problems_of(base: &str, agent: &str, extra: &str) -> Vec<String> {
    let home = Home::new();
    write_base(&home.user_dir(), base);
    write_teammate(&home.user_dir(), agent, extra);
    hook_problems(&home.roster(None))
}

const RUN: &str = "{pre_finish: [{id: mine, run: [./mine.sh]}]}";

#[test]
fn a_run_hook_of_the_user_folder_resolves_against_that_folder() {
    let home = Home::new();
    write_base(&home.user_dir(), "{pre_done: [{id: b, run: [./b.sh]}]}");
    write_teammate(&home.user_dir(), "claude", &format!("hooks: {RUN}"));
    let roster = home.roster(None);
    assert_eq!(hook_problems(&roster), Vec::<String>::new());
    let merged = roster.merged_hooks(roster.require("hooked").unwrap());
    let programs: Vec<&str> = run_hooks(&merged).map(|(_, _, w)| w[0].as_str()).collect();
    let dir = home.user_dir();
    assert_eq!(
        programs,
        [
            dir.join("mine.sh").to_str().unwrap(),
            dir.join("_base/b.sh").to_str().unwrap(),
        ]
    );
}

#[test]
fn a_run_hook_of_a_project_teammate_is_refused_with_its_path() {
    let (home, project) = (Home::new(), tempfile::tempdir().unwrap());
    write_teammate(project.path(), "claude", &format!("hooks: {RUN}"));
    let roster = home.roster(Some(project.path()));
    assert!(roster.get("hooked").is_none());
    assert_eq!(
        hook_problems(&roster),
        [format!(
            "teammate 'hooked' did not load from {}: hooks pre_finish 'mine' has run, which \
             only a file in ~/.config/horch/teammates can have; this folder can only name use; \
             teammate 'hooked' is not available",
            project.path().join("hooked.md").display()
        )]
    );
}

#[test]
fn a_run_hook_of_a_project_base_is_refused_with_its_path() {
    let (home, project) = (Home::new(), tempfile::tempdir().unwrap());
    write_base(project.path(), RUN);
    let roster = home.roster(Some(project.path()));
    assert!(roster.base("hook-base").is_none());
    let problems = hook_problems(&roster).join("\n");
    let path = project.path().join("_base/hook-base.md");
    assert!(
        problems.contains(&format!(
            "did not load from {}: hooks pre_finish 'mine' has run",
            path.display()
        )),
        "{problems}"
    );
}

#[test]
fn a_project_file_can_name_a_builtin_hook() {
    let (home, project) = (Home::new(), tempfile::tempdir().unwrap());
    write_base(project.path(), "{}");
    write_teammate(
        project.path(),
        "claude",
        "hooks: {turn_end: [{use: turn-gate}]}",
    );
    let roster = home.roster(Some(project.path()));
    assert_eq!(hook_problems(&roster), Vec::<String>::new());
    assert_eq!(roster.require("hooked").unwrap().hooks.len(), 1);
}

#[test]
fn a_compiled_in_run_hook_has_no_relative_path() {
    let hooks = |yaml: &str| horch_marketplace::yaml::from_str::<HookMap>(yaml).unwrap();
    assert_eq!(
        run_origin_problem(&hooks(RUN), FileOrigin::Builtin).unwrap(),
        "pre_finish 'mine' has a relative path in run, and a compiled-in file has no folder"
    );
    let on_path = hooks("{pre_finish: [{id: mine, run: [mine]}]}");
    assert_eq!(run_origin_problem(&on_path, FileOrigin::Builtin), None);
}

#[test]
fn a_file_with_bad_hooks_is_named_with_the_key() {
    let home = Home::new();
    write_teammate(&home.user_dir(), "claude", "hooks: {turn_end: [{id: a}]}");
    let problems = hook_problems(&home.roster(None)).join("\n");
    let path = home.user_dir().join("hooked.md");
    assert!(problems.contains(&path.display().to_string()), "{problems}");
    assert!(
        problems.contains("hooks turn_end: an entry needs use, run or skip"),
        "{problems}"
    );
}

#[test]
fn an_unknown_builtin_is_named_with_the_file_the_known_ids_and_its_position() {
    let home = Home::new();
    let hooks = "hooks: {turn_end: [{use: nope}]}";
    write_teammate(&home.user_dir(), "claude", hooks);
    let path = home.user_dir().join("hooked.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let line = text.lines().skip(1).position(|l| l == hooks).unwrap() + 1;
    let column = hooks.find("nope").unwrap() + 1;
    let problems = home.roster(None).check().join("\n");
    for part in [
        path.display().to_string(),
        "unknown variant `nope`, expected one of `turn-gate`".to_string(),
        format!("at line {line}, column {column}"),
    ] {
        assert!(problems.contains(&part), "{part} is not in {problems}");
    }
}

#[test]
fn a_sandboxed_teammate_has_no_run_hook() {
    let extra = format!("sandbox: {{enabled: true}}\nhooks: {RUN}");
    assert_eq!(
        problems_of("{}", "claude", &extra),
        ["hooked: hooks pre_finish 'mine' has run, which starts outside the limits of a sandbox; \
          only use is valid here"]
    );
}

#[test]
fn a_report_teammate_has_no_run_hook_from_its_base() {
    assert_eq!(
        problems_of(RUN, "claude", "horch_access: report"),
        [
            "hooked: hooks pre_finish 'mine' has run, which starts outside the limits of \
          horch_access: report; only use is valid here"
        ]
    );
}

#[test]
fn a_teammate_line_does_not_repeat_its_base() {
    let base = "{pre_finish: [{use: rust-format}, {use: keep-landed-work}]}";
    let extra = "hooks: {pre_finish: [{use: rust-format}, {use: keep-landed-work, on_fail: warn}]}";
    assert_eq!(
        problems_of(base, "claude", extra),
        ["hooked: hooks pre_finish 'rust-format' repeats its base; delete the line"]
    );
}

#[test]
fn a_skip_names_a_hook_of_the_base_in_the_same_event() {
    let base = "{pre_finish: [{use: rust-format}], turn_end: [{use: turn-gate}]}";
    let extra = "hooks: {pre_done: [{use: rust-format, skip: slow}], turn_end: [{use: turn-gate, skip: waits}]}";
    assert_eq!(
        problems_of(base, "claude", extra),
        [
            "hooked: hooks pre_done 'rust-format' has skip, but no earlier level has this hook in \
          this event"
        ]
    );
}

#[test]
fn a_skip_in_a_base_has_nothing_to_turn_off() {
    assert_eq!(
        problems_of("{turn_end: [{use: turn-gate, skip: slow}]}", "claude", ""),
        ["_base/hook-base.md: hooks turn_end 'turn-gate' has skip, but no earlier level has this \
          hook in this event"]
    );
}

#[test]
fn a_blocking_native_run_hook_needs_a_harness_with_native_hooks() {
    let extra = "hooks: {pre_tool: [{id: guard, run: [guard], on_fail: block}, \
                 {id: note, run: [note]}], pre_done: [{id: last, run: [last], on_fail: block}]}";
    for agent in ["opencode", "prime"] {
        assert_eq!(
            problems_of("{}", agent, extra),
            [format!(
                "hooked: hooks pre_tool 'guard' has run with on_fail: block, but {agent} has no \
                 native hooks and cannot run it"
            )]
        );
    }
    for agent in ["claude", "codex", "antigravity", "pi"] {
        assert_eq!(
            problems_of("{}", agent, extra),
            Vec::<String>::new(),
            "{agent}"
        );
    }
}
