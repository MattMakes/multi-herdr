use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fate {
    Kept,
    Unclear,
    Lost,
}

pub(super) fn fate(landed_diff: &str, my_diff: &str) -> Result<Fate> {
    let (landed, mine) = (hunks(landed_diff)?, hunks(my_diff)?);
    if landed.is_empty() || mine.is_empty() {
        return Ok(Fate::Unclear);
    }
    let (landed_counts, my_counts) = (line_counts(&landed), line_counts(&mine));
    let is_missing = |hunk: &Hunk| {
        hunk.changed_lines().any(|(line, change)| {
            let count = |counts: &LineCounts| counts.get(line).copied().unwrap_or(0);
            (count(&my_counts) - count(&landed_counts)) * change < 0
        })
    };
    let fates = landed
        .iter()
        .filter(|hunk| !mine.contains(hunk) && is_missing(hunk))
        .map(|hunk| fate_of(hunk, &mine));
    Ok(fates.max().unwrap_or(Fate::Kept))
}

pub(super) fn fate_of_a_new_file(landed: &[u8], mine: &[u8]) -> Fate {
    let (landed, mine) = (
        String::from_utf8_lossy(landed),
        String::from_utf8_lossy(mine),
    );
    let mine: HashSet<&str> = mine.lines().collect();
    let is_kept = landed
        .lines()
        .any(|line| has_text(line) && mine.contains(line));
    if is_kept {
        Fate::Kept
    } else {
        Fate::Unclear
    }
}

fn fate_of(landed: &Hunk, mine: &[Hunk]) -> Fate {
    let near: Vec<&Hunk> = mine.iter().filter(|hunk| hunk.touches(landed)).collect();
    if near.is_empty() {
        return Fate::Lost;
    }
    let is_written = |line: &String| near.iter().any(|hunk| hunk.added.contains(line));
    let is_untouched = |at: usize| !near.iter().any(|hunk| hunk.at.contains(&at));
    let mut removed = landed.at.clone().zip(&landed.removed);
    let has_landed_line = landed
        .added
        .iter()
        .any(|line| has_text(line) && !landed.removed.contains(line) && is_written(line));
    let has_old_line = removed.any(|(at, line)| {
        has_text(line) && !landed.added.contains(line) && (is_untouched(at) || is_written(line))
    });
    match (has_landed_line, has_old_line) {
        (true, _) => Fate::Kept,
        (false, true) => Fate::Lost,
        (false, false) if landed.added.is_empty() => Fate::Kept,
        (false, false) => Fate::Unclear,
    }
}

fn has_text(line: &str) -> bool {
    line.contains(char::is_alphanumeric)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    at: Range<usize>,
    removed: Vec<String>,
    added: Vec<String>,
}

impl Hunk {
    fn touches(&self, other: &Hunk) -> bool {
        self.at.start <= other.at.end && other.at.start <= self.at.end
    }

    fn changed_lines(&self) -> impl Iterator<Item = (&String, i64)> {
        let removed = self.removed.iter().map(|line| (line, -1));
        let added = self.added.iter().map(|line| (line, 1));
        removed.chain(added).filter(|(line, _)| has_text(line))
    }
}

type LineCounts = BTreeMap<String, i64>;

fn line_counts(hunks: &[Hunk]) -> LineCounts {
    let mut counts = LineCounts::new();
    for (line, change) in hunks.iter().flat_map(Hunk::changed_lines) {
        *counts.entry(line.clone()).or_default() += change;
    }
    counts
}

fn hunks(diff: &str) -> Result<Vec<Hunk>> {
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in diff.split_terminator('\n') {
        if let Some(header) = line.strip_prefix("@@ -") {
            let at = old_lines(header).with_context(|| format!("git diff gave {line:?}"))?;
            hunks.push(Hunk {
                at,
                removed: Vec::new(),
                added: Vec::new(),
            });
        } else if let Some(hunk) = hunks.last_mut() {
            if let Some(removed) = line.strip_prefix('-') {
                hunk.removed.push(removed.to_string());
            } else if let Some(added) = line.strip_prefix('+') {
                hunk.added.push(added.to_string());
            }
        }
    }
    Ok(hunks)
}

fn old_lines(header: &str) -> Option<Range<usize>> {
    let (old, _) = header.split_once(' ')?;
    let (first, count) = old.split_once(',').unwrap_or((old, "1"));
    let (first, count): (usize, usize) = (first.parse().ok()?, count.parse().ok()?);
    let start = if count == 0 {
        first
    } else {
        first.checked_sub(1)?
    };
    Some(start..start + count)
}
