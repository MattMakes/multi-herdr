use std::collections::BTreeSet;

use horch_core::skills::catalog::is_graph_path;
use horch_core::skills::BUNDLED_SKILL_FILES;
use horch_core::workflows::catalog::WorkflowCatalog;

use super::repo_roster;

fn bundled_text(path: &str) -> String {
    let (_, bytes) = BUNDLED_SKILL_FILES
        .iter()
        .find(|(p, _)| *p == path)
        .unwrap_or_else(|| panic!("{path} is not bundled"));
    String::from_utf8(bytes.to_vec()).unwrap()
}

const NON_BOOK_SOURCES: [&str; 3] = ["apple-hig-guide", "dev-docs-style", "finish-gate-review"];

fn bundled_skill_ids() -> BTreeSet<&'static str> {
    BUNDLED_SKILL_FILES
        .iter()
        .filter_map(|(path, _)| path.split_once('/').map(|(id, _)| id))
        .collect()
}

fn is_book(id: &str) -> bool {
    id.starts_with("book-")
}

fn bundled_guidance() -> impl Iterator<Item = (&'static str, &'static str)> {
    BUNDLED_SKILL_FILES.iter().filter_map(|&(path, bytes)| {
        let (_, rel) = path.split_once('/')?;
        let prose = path.ends_with(".md") || path.ends_with(".txt");
        let text = std::str::from_utf8(bytes).ok()?;
        (prose && !is_graph_path(rel)).then_some((path, text))
    })
}

#[test]
fn fu_c02_book_and_workflow_skills_carry_their_prefix() {
    let ids = bundled_skill_ids();
    let books: Vec<&str> = ids.iter().copied().filter(|id| is_book(id)).collect();
    assert_eq!(books.len() + NON_BOOK_SOURCES.len(), 36, "{books:?}");
    for id in NON_BOOK_SOURCES {
        assert!(ids.contains(id), "{id}");
    }
    assert!(ids.contains("book-tiny-habits"));
    assert!(!ids.contains("improve-retention"));
    let workflows = WorkflowCatalog::bundled().ids();
    let guided: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|id| workflows.iter().any(|workflow| workflow == id))
        .collect();
    let prefixed: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|id| id.starts_with("wf-"))
        .collect();
    assert_eq!(guided.len(), 11, "{guided:?}");
    assert_eq!(guided, prefixed);
}

#[test]
fn fu_c03_a_book_skill_is_only_an_informational_available_skill() {
    let roster = repo_roster();
    for name in roster.names() {
        let t = roster.get(name).unwrap();
        let eager: Vec<&String> = t
            .skills
            .iter()
            .chain(t.skills_when.values().flatten())
            .filter(|id| is_book(id))
            .collect();
        assert!(eager.is_empty(), "{name} loads {eager:?} eagerly");
        for id in t.available_skills.iter().filter(|id| is_book(id)) {
            let class = t
                .skill_links
                .get(id)
                .map(|spec| serde_json::to_value(spec.class).unwrap());
            assert_eq!(
                class,
                Some(serde_json::json!("informational")),
                "{name}: {id}"
            );
        }
    }
}

fn opening(text: &str) -> String {
    let body = text
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, body)| body);
    let top = body.split("\n## ").next().unwrap_or_default();
    top.split_whitespace().collect::<Vec<_>>().join(" ")
}

const PRECEDENCE: [&str; 4] = [
    "`code-standard` and the project's own rules win when this book says something else.",
    "`code-standard` and the project's own rules win when this skill says something else.",
    "Our own skills and the project's rules win when this book says something else.",
    "Our own skills and the project's rules win when this skill says something else.",
];

const MEMORY_WORDS: [&str; 5] = [
    "fleet memory",
    "fleet-memory",
    "memory seed",
    "seed id",
    "seed-id",
];

