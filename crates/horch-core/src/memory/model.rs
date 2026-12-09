use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const BOOK_SEED_MARKER: &str = "from a book, no evidence from us yet";

macro_rules! memory_enum {
    ($name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn parse(text: &str) -> Result<$name, MemoryError> {
                match text {
                    $($text => Ok($name::$variant),)+
                    other => Err(MemoryError::Validation(format!(
                        "'{other}' is not a {}; expected one of: {}",
                        stringify!($name),
                        [$($text),+].join(", ")
                    ))),
                }
            }

            pub fn check(column: &str) -> String {
                let words: Vec<String> = [$($text),+].iter().map(|w| format!("'{w}'")).collect();
                format!("CHECK ({column} IN ({}))", words.join(", "))
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let text = String::deserialize(d)?;
                $name::parse(&text).map_err(serde::de::Error::custom)
            }
        }
    };
}

memory_enum!(MemoryKind {
    Lesson = "lesson",
    Principle = "principle",
    TriedFailed = "tried-failed",
    NotTried = "not-tried",
});

memory_enum!(LessonPolarity {
    NecessaryTo = "necessary_to",
    DoesNotHelp = "does_not_help",
});

memory_enum!(MemoryStatus {
    Proposed = "proposed",
    SeedPending = "seed_pending",
    Rejected = "rejected",
    Active = "active",
    NeedsRecheck = "needs_recheck",
    Retired = "retired",
});

memory_enum!(RecheckReason {
    CitedFileChanged = "cited_file_changed",
    CitedFileMissing = "cited_file_missing",
    Superseded = "superseded",
    HarmThreshold = "harm_threshold",
});

memory_enum!(PrincipleOrigin {
    BookSeed = "book_seed",
    Abstracted = "abstracted",
});

memory_enum!(CitationKind {
    Task = "task",
    Commit = "commit",
    File = "file",
    Decision = "decision",
});

memory_enum!(LinkKind {
    Related = "related",
    AbstractedFrom = "abstracted_from",
    EvidenceWorked = "evidence_worked",
    EvidenceFailed = "evidence_failed",
    EvidenceNotTried = "evidence_not_tried",
});

memory_enum!(RecallVerdict {
    Helpful = "helpful",
    Harmless = "harmless",
    Harmful = "harmful",
});

#[derive(Debug)]
pub enum MemoryError {
    Validation(String),
    MemoryDisabled,
    NotFound(i64),
    RunNotFound(String),
    InvalidTransition {
        from: MemoryStatus,
        to: MemoryStatus,
    },
    InsufficientLessons {
        needed: usize,
        found: usize,
    },
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MemoryError::Validation(reason) => {
                write!(f, "the memory proposal is refused: {reason}")
            }
            MemoryError::MemoryDisabled => write!(f, "fleet memory is off for this session"),
            MemoryError::NotFound(id) => write!(f, "memory {id} does not exist"),
            MemoryError::RunNotFound(run) => write!(f, "the memory store has no run {run}"),
            MemoryError::InvalidTransition { from, to } => write!(
                f,
                "a memory cannot go from {} to {}",
                from.as_str(),
                to.as_str()
            ),
            MemoryError::InsufficientLessons { needed, found } => write!(
                f,
                "an abstracted principle needs {needed} approved cited lessons, found {found}"
            ),
        }
    }
}

impl std::error::Error for MemoryError {}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppliesWhen {
    pub project_key: Option<String>,
    pub languages: Vec<String>,
    pub path_globs: Vec<String>,
    pub task_kinds: Vec<String>,
    pub context: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalLesson {
    pub context: String,
    pub action: String,
    pub polarity: LessonPolarity,
    pub goal: String,
    pub cause: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryContent {
    Lesson(CausalLesson),
    Principle { origin: PrincipleOrigin },
    TriedFailed { approach: String, cause: String },
    NotTried { option: String, reason: String },
}

impl MemoryContent {
    pub fn kind(&self) -> MemoryKind {
        match self {
            MemoryContent::Lesson(_) => MemoryKind::Lesson,
            MemoryContent::Principle { .. } => MemoryKind::Principle,
            MemoryContent::TriedFailed { .. } => MemoryKind::TriedFailed,
            MemoryContent::NotTried { .. } => MemoryKind::NotTried,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation {
    pub kind: CitationKind,
    pub reference: String,
    pub cited_at: String,
    pub file_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryLink {
    pub from_memory_id: i64,
    pub to_memory_id: i64,
    pub kind: LinkKind,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRevision {
    pub revision_no: i64,
    pub prior_summary: String,
    pub prior_body: String,
    pub prior_content: Option<MemoryContent>,
    pub changed_at: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRecord {
    pub memory_id: i64,
    pub status: MemoryStatus,
    pub content: MemoryContent,
    pub applies_when: AppliesWhen,
    pub summary: String,
    pub body: String,
    pub provenance_label: Option<String>,
    pub confirmed_runs: u32,
    pub recheck_reason: Option<RecheckReason>,
    pub recheck_at: Option<String>,
    pub ended_at: Option<String>,
    pub end_reason: Option<String>,
    pub proposed_run_id: Option<String>,
    pub proposed_task_id: Option<String>,
    pub proposed_by: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub citations: Vec<Citation>,
    pub links: Vec<MemoryLink>,
    pub revisions: Vec<MemoryRevision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalInput {
    pub content: MemoryContent,
    pub applies_when: AppliesWhen,
    pub summary: String,
    pub body: String,
    pub citations: Vec<Citation>,
    pub run_id: Option<String>,
    pub task_id: Option<String>,
    pub proposed_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MemoryFilter {
    pub status: Option<MemoryStatus>,
    pub project_key: Option<String>,
    pub kind: Option<MemoryKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRecallRecord {
    pub recall_id: i64,
    pub run_id: String,
    pub task_id: String,
    pub worker_id: String,
    pub memory_id: i64,
    pub recalled_at: String,
    pub verdict: Option<RecallVerdict>,
    pub verdict_note: Option<String>,
    pub marked_at: Option<String>,
}

pub fn render_lesson_statement(lesson: &CausalLesson, confirmed_runs: u32) -> String {
    let modal = if confirmed_runs >= 2 { "should" } else { "may" };
    let link = match lesson.polarity {
        LessonPolarity::NecessaryTo => "be necessary to",
        LessonPolarity::DoesNotHelp => "not help",
    };
    format!(
        "In {}, {} {modal} {link} {}, because {}",
        lesson.context, lesson.action, lesson.goal, lesson.cause
    )
}
