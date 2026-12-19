use std::fmt;

pub const QUOTE_MAX: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewTarget {
    Spec,
    Map,
}

impl fmt::Display for ReviewTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ReviewTarget::Spec => "spec",
            ReviewTarget::Map => "map",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewDecision {
    Approved,
    Annotated,
    Dismissed,
}

impl fmt::Display for ReviewDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ReviewDecision::Approved => "approved",
            ReviewDecision::Annotated => "annotated",
            ReviewDecision::Dismissed => "dismissed",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Change,
    Question,
    Delete,
}

impl NoteKind {
    pub fn next(self) -> NoteKind {
        match self {
            NoteKind::Change => NoteKind::Question,
            NoteKind::Question => NoteKind::Delete,
            NoteKind::Delete => NoteKind::Change,
        }
    }

    pub fn previous(self) -> NoteKind {
        self.next().next()
    }
}

impl fmt::Display for NoteKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NoteKind::Change => "change",
            NoteKind::Question => "question",
            NoteKind::Delete => "delete",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineRange {
    start: usize,
    end: usize,
}

impl LineRange {
    pub fn new(a: usize, b: usize) -> LineRange {
        LineRange {
            start: a.min(b),
            end: a.max(b),
        }
    }

    pub fn start(&self) -> usize {
        self.start
    }

    pub fn contains(&self, line: usize) -> bool {
        (self.start..=self.end).contains(&line)
    }
}

impl fmt::Display for LineRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "L{}-L{}", self.start, self.end)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewNote {
    pub kind: NoteKind,
    pub range: LineRange,
    pub quote: String,
    pub text: String,
    pub step: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Approve,
    Revise,
    Stop,
}

impl Verdict {
    pub fn decision(self, has_notes: bool) -> ReviewDecision {
        match self {
            Verdict::Approve if has_notes => ReviewDecision::Annotated,
            Verdict::Approve => ReviewDecision::Approved,
            Verdict::Revise => ReviewDecision::Annotated,
            Verdict::Stop => ReviewDecision::Dismissed,
        }
    }

