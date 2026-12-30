use super::{final_path, Problem, Spot, Subject};
use crate::skill_graph::Category;
use crate::workflows::answers::accepts;
use crate::workflows::checks::BUILT_IN;
use crate::workflows::schema::{Phase, Web, Workflow, DEMO_STEP, FORMAT_VERSION, REPO_CHECK};
use crate::workflows::shell;
use crate::workflows::slug;
use crate::workflows::text::is_in_ai_docs;
use crate::workflows::toolchain;
use crate::workflows::when::Condition;

const MAX_TITLE: usize = 80;

const GUIDE_SECTIONS: [&str; 7] = [
    "When to use it",
    "What you get",
    "Before you start",
    "The phases",
    "Questions and gates",
    "When it goes wrong",
    "Next workflow",
];

const POSIX_PROGRAMS: [&str; 66] = [
    ":", "[", "awk", "basename", "cat", "cd", "chmod", "cksum", "cmp", "comm", "command", "cp",
    "cut", "date", "diff", "dirname", "echo", "env", "exec", "exit", "export", "expr", "false",
    "find", "fold", "getconf", "grep", "head", "id", "join", "ln", "ls", "mkdir", "mktemp", "mv",
    "nl", "nohup", "od", "paste", "printf", "pwd", "read", "return", "rm", "rmdir", "sed", "set",
    "sh", "sleep", "sort", "split", "tail", "tee", "test", "touch", "tr", "trap", "true", "tsort",
    "uname", "uniq", "unset", "wait", "wc", "which", "xargs",
];
const FLEET_PROGRAMS: [&str; 2] = ["git", "horch"];

pub(super) fn problems(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let spot = subject.spot();
    let mut found = head(&spot, workflow);
    for phase in &workflow.phases {
        let spot = subject.phase_spot(&phase.id);
        found.extend(phase_text(&spot, phase));
        found.extend(edit_outside_git(&spot, phase));
    }
    for (name, ticket) in subject.tickets() {
        let spot = Spot {
            file: final_path(),
            at: format!("step {name}"),
        };
        found.extend(edit_outside_git(&spot, &ticket.phase));
    }
    found.extend(steps(subject, &spot));
    found.extend(commands(&spot, workflow));
    found.extend(web(subject, &spot));
    found.extend(fire(&spot, workflow));
    found
}

fn head(spot: &Spot, workflow: &Workflow) -> Vec<Problem> {
    let mut found = Vec::new();
    let mut add = |key: &str, text: String| found.push(spot.problem("V1", key, text));
    if workflow.version != FORMAT_VERSION {
        let version = workflow.version;
        add(
            "version",
            format!("{version} is unknown; this horch reads version {FORMAT_VERSION}"),
        );
    }
    if !is_workflow_id(&workflow.id) {
        let id = &workflow.id;
        add(
            "id",
            format!("'{id}' is not wf- and lowercase letters, digits or dashes"),
        );
    }
    for (key, text) in [("title", &workflow.title), ("intent", &workflow.intent)] {
        if text.trim().is_empty() {
            add(key, "it has no text".into());
        }
    }
    if let Err(error) = Category::parse(&workflow.category) {
        add("category", error.to_string());
    }
    if workflow.triggers.len() < 2 {
        add("triggers", "name 2 or more request phrases".into());
    }
    if slug::lacks_its_question(workflow) {
        let id = slug::QUESTION;
        let text = format!("{{{id}}} needs a text question '{id}' with required: true");
        add("questions", text);
    }
    for name in &workflow.toolchain {
        if toolchain::find(name).is_none() {
            add("toolchain", format!("'{name}' is not a known tool"));
        }
    }
    for case in &workflow.not_for {
        if !is_workflow_id(&case.instead) || case.instead == workflow.id {
            let id = &case.instead;
            add(
                "not_for",
                format!("'{id}' is not the id of another workflow"),
            );
        }
    }
    found
}

fn is_workflow_id(id: &str) -> bool {
    id.strip_prefix("wf-").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn phase_text(spot: &Spot, phase: &Phase) -> Vec<Problem> {
    let mut found = Vec::new();
    let mut add = |key: &str, text: String| found.push(spot.problem("V1", key, text));
    if phase.id.len() != 2 || !phase.id.bytes().all(|b| b.is_ascii_digit()) {
        add("id", format!("'{}' is not 2 digits in quotes", phase.id));
    }
    for (key, text) in [
        ("title", &phase.title),
        ("goal", &phase.goal),
        ("rule", &phase.rule),
        ("done_when", &phase.done_when),
    ] {
        if text.trim().is_empty() {
            add(key, "it has no text".into());
        }
    }
    let length = phase.title.chars().count();
    if length > MAX_TITLE {
        add(
            "title",
            format!("it has {length} characters; the limit is {MAX_TITLE}"),
        );
    }
    if let Err(error) = Category::parse(&phase.category) {
        add("category", error.to_string());
    }
    let map = phase.fan_out.iter().map(|f| ("fan_out.map", &f.map));
    for (key, path) in phase.artifact.iter().map(|a| ("artifact", a)).chain(map) {
        if !is_repository_path(&slug::in_text(path, slug::QUESTION)) {
            add(
                key,
                format!("'{path}' is not a path in the repository with no space or wildcard"),
            );
        }
    }
    found
}

fn edit_outside_git(spot: &Spot, phase: &Phase) -> Option<Problem> {
    let is_outside_git =
        !phase.artifact.is_empty() && phase.artifact.iter().all(|path| is_in_ai_docs(path));
    (phase.edits.changes_the_product() && is_outside_git).then(|| {
        let text = "the phase changes code, but all its outputs are in ai_docs/, which is outside git: use edits: artifact, or name an output in git";
        spot.problem("V18", "artifact", text)
    })
}

fn is_repository_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with(['/', '-'])
        && path.split('/').all(|part| !matches!(part, "." | ".."))
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
}

