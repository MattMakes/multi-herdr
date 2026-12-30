use std::collections::BTreeSet;

use super::{field_block, field_name, runs_on, version_of, FIELDS, TICKET_VERSION};

const STRICT: [(&str, &str); 1] = [(
    runs_on::NAME,
    "**Runs on:** primary harness `<harness>` model `<model>` effort `<effort>`, fallback model \
     `<model>`",
)];

const LETTERS_FOR_A_NEAR_NAME: usize = 5;

pub(super) fn misread(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let block = readable_lines(&lines);
    let mut is_code = false;
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("## ") {
            break;
        }
        is_code ^= line.starts_with("```");
        if is_code || line.starts_with("# ") {
            continue;
        }
        let is_a_field = block.contains(&i) && field_name(line).is_some_and(is_known);
        let meant = labels(line)
            .skip(usize::from(is_a_field))
            .find_map(|label| {
                let (_, form) = STRICT.iter().find(|(name, _)| means(label, name))?;
                Some((label, form))
            });
        if let Some((label, form)) = meant {
            found.push((
                i + 1,
                format!(
                    "no worker obeys '{label}' here; write it as its own line in the field block, \
                     which starts with <!-- horch-ticket: {TICKET_VERSION} -->: {form}"
                ),
            ));
        }
    }
    found
}

fn readable_lines(lines: &[&str]) -> BTreeSet<usize> {
    match field_block(lines) {
        Ok((start, block)) if version_of(lines[start]).as_deref() == Some(TICKET_VERSION) => {
            block.into_iter().collect()
        }
        _ => BTreeSet::new(),
    }
}

fn is_known(name: &str) -> bool {
    FIELDS.iter().any(|known| known.eq_ignore_ascii_case(name))
}

fn labels(line: &str) -> impl Iterator<Item = &str> {
    let before_a_colon = line.match_indices(':').map(|(at, _)| {
        let label = line[..at].trim_end_matches(['*', '_', ' ']);
        let start = label
            .rfind(|c: char| !(c.is_alphanumeric() || c == ' ' || c == '-'))
            .map_or(0, |at| {
                at + label[at..].chars().next().map_or(1, char::len_utf8)
            });
        label[start..].trim()
    });
    let bold = line.split("**").skip(1).step_by(2);
    before_a_colon.chain(bold.filter(|label| !label.contains(':')))
}

fn means(label: &str, name: &str) -> bool {
    let letters = |text: &str| -> Vec<char> {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let (label, name) = (letters(label), letters(name));
    label == name || (name.len() >= LETTERS_FOR_A_NEAR_NAME && differ_by_1(&label, &name))
}

fn differ_by_1(a: &[char], b: &[char]) -> bool {
    let same_start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[same_start..], &b[same_start..]);
    let same_end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    a.len().max(b.len()) - same_end <= 1
}

#[cfg(test)]
mod tests;
