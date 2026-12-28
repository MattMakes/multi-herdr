use std::collections::BTreeSet;

pub fn slug(title: &str) -> String {
    let lower: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    lower
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub(crate) fn ticked(items: &[String]) -> String {
    items
        .iter()
        .map(|i| format!("`{i}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn normalize(path: &str) -> String {
    let mut p = path.trim();
    while let Some(rest) = p.strip_prefix("./") {
        p = rest;
    }
    p.to_string()
}

pub(crate) fn is_in_ai_docs(path: &str) -> bool {
    path.split('/').next() == Some("ai_docs")
}

pub(crate) fn fits_in_a_table_row(text: &str) -> bool {
    !text.contains(['|', '\n', '\r'])
}

pub(crate) fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    items
        .into_iter()
        .filter(|i| seen.insert(i.clone()))
        .collect()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| "`'\"?,.;:()".contains(c)))
}

pub(crate) fn names_path(question: &str, path: &str) -> bool {
    words(question).any(|w| w == path)
}

pub(crate) fn named_phases(question: &str) -> Vec<String> {
    let lower = question.to_lowercase();
    let all: Vec<&str> = words(&lower).collect();
    all.windows(2)
        .filter(|w| w[0] == "phase" && w[1].len() == 2 && w[1].chars().all(|c| c.is_ascii_digit()))
        .map(|w| w[1].to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_keeps_letters_and_digits_and_joins_words_with_dashes() {
        assert_eq!(
            slug("Build safety net & debt ledger!"),
            "build-safety-net-debt-ledger"
        );
        assert_eq!(slug("  Phase 2: DDD  "), "phase-2-ddd");
    }
}
