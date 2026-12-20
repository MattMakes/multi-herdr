use std::path::{Component, Path};

use super::model::{Citation, CitationKind, MemoryContent, MemoryError, ProposalInput};

pub(super) fn proposal(input: &ProposalInput) -> Result<(), MemoryError> {
    context_line(&input.applies_when.context)?;
    project_scope(input)?;
    statement("summary", &input.summary)?;
    citations(&input.citations)?;
    content(&input.content)
}

fn refuse(reason: String) -> Result<(), MemoryError> {
    Err(MemoryError::Validation(reason))
}

fn context_line(context: &str) -> Result<(), MemoryError> {
    if context.trim().is_empty() {
        return refuse(
            "applies_when.context is empty; write 1 line that says when this memory applies".into(),
        );
    }
    if context.contains(['\n', '\r']) {
        return refuse("applies_when.context must be 1 line; remove the line breaks".into());
    }
    Ok(())
}

fn project_scope(input: &ProposalInput) -> Result<(), MemoryError> {
    let kind = input.content.kind().as_str();
    match (&input.content, &input.applies_when.project_key) {
        (MemoryContent::Principle { .. }, Some(_)) => {
            refuse("a principle applies to every project; remove applies_when.project_key".into())
        }
        (MemoryContent::Principle { .. }, None) => Ok(()),
        (_, None) => refuse(format!(
            "a {kind} belongs to 1 project; set applies_when.project_key"
        )),
        (_, Some(key)) if key.trim().is_empty() => refuse(format!(
            "a {kind} belongs to 1 project; applies_when.project_key is empty"
        )),
        _ => Ok(()),
    }
}

fn citations(citations: &[Citation]) -> Result<(), MemoryError> {
    if citations.is_empty() {
        return refuse(
            "a proposal needs at least 1 citation: a task, a commit, a file or a decision".into(),
        );
    }
    citations.iter().try_for_each(citation)
}

fn citation(citation: &Citation) -> Result<(), MemoryError> {
    let kind = citation.kind.as_str();
    if citation.reference.trim().is_empty() {
        return refuse(format!("a {kind} citation has an empty reference"));
    }
    if crate::clock::parse(&citation.cited_at).is_none() {
        return refuse(format!(
            "the {kind} citation '{}' has the date '{}', which is not a date; use YYYY-MM-DD",
            citation.reference, citation.cited_at
        ));
    }
    if citation.kind == CitationKind::File && !inside_repository(&citation.reference) {
        return refuse(format!(
            "the file citation '{}' must be a relative path inside the repository",
            citation.reference
        ));
    }
    Ok(())
}

fn inside_repository(reference: &str) -> bool {
    Path::new(reference)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

fn content(content: &MemoryContent) -> Result<(), MemoryError> {
    match content {
        MemoryContent::Lesson(lesson) => {
            filled("lesson context", &lesson.context)?;
            filled("lesson goal", &lesson.goal)?;
            statement("lesson action", &lesson.action)?;
            statement("lesson cause", &lesson.cause)
        }
        MemoryContent::Principle { .. } => Ok(()),
        MemoryContent::TriedFailed { approach, cause } => {
            statement("tried-failed approach", approach)?;
            statement("tried-failed cause", cause)
        }
        MemoryContent::NotTried { option, reason } => {
            statement("not-tried option", option)?;
            statement("not-tried reason", reason)
        }
    }
}

fn filled(field: &str, text: &str) -> Result<(), MemoryError> {
    if text.trim().is_empty() {
        return refuse(format!("the {field} is empty"));
    }
    Ok(())
}

fn statement(field: &str, text: &str) -> Result<(), MemoryError> {
    filled(field, text)?;
    match stub(text.trim()) {
        Some(what) => refuse(format!(
            "the {field} '{}' names only {what}; say what was done and why it matters",
            text.trim()
        )),
        None => Ok(()),
    }
}

fn stub(text: &str) -> Option<&'static str> {
    if is_task_id(text) {
        Some("a task ID")
    } else if is_worker_role(text) {
        Some("a worker role")
    } else if is_file_path(text) {
        Some("a file path")
    } else {
        None
    }
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_task_id(text: &str) -> bool {
    text.strip_prefix("T-").is_some_and(digits)
}

fn is_worker_role(text: &str) -> bool {
    let Some((name, number)) = text.rsplit_once('-') else {
        return false;
    };
    digits(number)
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
        && name.bytes().any(|b| b.is_ascii_lowercase())
}

fn is_file_path(text: &str) -> bool {
    if text.contains(char::is_whitespace) {
        return false;
    }
    let has_extension = Path::new(text).extension().is_some_and(|e| {
        e.to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric())
    });
    text.contains('/') || has_extension
}
