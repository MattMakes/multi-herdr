use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{field_block, ticket_facts, version_of, TicketFacts, TICKET_VERSION};
use crate::taskledger::contention::god_files::GodFileJudgement;
use crate::taskledger::contention::grouping::{WorktreeGroupJudgement, WorktreeOverride};
use crate::taskledger::model::WorkKind;
use crate::taskledger::util::paths_overlap;

const MAX_GROUP_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnEntry {
    pub path: String,
    pub reason: Option<String>,
}

pub fn parse_own_line(line: &str) -> Result<Vec<OwnEntry>, String> {
    parse_entries(line, "Own")
}

pub fn parse_breaks_down_line(line: &str) -> Result<Vec<String>, String> {
    parse_entries(line, "Breaks down")?
        .into_iter()
        .map(|entry| match entry.reason {
            None => Ok(entry.path),
            Some(_) => Err(format!(
                "Breaks down takes no reason after '{}': list only backticked files",
                entry.path
            )),
        })
        .collect()
}

pub fn parse_worktree_line(line: &str) -> Result<WorktreeOverride, String> {
    match without_ticks(field_value(line)) {
        "isolated" => Ok(WorktreeOverride::Isolated),
        "shared" => Ok(WorktreeOverride::Shared),
        "none" => Ok(WorktreeOverride::NoWorktree),
        name if is_group_name(name) => Ok(WorktreeOverride::Group(name.to_string())),
        other => Err(format!(
            "Worktree '{other}' is not isolated, shared, none or a group name; a group name has \
             1 to {MAX_GROUP_NAME} characters from a-z, 0-9 and -, and does not start with -"
        )),
    }
}

pub fn validate_item_own_breaks_down_and_worktree(
    text: &str,
    relative_to: &Path,
) -> Vec<(usize, String)> {
    let project = ProjectLayout::read(relative_to);
    let facts = ticket_facts(text);
    let mut problems = unreported_malformed_lines(text);
    if let Some((line, own)) = field_line(text, "Own") {
        let entries = parse_own_line(own).unwrap_or_default();
        let found = entries
            .iter()
            .filter_map(|e| own_entry_problem(e, &project));
        problems.extend(found.map(|p| (line, p)));
    }
    if let Some((line, _)) = field_line(text, "Breaks down") {
        let found = validate_breaks_down_entries(&facts, &project);
        problems.extend(found.into_iter().map(|p| (line, p)));
    }
    if let Some((line, _)) = field_line(text, "Worktree") {
        let declares_break_down = field_line(text, "Breaks down").is_some();
        let found = validate_worktree_override(&facts, declares_break_down);
        problems.extend(found.map(|p| (line, p)));
    }
    problems
}

pub fn parse_god_file_judgements(map_text: &str) -> BTreeMap<String, GodFileJudgement> {
    section_bullets(map_text, "God files")
        .into_iter()
        .filter_map(god_file_bullet)
        .flat_map(|(paths, judgement)| paths.into_iter().map(move |p| (p, judgement.clone())))
        .collect()
}

pub fn parse_worktree_group_judgements(map_text: &str) -> BTreeMap<String, WorktreeGroupJudgement> {
    section_bullets(map_text, "Worktree groups")
        .into_iter()
        .filter_map(worktree_group_bullet)
        .collect()
}

pub fn unread_worktree_group_notes(map_text: &str) -> Vec<String> {
    let read = parse_worktree_group_judgements(map_text);
    section_bullets(map_text, "Worktree groups")
        .into_iter()
        .filter(|bullet| {
            worktree_group_bullet(bullet)
                .is_none_or(|(name, judgement)| read.get(&name) != Some(&judgement))
        })
        .map(str::to_string)
        .collect()
}

fn own_entry_problem(entry: &OwnEntry, project: &ProjectLayout) -> Option<String> {
    let path = &entry.path;
    if project.is_in_ai_docs(path) {
        return Some(ai_docs_problem("Own", path));
    }
    if let Some(what) = project.whole_crate(path) {
        return Some(format!(
            "Own names '{path}', which is {what}; a reason does not allow it: list exact files or \
             a narrower folder"
        ));
    }
    if !project.is_folder(path) {
        return None;
    }
    if !path.ends_with('/') {
        return Some(format!(
            "Own names the folder '{path}' without a trailing /: write `{path}/` (<reason>) on \
             the same line, or list exact files"
        ));
    }
    let has_reason = entry.reason.as_deref().is_some_and(|r| !r.is_empty());
    (!has_reason).then(|| {
        format!(
            "Own names the folder '{path}' with no reason: add (<reason>) after it on the same \
             line, or list exact files"
        )
    })
}

