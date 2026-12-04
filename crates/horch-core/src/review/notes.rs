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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDocument {
    pub target: ReviewTarget,
    pub round: u32,
    pub reviewed_path: String,
    pub blob_sha: String,
    pub decision: ReviewDecision,
    pub notes: Vec<ReviewNote>,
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
    let mut out = format!(
        "# Review: {}, round {}\n\nReviewed: {}\nBlob: {}\nResult: {}\n",
        doc.target, doc.round, doc.reviewed_path, doc.blob_sha, doc.decision
    );
    let mut notes: Vec<&ReviewNote> = doc.notes.iter().collect();
    notes.sort_by_key(|note| note.range);
    for (i, note) in notes.into_iter().enumerate() {
        out.push_str(&format!(
            "\nN{} {} {} \"{}\"\n{}\n",
            i + 1,
            note.kind,
            note.range,
            note.quote,
            note_body(&note.text)
        ));
    }
    out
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

    #[test]
    fn story_10_a_range_is_ordered() {
        assert_eq!(LineRange::new(9, 4).to_string(), "L4-L9");
    }
}