fn steps(subject: &Subject, spot: &Spot) -> Vec<Problem> {
    let refs = &subject.workflow.final_steps;
    let unknown = refs
        .iter()
        .filter(|r| !subject.steps.contains_key(&r.step))
        .map(|r| format!("'{}' is not a step of _final.yaml", r.step));
    let twice = refs
        .iter()
        .enumerate()
        .filter(|(at, r)| refs[..*at].iter().any(|earlier| earlier.step == r.step))
        .map(|(_, r)| format!("the step '{}' is there 2 times", r.step));
    unknown
        .chain(twice)
        .map(|text| spot.problem("V1", "final", text))
        .collect()
}

fn commands(spot: &Spot, workflow: &Workflow) -> Vec<Problem> {
    let mut found = Vec::new();
    for (id, command) in &workflow.checks {
        let key = format!("checks.{id}");
        if BUILT_IN.contains(&id.as_str()) {
            found.push(spot.problem("V11", key.clone(), "a built-in check has this id"));
        }
        match shell::read(command) {
            Err(error) => found.push(spot.problem("V12", key, error.to_string())),
            Ok(script) => {
                let unknown = script.programs.iter().filter(|p| !can_run(p, workflow));
                found.extend(unknown.map(|program| {
                    let text = format!(
                        "'{program}' is not a POSIX tool and not a program of the toolchain"
                    );
                    spot.problem("V12", key.clone(), text)
                }));
            }
        }
    }
    found
}

fn can_run(program: &str, workflow: &Workflow) -> bool {
    let mut tools = workflow
        .toolchain
        .iter()
        .filter_map(|name| toolchain::find(name));
    program == REPO_CHECK
        || POSIX_PROGRAMS.contains(&program)
        || FLEET_PROGRAMS.contains(&program)
        || tools.any(|tool| tool.programs.contains(&program))
}

fn web(subject: &Subject, spot: &Spot) -> Vec<Problem> {
    let workflow = subject.workflow;
    let refs = &workflow.final_steps;
    let at = refs.iter().position(|r| r.step == DEMO_STEP);
    let demo = at.map(|at| refs[at].when.as_deref());
    let text = match (&workflow.web, demo) {
        (Web::Always(false), None) => None,
        (Web::Always(false), Some(_)) => Some("web is false, so the step 'demo' has no page"),
        (_, None) => Some("a web workflow needs the step 'demo'"),
        (Web::Always(true), Some(None)) => None,
        (Web::Always(true), Some(Some(_))) => {
            Some("web is true, so the step 'demo' has no condition")
        }
        (Web::When(web), Some(when)) => (when.map(Condition::parse)
            != Some(Condition::parse(&web.when)))
        .then_some("the step 'demo' and web need the same condition"),
    };
    let after_demo = at.is_some_and(|at| {
        refs[at + 1..]
            .iter()
            .any(|r| subject.tickets().any(|(name, _)| name == r.step))
    });
    let late = after_demo.then_some("the step 'demo' is the last ticket of a workflow");
    text.into_iter()
        .chain(late)
        .map(|text| spot.problem("V14", "final", text))
        .collect()
}

fn fire(spot: &Spot, workflow: &Workflow) -> Vec<Problem> {
    let mut found = Vec::new();
    let mut add = |key: &str, text: String| found.push(spot.problem("V19", key, text));
    let answers = &workflow.fire.answers;
    for question in &workflow.questions {
        match answers.get(&question.id) {
            None => add(
                "fire.answers",
                format!("the question '{}' has no answer", question.id),
            ),
            Some(answer) => {
                if let Err(error) = accepts(question, &answer.0) {
                    add("fire.answers", error.to_string());
                }
            }
        }
    }
    for key in answers.keys() {
        if !workflow.questions.iter().any(|q| q.id == *key) {
            add("fire.answers", format!("'{key}' is not a question"));
        }
    }
    let has_demo = workflow.final_steps.iter().any(|r| r.step == DEMO_STEP);
    if has_demo != workflow.fire.demo.is_some() {
        let text = "fire.demo is there only with the step 'demo', and then it must be there";
        add("fire.demo", text.into());
    }
    found
}

pub(super) fn guide_problems(subject: &Subject, file: &str) -> Vec<Problem> {
    let spot = Spot {
        file: file.to_string(),
        at: String::new(),
    };
    let Some(guide) = subject.guide else {
        return vec![spot.problem("V19", "", "the workflow has no guide")];
    };
    let headings: Vec<&str> = guide
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(str::trim)
        .collect();
    GUIDE_SECTIONS
        .iter()
        .filter(|section| !headings.contains(section))
        .map(|section| {
            let text = format!("the guide has no section '## {section}'");
            spot.problem("V19", "", text)
        })
        .collect()
}