fn validate_breaks_down_entries(facts: &TicketFacts, project: &ProjectLayout) -> Vec<String> {
    let problem_of = |path: &String| {
        if project.is_in_ai_docs(path) {
            Some(ai_docs_problem("Breaks down", path))
        } else if project.is_folder(path) {
            Some(format!(
                "Breaks down names '{path}', which is a folder: name exact files"
            ))
        } else if !facts.own.iter().any(|own| paths_overlap(own, path)) {
            Some(format!(
                "Breaks down names '{path}', which Own does not cover: add it to Own"
            ))
        } else {
            None
        }
    };
    facts.breaks_down.iter().filter_map(problem_of).collect()
}

fn validate_worktree_override(facts: &TicketFacts, declares_break_down: bool) -> Option<String> {
    let name = match &facts.worktree_override {
        Some(WorktreeOverride::Group(name)) => name,
        Some(WorktreeOverride::NoWorktree) if facts.kind != Some(WorkKind::Report) => {
            return Some(
                "Worktree is none, but only a ticket with Kind: report can work without a \
                 worktree; write isolated, or leave the line out"
                    .to_string(),
            );
        }
        _ => return None,
    };
    if declares_break_down {
        return Some(format!(
            "Worktree names the group '{name}', but the ticket has a Breaks down field: a \
             break-down task runs alone first, so write isolated"
        ));
    }
    (facts.parallel == Some(false)).then(|| {
        format!(
            "Worktree names the group '{name}', but the ticket says Parallel: no; write isolated \
             or set Parallel: yes"
        )
    })
}

fn ai_docs_problem(field: &str, path: &str) -> String {
    format!(
        "{field} names '{path}' in ai_docs/, which is outside git: omit Own with Kind: report, or \
         list tracked repository paths"
    )
}

fn unreported_malformed_lines(text: &str) -> Vec<(usize, String)> {
    let malformed = |name: &str, line: &str| match name {
        "Own" => parse_own_line(line).err(),
        "Breaks down" => parse_breaks_down_line(line).err(),
        _ => parse_worktree_line(line).err(),
    };
    ["Own", "Breaks down", "Worktree"]
        .into_iter()
        .filter_map(|name| {
            let (number, line) = field_line(text, name)?;
            Some((number, malformed(name, line)?))
        })
        .filter(|(number, _)| !format_check_reads(text, *number))
        .collect()
}

fn format_check_reads(text: &str, number: usize) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    field_block(&lines).is_ok_and(|(start, block)| {
        version_of(lines[start]).as_deref() == Some(TICKET_VERSION) && block.contains(&(number - 1))
    })
}

fn field_line<'a>(text: &'a str, name: &str) -> Option<(usize, &'a str)> {
    let prefix = format!("**{}:**", name.to_lowercase());
    text.lines()
        .enumerate()
        .filter(|(_, line)| line.trim().to_lowercase().starts_with(&prefix))
        .last()
        .map(|(i, line)| (i + 1, line.trim()))
}

struct ProjectLayout {
    root: PathBuf,
    canonical_root: PathBuf,
    crates: Vec<Vec<String>>,
}

impl ProjectLayout {
    fn read(root: &Path) -> Self {
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
        let mut members = workspace_members(&manifest);
        if members.is_empty() {
            members.push("crates/*".into());
        }
        if manifest.lines().any(|l| l.trim() == "[package]") {
            members.push(".".into());
        }
        let segments_of = |member: &String| {
            let member = canonical_path(member);
            segments(&member).into_iter().map(str::to_string).collect()
        };
        ProjectLayout {
            root: root.to_path_buf(),
            canonical_root: root.canonicalize().unwrap_or(root.to_path_buf()),
            crates: members.iter().map(segments_of).collect(),
        }
    }

    fn is_folder(&self, path: &str) -> bool {
        path.ends_with('/') || self.root.join(path).is_dir()
    }

    fn is_in_ai_docs(&self, path: &str) -> bool {
        self.inside(path)
            .is_some_and(|relative| segments(&relative).first() == Some(&"ai_docs"))
    }

