use std::collections::{BTreeMap, BTreeSet};

use horch_core::skills::catalog::is_graph_path;
use horch_core::skills::{SkillCatalog, BUNDLED_SKILL_FILES};

use super::{EXEMPT_FILES, EXEMPT_FROM_TEXT_ONLY, MAX_SKILL_DIR_BYTES, MAX_SKILL_MD_BYTES};

fn budget_exempt() -> BTreeSet<String> {
    let catalog = SkillCatalog::bundled().unwrap();
    catalog
        .entries()
        .filter(|e| {
            e.copied
                .as_ref()
                .is_some_and(|c| c.verbatim || c.budget_exempt.is_some())
        })
        .map(|e| e.id.to_string())
        .collect()
}

fn skill_sizes<'a>(files: &[(&'a str, &[u8])]) -> BTreeMap<&'a str, (usize, usize)> {
    let mut sizes: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (path, bytes) in files {
        let Some((id, rel)) = path.split_once('/') else {
            continue;
        };
        if is_graph_path(rel) {
            continue;
        }
        let size = sizes.entry(id).or_default();
        size.1 += bytes.len();
        if rel == "SKILL.md" {
            size.0 = bytes.len();
        }
    }
    sizes
}

#[test]
fn skills_budget_exempt_only_over_budget() {
    let catalog = SkillCatalog::bundled().unwrap();
    let sizes = skill_sizes(BUNDLED_SKILL_FILES);
    for entry in catalog.entries() {
        if entry
            .copied
            .as_ref()
            .is_some_and(|c| c.budget_exempt.is_some())
        {
            let (md, dir) = sizes[entry.id.as_str()];
            assert!(
                md > MAX_SKILL_MD_BYTES || dir > MAX_SKILL_DIR_BYTES,
                "{}: within the budget ({md} / {dir} bytes); drop budget_exempt",
                entry.id
            );
        }
    }
}

#[test]
fn skills_bundled_size_budget() {
    let exempt = budget_exempt();
    for (id, (md, total)) in skill_sizes(BUNDLED_SKILL_FILES) {
        if !exempt.contains(id) {
            assert!(md <= MAX_SKILL_MD_BYTES, "{id}/SKILL.md: {md} bytes");
            assert!(total <= MAX_SKILL_DIR_BYTES, "{id}: {total} bytes");
        }
    }
}

#[test]
fn skills_bundled_text_only() {
    for (path, bytes) in BUNDLED_SKILL_FILES {
        let Some((id, rel)) = path.split_once('/') else {
            continue;
        };
        if EXEMPT_FROM_TEXT_ONLY.contains(&id) || EXEMPT_FILES.contains(path) {
            continue;
        }
        let graph_yaml = is_graph_path(rel) && path.ends_with(".yaml");
        assert!(
            path.ends_with(".md") || path.ends_with(".txt") || graph_yaml,
            "{path}"
        );
        assert!(std::str::from_utf8(bytes).is_ok(), "{path} is not UTF-8");
    }
}