#[test]
fn fu_c04_every_book_states_precedence_at_the_top_and_names_no_fleet_memory() {
    let books: Vec<&str> = bundled_skill_ids()
        .into_iter()
        .filter(|id| is_book(id))
        .collect();
    assert!(!books.is_empty());
    for id in &books {
        let top = opening(&bundled_text(&format!("{id}/SKILL.md")));
        assert!(
            PRECEDENCE.iter().any(|s| top.contains(s)),
            "{id}/SKILL.md has no precedence sentence before its first ## heading"
        );
    }
    for (path, text) in bundled_guidance().filter(|(path, _)| is_book(path)) {
        let lower = text.to_lowercase();
        let named: Vec<&str> = MEMORY_WORDS
            .into_iter()
            .filter(|w| lower.contains(w))
            .collect();
        assert!(named.is_empty(), "{path} names {named:?}");
    }
}

fn shop_links(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut found: Vec<String> = lower
        .split(|c: char| c.is_whitespace() || "()<>[]\"'`".contains(c))
        .filter(|token| token.contains("://") || token.starts_with("amzn.to"))
        .filter(|url| is_shop_link(url))
        .map(str::to_owned)
        .collect();
    if lower.contains("wondelai00-20") && !found.iter().any(|l| l.contains("wondelai00-20")) {
        found.push("wondelai00-20".into());
    }
    found
}

fn is_shop_link(url: &str) -> bool {
    let product = url.contains("amazon.") && (url.contains("/dp/") || url.contains("/gp/product/"));
    [
        "tag=",
        "amzn.to",
        "affiliate",
        "aff_id=",
        "?ref=",
        "&ref=",
        "referral",
    ]
    .iter()
    .any(|mark| url.contains(mark))
        || (product && url.contains('?'))
}

#[test]
fn fu_c05_shop_link_finder_catches_affiliate_and_referral_links() {
    for planted in [
        "Buy it at https://www.amazon.com/dp/0132350882?tag=wondelai00-20 today.",
        "See (https://amzn.to/3xYz) for the book.",
        "Our code wondelai00-20 gives a discount.",
        "Order from https://shop.example.com/book?ref=skills now.",
        "https://example.org/books?id=4&affiliate=99",
    ] {
        assert_eq!(shop_links(planted).len(), 1, "{planted}");
    }
    for clean in [
        "https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/data-modeling-foundations.html",
        "The book is Clean Code by Robert C. Martin.",
        "Run git tag --list and git log --format=%H.",
    ] {
        assert!(shop_links(clean).is_empty(), "{clean}");
    }
}

#[test]
fn fu_c05_no_bundled_skill_file_carries_a_shop_or_affiliate_link() {
    let found: Vec<(&str, Vec<String>)> = BUNDLED_SKILL_FILES
        .iter()
        .filter_map(|&(path, bytes)| {
            let links = shop_links(std::str::from_utf8(bytes).ok()?);
            (!links.is_empty()).then_some((path, links))
        })
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}

const EXCLUDED_SKILLS: [&str; 3] = ["product-analytics", "dev-community", "production-audit"];

const AGENCY_BUSINESS_PREFIXES: [&str; 6] = [
    "marketing-",
    "sales-",
    "paid-media-",
    "finance-",
    "support-",
    "healthcare-",
];

fn is_sre_name(name: &str) -> bool {
    name.split('-').any(|part| part == "sre") || name.contains("site-reliability")
}