    fn whole_crate(&self, path: &str) -> Option<&'static str> {
        let relative = self.inside(path)?;
        let named = segments(&relative);
        let Some(last) = named.last() else {
            return Some("the repository root");
        };
        let is_file = self.root.join(path).is_file() || last.contains('.');
        if is_file && !self.is_folder(path) {
            return None;
        }
        self.crates
            .iter()
            .find_map(|member| crate_part(member, &named))
            .or_else(|| self.crate_part_on_disk(&relative))
    }

    fn crate_part_on_disk(&self, relative: &str) -> Option<&'static str> {
        let has_manifest = |folder: &str| self.root.join(folder).join("Cargo.toml").is_file();
        let folder = relative.trim_end_matches('/');
        if has_manifest(folder) {
            return Some("a whole crate");
        }
        folder
            .strip_suffix("/src")
            .filter(|parent| has_manifest(parent))
            .map(|_| "the whole source of a crate")
    }

    fn inside(&self, path: &str) -> Option<String> {
        if !path.starts_with('/') {
            return Some(path.to_string());
        }
        let absolute = Path::new(path);
        let resolved = resolve_existing_part(absolute);
        absolute
            .strip_prefix(&self.root)
            .or_else(|_| resolved.strip_prefix(&self.canonical_root))
            .ok()
            .map(|relative| relative.to_string_lossy().into_owned())
    }
}

fn crate_part(member: &[String], named: &[&str]) -> Option<&'static str> {
    let agree = member.iter().zip(named).all(|(m, n)| glob_matches(m, n));
    if !agree {
        return None;
    }
    if named.len() < member.len() {
        return Some("a folder that holds whole crates");
    }
    match &named[member.len()..] {
        [] => Some("a whole crate"),
        ["src"] => Some("the whole source of a crate"),
        _ => None,
    }
}

fn glob_matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((head, tail)) => name
            .strip_prefix(head)
            .is_some_and(|rest| rest.ends_with(tail)),
        None => pattern == name,
    }
}

fn workspace_members(manifest: &str) -> Vec<String> {
    let list: String = manifest
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .skip_while(|line| *line != "[workspace]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .skip_while(|line| {
            line.split_once('=')
                .is_none_or(|(key, _)| key.trim() != "members")
        })
        .collect();
    list.split(']')
        .next()
        .unwrap_or("")
        .split(['"', '\''])
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

fn resolve_existing_part(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|ancestor| {
            let resolved = ancestor.canonicalize().ok()?;
            Some(resolved.join(path.strip_prefix(ancestor).ok()?))
        })
        .unwrap_or(path.to_path_buf())
}

fn segments(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .collect()
}

fn canonical_path(raw: &str) -> String {
    let raw = raw.trim();
    let mut kept: Vec<&str> = Vec::new();
    for segment in segments(raw) {
        match (segment, kept.last()) {
            ("..", Some(&last)) if last != ".." => {
                kept.pop();
            }
            _ => kept.push(segment),
        }
    }
    let root = if raw.starts_with('/') { "/" } else { "" };
    let names_folder = matches!(raw.rsplit('/').next(), Some("" | "." | ".."));
    match (kept.is_empty(), names_folder) {
        (true, _) if root.is_empty() => ".".into(),
        (false, true) => format!("{root}{}/", kept.join("/")),
        _ => format!("{root}{}", kept.join("/")),
    }
}

fn parse_entries(line: &str, field: &str) -> Result<Vec<OwnEntry>, String> {
    let value = field_value(line);
    if !value.contains('`') {
        return Err(format!("{field} names no backticked path"));
    }
    let (commas, is_closed) = top_level(value, ',');
    if !is_closed {
        return Err(format!(
            "{field} has a backtick or a parenthesis that does not close"
        ));
    }
    split_at(value, &commas)
        .into_iter()
        .map(|entry| {
            parse_entry(entry).ok_or_else(|| {
                format!("{field} entry '{entry}' is not `<path>` or `<path>` (<reason>)")
            })
        })
        .collect()
}

fn parse_entry(entry: &str) -> Option<OwnEntry> {
    let (path, after) = entry.strip_prefix('`')?.split_once('`')?;
    if path.trim().is_empty() {
        return None;
    }
    let reason = match after.trim() {
        "" => None,
        reason => Some(reason.strip_prefix('(')?.strip_suffix(')')?.trim().into()),
    };
    Some(OwnEntry {
        path: canonical_path(path),
        reason,
    })
}

fn field_value(line: &str) -> &str {
    line.split_once(":**").map_or("", |(_, value)| value.trim())
}

fn top_level(text: &str, wanted: char) -> (Vec<usize>, bool) {
    let mut found = Vec::new();
    let mut is_ticked = false;
    let mut depth = 0usize;
    for (at, ch) in text.char_indices() {
        match ch {
            '`' => is_ticked = !is_ticked,
            _ if is_ticked => {}
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if ch == wanted && depth == 0 => found.push(at),
            _ => {}
        }
    }
    (found, !is_ticked && depth == 0)
}

fn split_at<'a>(text: &'a str, commas: &[usize]) -> Vec<&'a str> {
    let starts = std::iter::once(0).chain(commas.iter().map(|at| at + 1));
    let ends = commas.iter().copied().chain([text.len()]);
    starts
        .zip(ends)
        .map(|(start, end)| text[start..end].trim())
        .collect()
}

