use std::io::Write;
use std::process::{Output, Stdio};

use horch_core::messaging::mail::Mail;
use horch_core::review::blob::blob_sha;
use horch_e2e::harness::Harness;

const SPEC: &str =
    "# Retry limit\n\nThe limit is 3.\nA negative limit \"waits\".\n\n## Notes\nOld.\n";
const FILE: &str = "docs/specs/retry-limit.md";
const NOTES: &str = "ai_docs/plans/retry-limit/review-spec-1.md";

const ANNOTATE: &str = "\
j
j
c
type Read the limit
paste \\n\\nfrom the config.
enter
j
q
type Why?
enter
G
v
k
d
type Remove this.
enter
f
n
";

fn text(output: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn project() -> Harness {
    let harness = Harness::new("review");
    std::fs::create_dir_all(harness.project.join(".git")).unwrap();
    std::fs::create_dir_all(harness.project.join("docs/specs")).unwrap();
    std::fs::write(harness.project.join(FILE), SPEC).unwrap();
    harness
}

fn fleet() -> Harness {
    let mut harness = project();
    harness.set("HORCH_WORKSPACE_ID", "w1");
    let mut create = std::process::Command::new(harness.bin.join("herdr"));
    harness.seal(&mut create);
    let output = create
        .args(["workspace", "create", "--label", "review"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    let mailbox = harness.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p1").unwrap();
    harness
}

fn review(harness: &Harness, args: &[&str], script: &str) -> Output {
    let mut all = vec!["review", "--scripted-stdin"];
    all.extend(args);
    let mut child = harness
        .horch(&all)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(script.as_bytes());
    drop(stdin);
    child.wait_with_output().unwrap()
}

fn expected_notes() -> String {
    format!(
        "# Review: spec, round 1\n\n\
         Reviewed: {FILE}\n\
         Blob: {}\n\
         Result: annotated\n\n\
         N1 change L3-L3 \"The limit is 3.\"\n\
         Read the limit\nfrom the config.\n\n\
         N2 question L4-L4 \"A negative limit 'waits'.\"\n\
         Why?\n\n\
         N3 delete L6-L7 \"## Notes\"\n\
         Remove this.\n",
        blob_sha(SPEC.as_bytes())
    )
}

fn pending(harness: &Harness) -> Vec<String> {
    Mail::under(&harness.state, "w1")
        .pending()
        .unwrap()
        .into_iter()
        .map(|message| message.text)
        .collect()
}

#[test]
fn story_30_a_scripted_review_writes_the_notes_file_and_mails_the_orchestrator() {
    let harness = fleet();
    let output = review(&harness, &[FILE], ANNOTATE);
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim_end(),
        NOTES,
        "{}",
        text(&output)
    );
    let notes = std::fs::read_to_string(harness.project.join(NOTES)).unwrap();
    assert_eq!(notes, expected_notes());

    let line = format!("[operator] NOTE: Review spec round 1 is annotated: {NOTES}");
    assert_eq!(pending(&harness), [line]);
    let inbox = harness.run(&["inbox", "--peek"]);
    let shown = String::from_utf8_lossy(&inbox.stdout).into_owned();
    assert!(
        shown.contains(&format!("is annotated: {NOTES}")),
        "{}",
        text(&inbox)
    );
}

#[test]
fn story_26_an_abort_writes_no_file_and_sends_no_mail() {
    let harness = fleet();
    for script in ["c\ntype a\nenter\nctrl-c\nq\n", "c\ntype a\nenter\n"] {
        let output = review(&harness, &[FILE], script);
        assert_eq!(output.status.code(), Some(1), "{}", text(&output));
        assert!(output.stdout.is_empty(), "{}", text(&output));
    }
    assert!(!harness.project.join("ai_docs").exists());
    assert!(pending(&harness).is_empty());
}

#[test]
fn story_29_a_review_with_no_workspace_still_writes_the_notes_file() {
    let harness = project();
    let output = review(&harness, &[FILE], "A\n");
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), NOTES);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no mail was sent"),
        "{}",
        text(&output)
    );
    let notes = std::fs::read_to_string(harness.project.join(NOTES)).unwrap();
    assert!(notes.ends_with("Result: approved\n"), "{notes}");
}

#[test]
fn story_29_a_review_with_no_registered_orchestrator_exits_0() {
    let harness = fleet();
    std::fs::remove_file(harness.state.join("herdr-orchestration-w1/orchestrator.id")).unwrap();
    let output = review(&harness, &[FILE], "D\n");
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), NOTES);
    assert!(!output.stderr.is_empty(), "{}", text(&output));
}

#[test]
fn story_5_a_path_with_no_slug_exits_1_and_the_flags_fix_it() {
    let harness = project();
    std::fs::write(harness.project.join("idea.md"), "idea\n").unwrap();
    let refused = review(&harness, &["idea.md"], "A\n");
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--slug"));
    let refused = review(&harness, &["idea.md", "--slug", "idea"], "A\n");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--target"));
    let flags = ["idea.md", "--slug", "idea", "--target", "map"];
    let output = review(&harness, &flags, "A\n");
    assert!(output.status.success(), "{}", text(&output));
    assert!(harness
        .project
        .join("ai_docs/plans/idea/review-map-1.md")
        .is_file());
}

#[test]
fn story_1_review_needs_a_terminal_and_prints_the_usage() {
    let harness = project();
    let output = harness.run(&["review", FILE]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(String::from_utf8_lossy(&output.stderr).contains("needs a terminal"));
    let help = harness.run(&["review", "--help"]);
    let shown = String::from_utf8_lossy(&help.stdout).into_owned();
    assert!(
        shown.contains("Usage: horch review <FILE> [--slug <SLUG>] [--target <spec|map>]"),
        "{shown}"
    );
    assert!(!shown.contains("scripted"), "{shown}");
}