#[test]
fn fu_d10_no_excluded_skill_or_teammate_was_added() {
    let ids = bundled_skill_ids();
    for id in EXCLUDED_SKILLS {
        assert!(!ids.contains(id), "{id} is excluded");
    }
    let roster = repo_roster();
    let names: Vec<&str> = roster
        .names()
        .into_iter()
        .chain(ids.iter().copied())
        .collect();
    for name in names {
        assert!(!is_sre_name(name), "{name} is an excluded SRE teammate");
        assert!(
            !AGENCY_BUSINESS_PREFIXES.iter().any(|p| name.starts_with(p)),
            "{name} is an excluded agency business persona"
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Contradiction {
    ExplainingComment,
    LineCountRule,
    CoverageOrAssertRule,
    BoyScoutEdit,
}

const CONTRADICTION_PHRASES: &[(Contradiction, &str)] = &[
    (Contradiction::ExplainingComment, "comment that says why"),
    (Contradiction::ExplainingComment, "code comment says why"),
    (Contradiction::ExplainingComment, "a todo comment"),
    (Contradiction::ExplainingComment, "<!-- todo("),
    (
        Contradiction::ExplainingComment,
        "comment block at the top of",
    ),
    (
        Contradiction::ExplainingComment,
        "comments should be present where",
    ),
    (Contradiction::ExplainingComment, "leave with todo"),
    (Contradiction::ExplainingComment, "code comments include"),
    (Contradiction::LineCountRule, ">500 lines"),
    (Contradiction::LineCountRule, "functions of 4 to 6 lines"),
    (Contradiction::LineCountRule, "extract till you drop"),
    (Contradiction::CoverageOrAssertRule, "coverage target of"),
    (Contradiction::CoverageOrAssertRule, "minimum coverage of"),
    (Contradiction::CoverageOrAssertRule, "one assert per test"),
    (Contradiction::CoverageOrAssertRule, "1 assert per test"),
    (
        Contradiction::CoverageOrAssertRule,
        "one assertion per test",
    ),
    (Contradiction::CoverageOrAssertRule, "1 assertion per test"),
    (
        Contradiction::CoverageOrAssertRule,
        "single assertion per test",
    ),
    (Contradiction::BoyScoutEdit, "cleaner than you found it"),
    (Contradiction::BoyScoutEdit, "boy scout rule"),
    (Contradiction::BoyScoutEdit, "boy-scout rule"),
];

const SAMPLE_LABELS: [&str; 4] = ["good", "bad", "testable", "hard to test"];

const SET_OFF_LABELS: [&str; 20] = [
    "wrong",
    "right",
    "correct",
    "incorrect",
    "best",
    "better",
    "ok",
    "safe",
    "broken",
    "fix",
    "avoid",
    "preferred",
    "deprecated",
    "dangerous",
    "secure",
    "never",
    "before",
    "after",
    "anti-pattern",
    "do not",
];

const SHOUTED_LABELS: [&str; 3] = ["old", "new", "pattern"];

const SIGN_LABELS: [char; 3] = ['❌', '✅', '⚠'];

fn contradictions(text: &str) -> Vec<(Contradiction, String)> {
    let flat = text
        .to_lowercase()
        .replace(['`', '*'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut found: Vec<(Contradiction, String)> = CONTRADICTION_PHRASES
        .iter()
        .filter(|(_, phrase)| flat.contains(phrase))
        .map(|&(class, phrase)| (class, phrase.to_owned()))
        .collect();
    found.extend(
        labelled_sample_lines(text).map(|line| (Contradiction::ExplainingComment, line.to_owned())),
    );
    found
}

fn labelled_sample_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut fence: Option<&str> = None;
    text.lines().filter(move |line| {
        let line = line.trim();
        if let Some(language) = line.strip_prefix("```") {
            fence = fence.is_none().then_some(language);
            return false;
        }
        fence.is_some_and(|language| is_label_comment(line, language))
    })
}

fn is_label_comment(line: &str, language: &str) -> bool {
    let Some(rest) = comment_text(line, language) else {
        return false;
    };
    rest.starts_with(SIGN_LABELS)
        || (rest.starts_with(char::is_uppercase)
            && SAMPLE_LABELS
                .iter()
                .any(|label| after_word(rest, label).is_some()))
        || SET_OFF_LABELS
            .iter()
            .chain(&SHOUTED_LABELS)
            .any(|label| after_word(rest, label).is_some_and(|tail| is_set_off(rest, label, tail)))
}

fn comment_text<'a>(line: &'a str, language: &str) -> Option<&'a str> {
    if matches!(language, "" | "markdown" | "md") && line.starts_with("##") {
        return None;
    }
    ["//", "/*", "<!--", "#", "-- "]
        .iter()
        .find_map(|marker| line.strip_prefix(marker))
        .map(|rest| rest.trim_start_matches(['/', '!', '#', '*', ' ', '\t']))
}

fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    let tail = &text[word.len()..];
    (head.eq_ignore_ascii_case(word) && !tail.starts_with(char::is_alphanumeric)).then_some(tail)
}

fn is_set_off(text: &str, label: &str, tail: &str) -> bool {
    let shouted = !text[..label.len()].contains(char::is_lowercase);
    let tail = tail.trim_start();
    shouted
        || (SET_OFF_LABELS.contains(&label)
            && (tail.is_empty()
                || tail == "."
                || tail.starts_with([':', '—', '–', '(', ','])
                || tail.starts_with("- ")))
}

fn classes(text: &str) -> BTreeSet<Contradiction> {
    contradictions(text)
        .into_iter()
        .map(|(class, _)| class)
        .collect()
}

#[test]
fn fu_f05_the_contradiction_check_fails_each_planted_class() {
    let planted = [
        (Contradiction::ExplainingComment, "If you catch and continue, the code comment says why."),
        (Contradiction::ExplainingComment, "Mark the slot with a `TODO` comment in the code."),
        (Contradiction::ExplainingComment, "Write <!-- TODO(image): hero --> in the page."),
        (Contradiction::ExplainingComment, "Capture your design in a comment block at the top of\nthe root script."),
        (Contradiction::ExplainingComment, "Code comments and documentation comments should be present where the logic is not clear."),
        (Contradiction::ExplainingComment, "```ts\n// Testable\nfunction run() {}\n```"),
        (Contradiction::ExplainingComment, "```gdscript\n# GOOD: typed\nvar hp: int\n```"),
        (Contradiction::ExplainingComment, "```swift\n// WRONG - not Sendable\n```"),
        (Contradiction::ExplainingComment, "```swift\n// ✅ Correct\n```"),
        (Contradiction::ExplainingComment, "```swift\n/// Best: use a proxy\n```"),
        (Contradiction::ExplainingComment, "```cpp\n// Before\n```"),
        (Contradiction::ExplainingComment, "```text\n# after: the row moves\n```"),
        (Contradiction::LineCountRule, "Find oversized files (>500 lines)."),
        (Contradiction::LineCountRule, "Write functions of 4 to 6 lines."),
        (Contradiction::LineCountRule, "Extract till you drop."),
        (Contradiction::CoverageOrAssertRule, "Keep a coverage target of 80%."),
        (Contradiction::CoverageOrAssertRule, "Each test has one assert per test."),
        (Contradiction::CoverageOrAssertRule, "Use a single assertion per test."),
        (Contradiction::BoyScoutEdit, "Always leave the file cleaner than you found it."),
        (Contradiction::BoyScoutEdit, "Follow the Boy Scout rule."),
    ];
    for (class, text) in planted {
        assert_eq!(classes(text), BTreeSet::from([class]), "{text}");
    }
}

#[test]
fn fu_f05_the_contradiction_check_passes_legitimate_comment_text() {
    for clean in [
        "Every `unsafe` block carries a `// SAFETY:` comment that states the invariant.",
        "Use `comment-pruning` to delete comments that restate the code.",
        "A comment that explains why the project's own function exists is a deletion candidate.",
        "Reply to the review comment on the pull request and the issue comment.",
        "In YAML a comment starts with `#` and runs to the end of the line.",
        "```rust\n// SAFETY: the pointer is valid for len bytes\nlet s = unsafe { slice(p, len) };\n```",
        "```markdown\n# Goodbye notes\n```",
        "```markdown\n## After\n```",
        "```gdscript\n## good backup out.\n```",
        "```swift\n// Before iOS 17 the macro is not available\n```",
        "```bash\nbuild \\\n  --no-code-signing\n```",
        "A project can have 81% code coverage but only 16% mutation score.",
    ] {
        assert!(classes(clean).is_empty(), "{clean}");
    }
}

#[test]
fn fu_f05_no_bundled_skill_contradicts_code_standard() {
    let found: Vec<(&str, Vec<(Contradiction, String)>)> = bundled_guidance()
        .map(|(path, text)| (path, contradictions(text)))
        .filter(|(_, hits)| !hits.is_empty())
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}