fn section_bullets<'a>(text: &'a str, heading: &str) -> Vec<&'a str> {
    let mut bullets = Vec::new();
    let mut open_fence: Option<&str> = None;
    let mut is_in_section = false;
    for line in text.lines().map(str::trim) {
        if let Some(fence) = open_fence {
            if line.starts_with(fence) && fence_of(line) == Some(line) {
                open_fence = None;
            }
            continue;
        }
        open_fence = fence_of(line);
        if let Some(title) = line.strip_prefix("## ").or(line.strip_prefix("# ")) {
            is_in_section = title.trim().eq_ignore_ascii_case(heading);
        } else if is_in_section {
            bullets.extend(line.strip_prefix("- ").or(line.strip_prefix("* ")));
        }
    }
    bullets
}

fn fence_of(line: &str) -> Option<&str> {
    ['`', '~'].into_iter().find_map(|mark| {
        let length = line.len() - line.trim_start_matches(mark).len();
        (length >= 3).then(|| &line[..length])
    })
}

fn god_file_bullet(bullet: &str) -> Option<(Vec<String>, GodFileJudgement)> {
    let (head, verdict) = split_at_colon(bullet)?;
    let paths = judged_paths(head)?;
    if let Some(rest) = after_word(verdict, "leave") {
        let reason = after_dash(rest)?;
        return Some((paths, GodFileJudgement::Leave { reason }));
    }
    let rest = after_word(verdict, "break down")?.trim_start();
    let (by_keys, rest) = match rest.strip_prefix("(in ") {
        Some(keyed) => {
            let (keys, rest) = keyed.split_once(')')?;
            (key_list(keys), rest)
        }
        None => (Vec::new(), rest),
    };
    let reason = after_dash(rest)?;
    Some((paths, GodFileJudgement::BreakDown { by_keys, reason }))
}

fn worktree_group_bullet(bullet: &str) -> Option<(String, WorktreeGroupJudgement)> {
    let (head, rest) = split_at_colon(bullet)?;
    if let Some(name) = after_word(head, "group ") {
        let name = without_ticks(name.trim());
        let (keys, reason) = split_at_dash(rest)?;
        let keys = key_list(keys);
        return (is_group_name(name) && !keys.is_empty())
            .then(|| (name.into(), WorktreeGroupJudgement::Group { keys, reason }));
    }
    let listed = after_word(head, "isolated")?.trim();
    let keys = key_list(listed.strip_prefix('(')?.strip_suffix(')')?);
    if keys.is_empty() || rest.is_empty() {
        return None;
    }
    let name = format!("isolated ({})", keys.join(", "));
    let reason = rest.to_string();
    Some((name, WorktreeGroupJudgement::Isolated { keys, reason }))
}

fn split_at_colon(bullet: &str) -> Option<(&str, &str)> {
    let at = *top_level(bullet, ':').0.first()?;
    Some((bullet[..at].trim(), bullet[at + 1..].trim()))
}

fn judged_paths(head: &str) -> Option<Vec<String>> {
    split_at(head, &top_level(head, ',').0)
        .into_iter()
        .map(|entry| {
            if entry.starts_with('`') {
                return parse_entry(entry).map(|e| e.path);
            }
            let path = entry.split('(').next()?.trim();
            let is_one_word = !path.is_empty() && !path.contains(char::is_whitespace);
            is_one_word.then(|| canonical_path(path))
        })
        .collect()
}

fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    head.eq_ignore_ascii_case(word).then(|| &text[word.len()..])
}

fn after_dash(text: &str) -> Option<String> {
    let text = text.trim_start();
    let reason = ["—", "--", "-"]
        .into_iter()
        .find_map(|dash| text.strip_prefix(dash))?
        .trim();
    (!reason.is_empty()).then(|| reason.to_string())
}

fn split_at_dash(text: &str) -> Option<(&str, String)> {
    let at = [" — ", " -- ", " - "]
        .into_iter()
        .filter_map(|dash| text.find(dash))
        .min()?;
    Some((&text[..at], after_dash(&text[at..])?))
}

fn key_list(keys: &str) -> Vec<String> {
    keys.split(',')
        .map(|key| without_ticks(key.trim()).to_string())
        .filter(|key| !key.is_empty())
        .collect()
}

fn is_group_name(name: &str) -> bool {
    let is_kebab = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    (1..=MAX_GROUP_NAME).contains(&name.len())
        && !name.starts_with('-')
        && name.chars().all(is_kebab)
}

fn without_ticks(text: &str) -> &str {
    text.strip_prefix('`')
        .and_then(|t| t.strip_suffix('`'))
        .unwrap_or(text)
}