    pub fn next_line(self, target: ReviewTarget) -> String {
        match self {
            Verdict::Approve => "Apply the notes and the directions, then start the next step. No second review is needed.".into(),
            Verdict::Revise => format!("Apply the notes and the directions, then show the revised {target} to the operator again."),
            Verdict::Stop => "Do not start the next step. Ask the operator.".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Direction {
    pub title: String,
    pub answer: String,
    pub picked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDocument {
    pub target: ReviewTarget,
    pub round: u32,
    pub reviewed_path: String,
    pub blob_sha: String,
    pub decision: ReviewDecision,
    pub notes: Vec<ReviewNote>,
    pub verdict: Option<Verdict>,
    pub directions: Vec<Direction>,
    pub steps_read: Vec<String>,
}

pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub fn quote_line(line: &str) -> String {
    line.trim_end_matches(['\r', '\n'])
        .chars()
        .take(QUOTE_MAX)
        .map(|c| match c {
            '"' => '\'',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

pub fn note_body(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

pub fn format_notes_file(doc: &ReviewDocument) -> String {
    let decision = doc.verdict.map_or(doc.decision, |verdict| {
        verdict.decision(!doc.notes.is_empty())
    });
    let mut out = format!(
        "# Review: {}, round {}\n\nReviewed: {}\nBlob: {}\nResult: {}\n",
        doc.target, doc.round, doc.reviewed_path, doc.blob_sha, decision
    );
    if let Some(verdict) = doc.verdict {
        out.push_str(&format!("Next: {}\n", verdict.next_line(doc.target)));
    }
    let mut notes: Vec<&ReviewNote> = doc.notes.iter().collect();
    notes.sort_by_key(|note| note.range);
    for (i, note) in notes.into_iter().enumerate() {
        out.push_str(&format!(
            "\nN{} {} {} \"{}\"\n{}\n",
            i + 1,
            note.kind,
            note.range,
            note.quote,
            tagged_body(note)
        ));
    }
    let directions: Vec<String> = doc.directions.iter().map(direction_line).collect();
    push_list(&mut out, "Directions", &directions);
    push_list(&mut out, "Steps marked as read", &doc.steps_read);
    out
}

fn tagged_body(note: &ReviewNote) -> String {
    let body = note_body(&note.text);
    match &note.step {
        Some(step) => format!("({step}) {body}"),
        None => body,
    }
}

fn direction_line(direction: &Direction) -> String {
    let untouched = if direction.picked {
        ""
    } else {
        " (not picked; recommendation)"
    };
    format!("{}: {}{untouched}", direction.title, direction.answer)
}

fn push_list(out: &mut String, heading: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    out.push_str(&format!("\n## {heading}\n\n"));
    for item in items {
        out.push_str(&format!("- {item}\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(kind: NoteKind, a: usize, b: usize, quote: &str, text: &str) -> ReviewNote {
        ReviewNote {
            kind,
            range: LineRange::new(a, b),
            quote: quote.into(),
            text: text.into(),
            step: None,
        }
    }

    fn document(decision: ReviewDecision, notes: Vec<ReviewNote>) -> ReviewDocument {
        ReviewDocument {
            target: ReviewTarget::Spec,
            round: 1,
            reviewed_path: "docs/specs/retry-limit.md".into(),
            blob_sha: "3f2a9c41d07e5b8a1c6e2f90d4b7a3c5e8f1d2a6".into(),
            decision,
            notes,
            verdict: None,
            directions: Vec::new(),
            steps_read: Vec::new(),
        }
    }

    fn contract_example() -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/specs/task-ledger.md");
        let spec = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let (_, after) = spec
            .split_once("```markdown\n# Review: spec, round 1\n")
            .unwrap();
        let (body, _) = after.split_once("```").unwrap();
        format!("# Review: spec, round 1\n{body}")
    }

    fn example_notes() -> Vec<ReviewNote> {
        vec![
            note(
                NoteKind::Change,
                12,
                14,
                "As an operator, I want the retry limit in the con",
                "Read the limit from the config file only. Drop the environment variable.",
            ),
            note(
                NoteKind::Question,
                40,
                40,
                "A negative limit means retry forever.",
                "Is \"retry forever\" needed? I expect a refusal instead.",
            ),
            note(
                NoteKind::Delete,
                58,
                63,
                "## Further Notes",
                "Remove this section. It repeats the Solution.",
            ),
        ]
    }

    #[test]
    fn story_27_notes_file_equals_the_example_of_the_contract() {
        let doc = document(ReviewDecision::Annotated, example_notes());
        assert_eq!(format_notes_file(&doc), contract_example());
    }

    #[test]
    fn story_19_notes_are_numbered_by_start_then_end_then_insertion() {
        let notes = vec![
            note(NoteKind::Delete, 9, 9, "q", "last"),
            note(NoteKind::Change, 2, 5, "q", "longer"),
            note(NoteKind::Change, 2, 3, "q", "first of two"),
            note(NoteKind::Question, 2, 3, "q", "second of two"),
        ];
        let text = format_notes_file(&document(ReviewDecision::Annotated, notes));
        let heads: Vec<&str> = text.lines().filter(|l| l.starts_with('N')).collect();
        assert_eq!(
            heads,
            [
                "N1 change L2-L3 \"q\"",
                "N2 question L2-L3 \"q\"",
                "N3 change L2-L5 \"q\"",
                "N4 delete L9-L9 \"q\"",
            ]
        );
    }

    #[test]
    fn story_27_a_file_with_no_notes_ends_at_the_result_line() {
        for decision in [ReviewDecision::Approved, ReviewDecision::Dismissed] {
            let text = format_notes_file(&document(decision, vec![]));
            assert!(text.ends_with(&format!("\nResult: {decision}\n")), "{text}");
        }
    }

    #[test]
    fn story_13_quote_holds_at_most_80_characters() {
        assert_eq!(quote_line(&"é".repeat(81)), "é".repeat(80));
        assert_eq!(quote_line(&"\"".repeat(81)), "'".repeat(80));
        assert_eq!(quote_line("short"), "short");
    }

    #[test]
    fn story_27_quote_stays_one_token_on_one_line() {
        assert_eq!(quote_line("a \"b\" c\r\n"), "a 'b' c");
        assert_eq!(quote_line("a\rb\u{1b}[0m"), "a b [0m");
    }

    #[test]
    fn story_27_blank_lines_in_a_note_collapse() {
        assert_eq!(note_body("  one\n\n  \ntwo  \n\n"), "one\ntwo");
        assert_eq!(note_body(" \n\t\n"), "");
    }

    #[test]
    fn story_8_lines_are_split_without_line_ends() {
        assert_eq!(split_lines("a\r\nb\n"), ["a", "b"]);
        assert_eq!(split_lines("a\n\nb"), ["a", "", "b"]);
        assert_eq!(split_lines(""), [""]);
    }

    fn walk_document(verdict: Verdict, notes: Vec<ReviewNote>) -> ReviewDocument {
        ReviewDocument {
            verdict: Some(verdict),
            ..document(ReviewDecision::Approved, notes)
        }
    }

    fn line_after<'a>(text: &'a str, prefix: &str) -> &'a str {
        text.lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("no {prefix} line in:\n{text}"))
    }

    #[test]
    fn a_verdict_sets_the_result_and_the_next_line() {
        let cases = [
            (Verdict::Approve, false, "approved", "Apply the notes and the directions, then start the next step. No second review is needed."),
            (Verdict::Approve, true, "annotated", "Apply the notes and the directions, then start the next step. No second review is needed."),
            (Verdict::Revise, false, "annotated", "Apply the notes and the directions, then show the revised spec to the operator again."),
            (Verdict::Stop, true, "dismissed", "Do not start the next step. Ask the operator."),
        ];
        for (verdict, with_notes, result, next) in cases {
            let notes = if with_notes { example_notes() } else { vec![] };
            let text = format_notes_file(&walk_document(verdict, notes));
            assert_eq!(line_after(&text, "Result: "), result, "{text}");
            assert_eq!(line_after(&text, "Next: "), next, "{text}");
            assert!(
                text.contains(&format!("Result: {result}\nNext: {next}\n")),
                "{text}"
            );
        }
    }

    #[test]
    fn the_revise_line_names_the_target() {
        let doc = ReviewDocument {
            target: ReviewTarget::Map,
            ..walk_document(Verdict::Revise, vec![])
        };
        let text = format_notes_file(&doc);
        assert!(
            line_after(&text, "Next: ").contains("the revised map"),
            "{text}"
        );
    }

    #[test]
    fn a_note_from_a_step_carries_the_step_tag() {
        let mut notes = example_notes();
        notes[0].step = Some("overview".into());
        let text = format_notes_file(&walk_document(Verdict::Revise, notes));
        assert!(
            text.contains("N1 change L12-L14 \"As an operator, I want the retry limit in the con\"\n(overview) Read the limit"),
            "{text}"
        );
        assert!(text.contains("\"\nIs \"retry forever\""), "{text}");
    }

    #[test]
    fn directions_and_read_steps_follow_the_notes() {
        let doc = ReviewDocument {
            directions: vec![
                Direction {
                    title: "Where does the limit live?".into(),
                    answer: "Config file".into(),
                    picked: true,
                },
                Direction {
                    title: "Backoff".into(),
                    answer: "Exponential".into(),
                    picked: false,
                },
                Direction {
                    title: "Cap".into(),
                    answer: "none".into(),
                    picked: true,
                },
            ],
            steps_read: vec!["problem".into(), "solution".into()],
            ..walk_document(Verdict::Approve, example_notes())
        };
        let text = format_notes_file(&doc);
        let expected = "Remove this section. It repeats the Solution.\n\n## Directions\n\n- Where does the limit live?: Config file\n- Backoff: Exponential (not picked; recommendation)\n- Cap: none\n\n## Steps marked as read\n\n- problem\n- solution\n";
        assert!(text.ends_with(expected), "{text}");
    }

    #[test]
    fn empty_directions_and_read_steps_write_no_section() {
        let text = format_notes_file(&walk_document(Verdict::Approve, vec![]));
        assert!(!text.contains("##"), "{text}");
        assert!(text.ends_with("No second review is needed.\n"), "{text}");
    }

    #[test]
    fn story_10_a_range_is_ordered() {
        assert_eq!(LineRange::new(9, 4).to_string(), "L4-L9");
    }
}
