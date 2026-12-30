use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

const PENDING: &[&str] = &[];

const AMBIENT: &[&str] = &[
    "std::env::var",
    "env::var_os",
    "set_var",
    "remove_var",
    "std::env::current_dir",
    "std::env::temp_dir",
];

fn crate_src(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(name)
        .join("src")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn code_lines(path: &Path) -> Vec<(usize, String)> {
    if test_only_file(path) {
        return Vec::new();
    }
    product_lines(&std::fs::read_to_string(path).unwrap())
}

fn test_only_file(path: &Path) -> bool {
    let module = if path.ends_with("mod.rs") {
        path.parent().unwrap().to_path_buf()
    } else {
        path.with_extension("")
    };
    let dir = module.parent().unwrap();
    let declaration = format!("mod {};", module.file_name().unwrap().to_string_lossy());
    let declares = |line: &str| {
        let line = line.trim();
        after_visibility(line).unwrap_or(line) == declaration
    };
    let mut declaring = [
        dir.join("mod.rs"),
        dir.join("lib.rs"),
        dir.join("main.rs"),
        dir.with_extension("rs"),
    ]
    .into_iter()
    .filter_map(|parent| Some((std::fs::read_to_string(&parent).ok()?, parent)))
    .filter(|(text, _)| text.lines().any(declares))
    .peekable();
    declaring.peek().is_some()
        && declaring.all(|(text, parent)| {
            !product_lines(&text).iter().any(|(_, line)| declares(line)) || test_only_file(&parent)
        })
}

fn product_lines(text: &str) -> Vec<(usize, String)> {
    let test_only = test_only_lines(&code_only(text));
    text.lines()
        .enumerate()
        .filter(|(i, line)| {
            !line.trim_start().starts_with("//") && !test_only.iter().any(|span| span.contains(i))
        })
        .map(|(i, line)| (i + 1, line.to_string()))
        .collect()
}

fn test_only_lines(code: &str) -> Vec<RangeInclusive<usize>> {
    const OPENING: &str = "#[cfg(";
    let line_of = |at: usize| code[..at].matches('\n').count();
    code.match_indices(OPENING)
        .filter_map(|(at, _)| {
            let item = at + 1 + group_len(&code[at + 1..]);
            let predicate = code[at + OPENING.len()..item].strip_suffix(")]")?;
            needs_test(predicate).then(|| line_of(at)..=line_of(item + item_len(&code[item..]) - 1))
        })
        .collect()
}

fn needs_test(predicate: &str) -> bool {
    let predicate = predicate.trim();
    let Some(all) = predicate
        .strip_prefix("all(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return predicate == "test";
    };
    let mut depth = 0;
    all.split(move |c| {
        depth += nesting(c);
        c == ',' && depth == 0
    })
    .any(needs_test)
}

fn nesting(c: char) -> i32 {
    match c {
        '(' | '[' | '{' => 1,
        ')' | ']' | '}' => -1,
        _ => 0,
    }
}

fn group_len(code: &str) -> usize {
    let mut depth = 0;
    for (i, c) in code.char_indices() {
        depth += nesting(c);
        if depth == 0 {
            return i + 1;
        }
    }
    code.len()
}

fn item_len(code: &str) -> usize {
    let list_entry = !declares(code);
    let mut depth = 0;
    let mut written = 0;
    for (i, c) in code.char_indices() {
        if depth == 0 && nesting(c) < 0 {
            return written;
        }
        depth += nesting(c);
        let ends = depth == 0
            && match c {
                ';' => true,
                ',' => list_entry,
                '}' => first_word(&code[i + 1..]) != "else",
                _ => false,
            };
        if ends {
            return i + 1;
        }
        if !c.is_whitespace() {
            written = i + c.len_utf8();
        }
    }
    code.len()
}

fn declares(item: &str) -> bool {
    const KEYWORDS: [&str; 15] = [
        "async", "const", "enum", "extern", "fn", "impl", "let", "mod", "static", "struct",
        "trait", "type", "union", "unsafe", "use",
    ];
    let mut rest = item.trim_start();
    while rest.starts_with("#[") {
        rest = rest[1 + group_len(&rest[1..])..].trim_start();
    }
    KEYWORDS.contains(&first_word(after_visibility(rest).unwrap_or(rest)))
}

fn first_word(code: &str) -> &str {
    code.trim_start()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
        .unwrap_or_default()
}

fn after_visibility(code: &str) -> Option<&str> {
    code.strip_prefix("pub ").or_else(|| {
        code.strip_prefix("pub(")
            .and_then(|rest| rest.split_once(") ").map(|(_, rest)| rest))
    })
}

fn code_only(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut code = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let skipped = literal_or_comment_len(&chars[i..]);
        if skipped == 0 {
            code.push(chars[i]);
            i += 1;
            continue;
        }
        let blanks = chars[i..i + skipped]
            .iter()
            .map(|&c| if c == '\n' { '\n' } else { ' ' });
        code.extend(blanks);
        i += skipped;
    }
    code
}

fn literal_or_comment_len(rest: &[char]) -> usize {
    match rest {
        ['/', '/', ..] => rest.iter().position(|&c| c == '\n').unwrap_or(rest.len()),
        ['/', '*', ..] => block_comment_len(rest),
        ['r', '"' | '#', ..] => raw_string_len(rest),
        ['"', ..] | ['\'', '\\', ..] => quoted_len(rest),
        ['\'', _, '\'', ..] => 3,
        _ => 0,
    }
}

fn block_comment_len(rest: &[char]) -> usize {
    let mut depth = 0;
    let mut i = 0;
    while i < rest.len() {
        let step = match rest[i..] {
            ['/', '*', ..] => 1,
            ['*', '/', ..] => -1,
            _ => 0,
        };
        depth += step;
        i += if step == 0 { 1 } else { 2 };
        if depth == 0 {
            return i;
        }
    }
    rest.len()
}

fn raw_string_len(rest: &[char]) -> usize {
    let hashes = rest[1..].iter().take_while(|&&c| c == '#').count();
    if rest.get(1 + hashes) != Some(&'"') {
        return 0;
    }
    let closes = |i: &usize| {
        rest[*i] == '"' && rest[i + 1..].iter().take_while(|&&c| c == '#').count() >= hashes
    };
    (2 + hashes..rest.len())
        .find(closes)
        .map_or(rest.len(), |i| i + 1 + hashes)
}

fn quoted_len(rest: &[char]) -> usize {
    let mut i = 1;
    while i < rest.len() && rest[i] != rest[0] {
        i += if rest[i] == '\\' { 2 } else { 1 };
    }
    (i + 1).min(rest.len())
}

fn relative(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

struct AmbientRead {
    file: String,
    line: String,
    shown: String,
}

fn ambient_reads(crate_name: &str) -> Vec<AmbientRead> {
    let root = crate_src(crate_name);
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    assert!(files.len() > 20, "scanned only {} files", files.len());
    let mut reads = Vec::new();
    for path in &files {
        let file = relative(path, &root);
        for (n, line) in code_lines(path) {
            if let Some(needle) = AMBIENT.iter().find(|a| line.contains(*a)) {
                reads.push(AmbientRead {
                    file: file.clone(),
                    shown: format!("{file}:{n}: {needle}: {}", line.trim()),
                    line,
                });
            }
        }
    }
    reads
}

const CLI_TEST_HOOKS: &[(&str, &str)] = &[
    ("cmd/mail.rs", "\"HORCH_TEST_MAIL_REDELIVERY_MS\""),
    ("cmd/mail.rs", "std::env::var(name)"),
    ("cmd/messaging.rs", "\"HORCH_TEST_PANE_LIST_MS\""),
];

#[test]
fn arc_05_no_ambient_env_in_the_cli() {
    let (hooks, found): (Vec<_>, Vec<_>) = ambient_reads("horch").into_iter().partition(|read| {
        CLI_TEST_HOOKS
            .iter()
            .any(|(file, text)| read.file == *file && read.line.contains(text))
    });
    let found: Vec<&str> = found.iter().map(|read| read.shown.as_str()).collect();
    assert!(
        found.is_empty(),
        "read these in RuntimeContext::from_env, and take them from the context:\n{}",
        found.join("\n")
    );
    for (file, text) in CLI_TEST_HOOKS {
        assert!(
            hooks
                .iter()
                .any(|read| read.file == *file && read.line.contains(text)),
            "CLI_TEST_HOOKS entry {file} {text} matches nothing any more; remove it"
        );
    }
}

#[test]
fn arc_05_no_ambient_env_in_core() {
    let mut found = Vec::new();
    let mut pending_used = Vec::new();
    for read in ambient_reads("horch-core") {
        if read.file.starts_with("runtime/") {
            continue;
        }
        if PENDING.contains(&read.file.as_str()) {
            pending_used.push(read.file);
            continue;
        }
        found.push(read.shown);
    }
    assert!(
        found.is_empty(),
        "ambient environment access outside runtime/:\n{}",
        found.join("\n")
    );
    for entry in PENDING {
        assert!(
            pending_used.iter().any(|p| p == entry),
            "PENDING entry {entry} reads no environment any more; remove it"
        );
    }
}

#[test]
fn arc_06_env_mutation_sites_reduced() {
    let mut count = 0;
    let mut sites = Vec::new();
    for name in ["horch-core", "horch"] {
        let root = crate_src(name);
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        for path in &files {
            for (n, line) in code_lines(path) {
                if line.contains("set_var(") || line.contains("remove_var(") {
                    count += 1;
                    sites.push(format!("{name}/{}:{n}", relative(path, &root)));
                }
            }
        }
    }
    println!("environment mutation sites outside tests: {count} {sites:?}");
    assert!(count < 44, "{count} sites: {sites:?}");
    assert_eq!(count, 0, "no process environment mutation left: {sites:?}");
}

#[test]
fn arc_05_scan_skips_tests_and_comments() {
    let tmp = std::env::temp_dir().join(format!("arch-scan-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let file = tmp.join("x.rs");
    std::fs::write(
        &file,
        "// std::env::var in a comment\nfn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { std::env::set_var(\"A\", \"1\"); }\n}\n",
    )
    .unwrap();
    let lines = code_lines(&file);
    std::fs::remove_dir_all(&tmp).unwrap();
    assert_eq!(lines, vec![(2, "fn a() {}".to_string())]);
}

#[test]
fn arc_05_scan_skips_a_test_module_in_its_own_file() {
    let src = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let path = src.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    };
    write(
        "lib.rs",
        "#[cfg(test)]\npub(crate) mod kit;\npub mod product;\n",
    );
    let product = write("product/mod.rs", "#[cfg(all(test, unix))]\nmod checks;\n");
    let kit = write("kit.rs", "fn seam() {}\n");
    let checks = write("product/checks.rs", "mod nested;\nfn seam() {}\n");
    let nested = write("product/checks/nested/mod.rs", "fn seam() {}\n");

    assert_eq!(code_lines(&product), []);
    assert_eq!(code_lines(&src.path().join("lib.rs")).len(), 1);
    for file in [kit, checks, nested] {
        assert_eq!(code_lines(&file), [], "{}", file.display());
    }
}

fn product_text(source: &str) -> Vec<String> {
    product_lines(source)
        .into_iter()
        .map(|(_, line)| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

#[test]
fn arc_05_scan_pairs_every_bracket_of_the_real_sources() {
    let mut files = Vec::new();
    for name in ["horch-core", "horch", "horch-marketplace", "horch-e2e"] {
        rust_files(&crate_src(name), &mut files);
    }
    assert!(files.len() > 200, "scanned only {} files", files.len());
    for path in &files {
        let mut open = Vec::new();
        for c in code_only(&std::fs::read_to_string(path).unwrap()).chars() {
            match c {
                '(' => open.push(')'),
                '[' => open.push(']'),
                '{' => open.push('}'),
                ')' | ']' | '}' => assert_eq!(open.pop(), Some(c), "{}", path.display()),
                _ => {}
            }
        }
        assert!(open.is_empty(), "{}: {open:?} stay open", path.display());
    }
}

#[test]
fn arc_05_scan_skips_each_form_of_a_test_module() {
    for predicate in [
        "test",
        "all(test, unix)",
        "all(unix, test)",
        "all(not(windows), test)",
        "all(unix, all(test, debug_assertions))",
        "all(\n    test,\n    unix,\n)",
    ] {
        let source = format!(
            "fn a() {{}}\n#[cfg({predicate})]\nmod tests {{\n    fn b() {{}}\n}}\nfn c() {{}}\n"
        );
        assert_eq!(
            product_text(&source),
            ["fn a() {}", "fn c() {}"],
            "{predicate}"
        );
    }
}

#[test]
fn arc_05_scan_keeps_code_that_is_also_product_code() {
    for predicate in [
        "any(test, debug_assertions)",
        "any(windows, test)",
        "not(test)",
        "all(unix, not(test))",
        "all(unix, any(test, windows))",
        "feature = \"test\"",
    ] {
        let source = format!("#[cfg({predicate})]\nmod m {{\n    fn b() {{}}\n}}\n");
        let lines = product_text(&source);
        assert!(lines.contains(&"fn b() {}".to_string()), "{predicate}");
    }
}

#[test]
fn arc_05_scan_skips_only_the_item_under_cfg_test() {
    for item in [
        "mod testkit;",
        "use std::fmt;",
        "const N: u32 = 1;",
        "pub(crate) fn seam<A, B>(a: A, b: B) -> [u8; 2] {\n    [0; 2]\n}",
        "fn seam<A>(a: A)\nwhere\n    A: Copy,\n{\n}",
        "#[derive(Debug, Clone)]\nstruct Seam {\n    a: u32,\n}",
        "impl<A, B> Seam for Pair<A, B> {}",
        "thread_local! {\n    static SEEN: u32 = 0;\n}",
        "Fixed(PaneHost),",
        "Fixed {\n    host: PaneHost,\n},",
        "visits: BTreeMap<String, u32>,",
        "Live::Fixed(host) => host.clone(),",
        "if fixed {\n    one();\n} else {\n    two();\n}",
        "count_locked(\n    conn,\n    2,\n);",
    ] {
        let source = format!("before();\n#[cfg(test)]\n{item}\nafter();\n");
        assert_eq!(product_text(&source), ["before();", "after();"], "{item}");
    }
    assert_eq!(
        product_text("{\n    #[cfg(test)]\n    count\n}\nafter();\n"),
        ["{", "}", "after();"],
        "a tail expression ends before the brace of its block"
    );
    assert_eq!(
        product_text("#[cfg(test)]\nfn seam() {}\nelsewhere();\n"),
        ["elsewhere();"],
        "a name that starts with else continues no if"
    );
}

#[test]
fn arc_05_scan_counts_no_bracket_of_a_literal_or_a_comment() {
    let body = [
        "let a = \"}\\\"}\";",
        "let b = ('}', '\\'', b'}');",
        "// }",
        "/* } /* } */ } */",
        "let c = r#\"\n}\n\"}\n\"#;",
        "let d = br\"}\";",
        "fn e<'a>(x: &'a str) {}",
    ]
    .join("\n");
    let source = format!("#[cfg(test)]\nmod tests {{\n{body}\n}}\nfn c() {{}}\n");
    assert_eq!(product_text(&source), ["fn c() {}"]);
    assert_eq!(
        product_text("let a = \"#[cfg(test)]\";\nfn c() {}\n"),
        ["let a = \"#[cfg(test)]\";", "fn c() {}"],
        "an attribute in a string starts no test item"
    );
}

const ALLOWED: &[(&str, &str)] = &[("horch-core/telemetry/readers.rs", "FreeUsageLimitError")];

fn error_text_match(line: &str) -> Option<&'static str> {
    const RECEIVERS: [&str; 5] = ["e", "err", "error", "why", "cause"];
    if line.contains(".to_string().contains(") {
        return Some(".to_string().contains(");
    }
    if line.contains("format!(\"{") && line.contains("\").contains(") {
        return Some("format!(\"{..}\").contains(");
    }
    if line.contains(".contains(\"error") {
        return Some(".contains(\"error");
    }
    for needle in [
        ".to_string() ==",
        ".to_string().starts_with(",
        ".to_string().ends_with(",
    ] {
        let mut rest = line;
        while let Some(at) = rest.find(needle) {
            let before = &rest[..at];
            let receiver = before
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .unwrap_or_default();
            if RECEIVERS.contains(&receiver) || before.ends_with(".root_cause()") {
                return Some(needle);
            }
            rest = &rest[at + 1..];
        }
    }
    None
}

fn chained(lines: Vec<(usize, String)>) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    for (n, line) in lines {
        let trimmed = line.trim_start();
        match out.last_mut() {
            Some((_, prev)) if trimmed.starts_with('.') => prev.push_str(trimmed),
            _ => out.push((n, line)),
        }
    }
    out
}

#[test]
fn arc_22_no_error_string_matching() {
    let mut found = Vec::new();
    let mut allowed_used = Vec::new();
    let mut scanned = 0;
    for name in ["horch-core", "horch"] {
        let root = crate_src(name);
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        scanned += files.len();
        for path in &files {
            let rel = format!("{name}/{}", relative(path, &root));
            for (n, line) in chained(code_lines(path)) {
                let Some(needle) = error_text_match(&line) else {
                    continue;
                };
                if let Some(entry) = ALLOWED
                    .iter()
                    .find(|(file, text)| *file == rel && line.contains(text))
                {
                    allowed_used.push(*entry);
                    continue;
                }
                found.push(format!("{rel}:{n}: {needle}: {}", line.trim()));
            }
        }
    }
    assert!(scanned > 40, "scanned only {scanned} files");
    assert!(
        found.is_empty(),
        "matching on error text outside tests:\n{}",
        found.join("\n")
    );
    for entry in ALLOWED {
        assert!(
            allowed_used.contains(entry),
            "ALLOWED entry {entry:?} matches nothing any more; remove it"
        );
    }
}

#[test]
fn arc_22_matcher_finds_error_text_checks() {
    for hit in [
        "if e.to_string().contains(\"not found\") {",
        "if format!(\"{e:#}\").contains(\"locked\") {",
        "if err.to_string() == \"boom\" {",
        "Err(why) if why.to_string() == \"x\" => {}",
        "if msg.contains(\"error: no such pane\") {",
    ] {
        assert!(error_text_match(hit).is_some(), "missed: {hit}");
    }
    for miss in [
        "if role.to_string() == wanted {",
        "reason: why.to_string(),",
        "if line.contains(\"not installed\") {",
    ] {
        assert_eq!(error_text_match(miss), None, "false hit: {miss}");
    }
    let split = chained(vec![
        (
            7,
            "let not_work_tree = error.root_cause().to_string()".to_string(),
        ),
        (
            8,
            "    .starts_with(\"git rev-parse --show-toplevel failed (128):\");".to_string(),
        ),
        (9, "if err.to_string()".to_string()),
        (10, "    .ends_with(\"(128)\") {".to_string()),
    ]);
    assert_eq!(split.len(), 2, "{split:?}");
    assert_eq!((split[0].0, split[1].0), (7, 9));
    for (_, hit) in &split {
        assert!(error_text_match(hit).is_some(), "missed: {hit}");
    }
    let miss = chained(vec![
        (1, "if name.to_string()".to_string()),
        (2, "    .starts_with(\"fleet/\") {".to_string()),
    ]);
    assert_eq!(error_text_match(&miss[0].1), None, "false hit: {miss:?}");
}

const HARNESS_MATCH_PENDING: &[&str] = &[];

fn harness_match(line: &str) -> bool {
    for prefix in ["HarnessKind::", "Agent::"] {
        for (i, _) in line.match_indices(prefix) {
            if line[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            let before = line[..i].trim_end();
            if before.ends_with("==") || before.ends_with("!=") {
                continue;
            }
            let rest = &line[i + prefix.len()..];
            if !rest.starts_with(|c: char| c.is_ascii_uppercase()) {
                continue;
            }
            let after = rest
                .trim_start_matches(|c: char| c.is_alphanumeric() || c == '_')
                .trim_start();
            if line.contains("matches!(")
                || after.starts_with("=>")
                || (after.starts_with('|') && !after.starts_with("||"))
            {
                return true;
            }
        }
    }
    false
}

#[test]
fn arc_10_harness_match_only_in_harness() {
    let mut found = Vec::new();
    let mut pending_used = Vec::new();
    for name in ["horch-core", "horch"] {
        let root = crate_src(name);
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        for path in &files {
            let rel = relative(path, &root);
            if name == "horch-core"
                && (rel.starts_with("harness/")
                    || rel == "roster/validation.rs"
                    || rel.starts_with("roster/validation/"))
            {
                continue;
            }
            for (n, line) in code_lines(path) {
                if !harness_match(&line) {
                    continue;
                }
                if name == "horch-core" && HARNESS_MATCH_PENDING.contains(&rel.as_str()) {
                    pending_used.push(rel.clone());
                    continue;
                }
                found.push(format!("{name}/{rel}:{n}: {}", line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "harness variant matches outside harness/:\n{}",
        found.join("\n")
    );
    for entry in HARNESS_MATCH_PENDING {
        assert!(
            pending_used.iter().any(|p| p == entry),
            "HARNESS_MATCH_PENDING entry {entry} matches no harness any more; remove it"
        );
    }
}

#[test]
fn arc_10_scan_tells_matches_from_comparisons() {
    assert!(harness_match("        Agent::Claude => 1,"));
    assert!(harness_match(
        "        HarnessKind::Pi | HarnessKind::Prime => 2,"
    ));
    assert!(harness_match("    matches!(kind, Agent::Codex)"));
    assert!(!harness_match("    if t.agent == Agent::None {"));
    assert!(!harness_match("        teammate.agent = Agent::Codex;"));
    assert!(!harness_match("    a == Agent::Pi || b"));
    assert!(!harness_match(
        "        None if t.agent == Agent::Codex => 1,"
    ));
    assert!(!harness_match("    SubAgent::Claude => 1,"));
}

#[test]
fn skl_05_core_skill_model_has_no_harness_flags() {
    const FORBIDDEN: [&str; 6] = [
        "HarnessKind",
        "Agent::",
        "--plugin-dir",
        "--skill",
        "OPENCODE_CONFIG_CONTENT",
        "CODEX_HOME",
    ];
    let root = crate_src("horch-core");
    let mut files = vec![root.join("skills.rs")];
    rust_files(&root.join("skills"), &mut files);
    assert!(files.len() >= 6, "scanned only {files:?}");
    let mut found = Vec::new();
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        for (n, line) in text.lines().enumerate() {
            for needle in FORBIDDEN {
                if line.contains(needle) {
                    found.push(format!("{}:{}: {needle}", relative(path, &root), n + 1));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "harness exposure in the core skill model:\n{}",
        found.join("\n")
    );
}

const REEXPORT_ALLOWED: &[(&str, &str)] = &[(
    "horch-core/skills/catalog.rs",
    "horch_marketplace as marketplace",
)];

const REMOVED_SHIM_FILES: [&str; 18] = [
    "agent.rs",
    "balance.rs",
    "balance_policy.rs",
    "codex.rs",
    "herdr.rs",
    "launch.rs",
    "layout.rs",
    "ledger.rs",
    "mailbox.rs",
    "message.rs",
    "opencode.rs",
    "paneshell.rs",
    "plugins.rs",
    "policy.rs",
    "prime.rs",
    "quota.rs",
    "teammates.rs",
    "tile.rs",
];

const REMOVED_SHIM_ITEMS: [&str; 17] = [
    "fn from_process(",
    "fn send_line(&self",
    "fn ensure_supported(",
    "fn configure(&self, teammate",
    "fn apply_env(",
    "fn briefing(&self",
    "fn resolve_all(",
    "fn mints_session_id(",
    "fn harvests_session_id(",
    "fn runs_a_daemon(",
    "fn uses_execpolicy(",
    "fn load_with(",
    "fn state_root()",
    "fn project_dir()",
    "pub fn command(",
    "pub fn command_with_skills(",
    "HarnessKind as Agent",
];

fn child_modules(lines: &[(usize, String)]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|(_, line)| {
            let t = line.trim();
            let rest = t.strip_prefix("pub ").unwrap_or(t);
            let rest = rest
                .strip_prefix("pub(crate) ")
                .or_else(|| rest.strip_prefix("pub(super) "))
                .unwrap_or(rest);
            let name = rest.strip_prefix("mod ")?.strip_suffix(';')?;
            Some(name.trim().to_string())
        })
        .collect()
}

fn reexport(line: &str) -> Option<&str> {
    after_visibility(line.trim_start())?.strip_prefix("use ")
}

#[test]
fn arc_25_no_shim_modules() {
    let core = crate_src("horch-core");
    for file in REMOVED_SHIM_FILES {
        assert!(!core.join(file).exists(), "horch-core/src/{file} is back");
    }

    let mut found = Vec::new();
    let mut allowed_used = Vec::new();
    let mut scanned = 0;
    for name in ["horch-core", "horch", "horch-marketplace", "horch-e2e"] {
        let root = crate_src(name);
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        scanned += files.len();
        for path in &files {
            let rel = format!("{name}/{}", relative(path, &root));
            let lines = code_lines(path);
            let children = child_modules(&lines);
            let code: Vec<&str> = lines
                .iter()
                .map(|(_, l)| l.trim())
                .filter(|l| !l.is_empty() && !l.starts_with("#!") && !l.starts_with("#["))
                .collect();
            if children.is_empty()
                && !code.is_empty()
                && code
                    .iter()
                    .all(|l| l.starts_with("use ") || reexport(l).is_some())
                && code.iter().any(|l| reexport(l).is_some())
            {
                found.push(format!("{rel}: the file only re-exports"));
            }
            for (n, line) in &lines {
                for item in REMOVED_SHIM_ITEMS {
                    if line.contains(item) {
                        found.push(format!("{rel}:{n}: removed shim item `{item}`"));
                    }
                }
                let Some(target) = reexport(line) else {
                    continue;
                };
                let first = target
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or_default();
                if children.iter().any(|c| c == first) || first == "self" {
                    continue;
                }
                if let Some(entry) = REEXPORT_ALLOWED
                    .iter()
                    .find(|(file, text)| *file == rel && line.contains(text))
                {
                    allowed_used.push(*entry);
                    continue;
                }
                found.push(format!(
                    "{rel}:{n}: re-export from outside the file's modules: {}",
                    line.trim()
                ));
            }
        }
    }
    assert!(scanned > 60, "scanned only {scanned} files");
    assert!(found.is_empty(), "shims left:\n{}", found.join("\n"));
    for entry in REEXPORT_ALLOWED {
        assert!(
            allowed_used.contains(entry),
            "REEXPORT_ALLOWED entry {entry:?} matches nothing any more; remove it"
        );
    }
}

#[test]
fn arc_25_scan_tells_shims_from_module_apis() {
    let lines = |src: &str| -> Vec<(usize, String)> {
        src.lines()
            .enumerate()
            .map(|(i, l)| (i + 1, l.to_string()))
            .collect()
    };
    assert_eq!(
        child_modules(&lines("pub mod a;\nmod b;\npub(crate) mod c;\nfn d() {}")),
        ["a", "b", "c"]
    );
    assert_eq!(reexport("pub use crate::x::*;"), Some("crate::x::*;"));
    assert_eq!(reexport("pub(crate) use a::B;"), Some("a::B;"));
    assert_eq!(reexport("use a::B;"), None);
    assert_eq!(reexport("pub fn used() {}"), None);
}

fn forbidden_lines(root: &Path, files: &[PathBuf], forbidden: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for path in files {
        for (n, line) in code_lines(path) {
            if let Some(needle) = forbidden.iter().find(|f| line.contains(*f)) {
                found.push(format!("{}:{n}: {needle}", relative(path, root)));
            }
        }
    }
    found
}

#[test]
fn arc_23_telemetry_never_routes() {
    let root = crate_src("horch-core");
    let mut files = Vec::new();
    rust_files(&root.join("telemetry"), &mut files);
    assert!(files.len() >= 4, "scanned only {files:?}");
    let found = forbidden_lines(
        &root,
        &files,
        &[
            "routing::balance",
            "routing::decision",
            "routing::eligible",
            "RoutingDecision",
            "decide(",
        ],
    );
    assert!(found.is_empty(), "telemetry routes:\n{}", found.join("\n"));
}

#[test]
fn arc_10_prompts_hold_no_execution_policy() {
    let root = crate_src("horch-core");
    let files = [root.join("prompts.rs")];
    let found = forbidden_lines(
        &root,
        &files,
        &["HarnessKind", "BalanceMode", "ExecutionStatus", "routing::"],
    );
    assert!(
        found.is_empty(),
        "execution policy in prompts:\n{}",
        found.join("\n")
    );
}

#[test]
fn ctx_07_compaction_pure_modules_do_no_io() {
    let root = crate_src("horch-core");
    let files = [
        root.join("compaction/window.rs"),
        root.join("compaction/policy.rs"),
    ];
    for file in &files {
        assert!(file.is_file(), "{} is missing", file.display());
    }
    let found = forbidden_lines(
        &root,
        &files,
        &[
            "std::fs",
            "std::process",
            "std::env",
            "Command",
            "herdr",
            "workspace::",
            "launch::",
        ],
    );
    assert!(
        found.is_empty(),
        "I/O in the pure compaction modules:\n{}",
        found.join("\n")
    );
}

#[test]
fn arc_88_children_are_scrubbed_in_one_place() {
    let needle = concat!("env_remove(\"ANTHROPIC", "_API_KEY\")");
    let mut found = Vec::new();
    for krate in [
        "horch-core",
        "horch",
        "horch-marketplace",
        "herdr-install",
        "herdr-docs-sync",
    ] {
        let root = crate_src(krate);
        if !root.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        files.retain(|f| {
            let rel = relative(f, &root);
            !(krate == "horch-core" && (rel.starts_with("runtime/") || rel == "harness/launch.rs"))
        });
        for line in forbidden_lines(&root, &files, &[needle]) {
            found.push(format!("{krate}/{line}"));
        }
    }
    assert!(
        found.is_empty(),
        "use runtime::process::scrub_child_env:\n{}",
        found.join("\n")
    );
}

const SKIPPED_TEXT_READERS: &[(&str, &str, &str)] = &[
    (
        "horch-core/roster/parser.rs",
        "Teammate",
        "parse_teammate reads YAML frontmatter and sets persona from the body of the file",
    ),
    (
        "horch-core/roster/parser.rs",
        "Base",
        "parse_base reads YAML frontmatter and sets body from the body of the file",
    ),
    (
        "horch-core/messaging/brief.rs",
        "Brief",
        "Brief::from_json reads resolved: Option<Teammate> without its persona; Brief::persona carries it, and load_roster puts it back",
    ),
];

fn names_word(line: &str, word: &str) -> bool {
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    line.match_indices(word).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + word.len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

fn type_name(line: &str) -> Option<String> {
    let rest = line.trim_start().trim_start_matches("pub(crate) ");
    let rest = rest.trim_start_matches("pub ");
    let rest = rest
        .strip_prefix("struct ")
        .or_else(|| rest.strip_prefix("enum "))?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

fn deserialized_bodies(lines: &[(usize, String)]) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let derive = &lines[i].1;
        i += 1;
        if !(derive.trim_start().starts_with("#[derive(") && names_word(derive, "Deserialize")) {
            continue;
        }
        while i < lines.len() && lines[i].1.trim_start().starts_with("#[") {
            i += 1;
        }
        let Some(name) = lines.get(i).and_then(|(_, l)| type_name(l)) else {
            continue;
        };
        let indent = lines[i].1.len() - lines[i].1.trim_start().len();
        let mut body = vec![lines[i].1.clone()];
        i += 1;
        while i < lines.len() && !lines[i - 1].1.trim_end().ends_with(';') {
            let line = &lines[i].1;
            body.push(line.clone());
            i += 1;
            if line.trim() == "}" && line.len() - line.trim_start().len() == indent {
                break;
            }
        }
        out.push((name, body));
    }
    out
}

fn skipped_text_reads(sources: &[(String, Vec<(usize, String)>)]) -> Vec<(String, String, usize)> {
    let mut carriers = vec!["Teammate".to_string(), "Base".to_string()];
    loop {
        let before = carriers.len();
        for (_, lines) in sources {
            for (name, body) in deserialized_bodies(lines) {
                let carries = body[1..]
                    .iter()
                    .any(|l| carriers.iter().any(|c| names_word(l, c)));
                if carries && !carriers.contains(&name) {
                    carriers.push(name);
                }
            }
        }
        if carriers.len() == before {
            break;
        }
    }
    let reads = [
        "from_str",
        "from_value",
        "from_slice",
        "from_reader",
        "deserialize(",
    ];
    let mut found = Vec::new();
    for (file, lines) in sources {
        for (k, (n, line)) in lines.iter().enumerate() {
            if !reads.iter().any(|r| line.contains(r)) {
                continue;
            }
            let opens = |l: &str| {
                let l = l.trim_end();
                l.ends_with([';', '}']) || (l.ends_with('{') && !names_word(l, "fn"))
            };
            let mut start = k;
            while start > 0 && k - start < 3 && !opens(&lines[start - 1].1) {
                start -= 1;
            }
            let statement: Vec<&str> = lines[start..=k].iter().map(|(_, l)| l.as_str()).collect();
            for carrier in &carriers {
                if statement.iter().any(|l| names_word(l, carrier)) {
                    found.push((file.clone(), carrier.clone(), *n));
                }
            }
        }
    }
    found
}

#[test]
fn mut_15_only_listed_code_reads_a_teammate_or_a_base_with_serde() {
    let mut sources = Vec::new();
    for krate in ["horch-core", "horch"] {
        let root = crate_src(krate);
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        for path in files {
            let file = format!("{krate}/{}", relative(&path, &root));
            sources.push((file, code_lines(&path)));
        }
    }
    assert!(sources.len() > 100, "scanned only {} files", sources.len());
    let found = skipped_text_reads(&sources);
    let unlisted: Vec<String> = found
        .iter()
        .filter(|(file, carrier, _)| {
            !SKIPPED_TEXT_READERS
                .iter()
                .any(|(f, c, _)| f == file && c == carrier)
        })
        .map(|(file, carrier, n)| format!("{file}:{n} reads {carrier}"))
        .collect();
    assert!(
        unlisted.is_empty(),
        "a Teammate or Base read with serde loses its #[serde(skip)] text; list it in \
         SKIPPED_TEXT_READERS with how it gets the text back:\n{}",
        unlisted.join("\n")
    );
    for (file, carrier, how) in SKIPPED_TEXT_READERS {
        assert!(
            found.iter().any(|(f, c, _)| f == file && c == carrier),
            "{file} no longer reads {carrier} ({how}); remove it from the list"
        );
    }
}

#[test]
fn mut_15_the_scan_follows_a_deserialized_type_that_holds_a_teammate() {
    let lines = |text: &str| -> Vec<(usize, String)> {
        text.lines()
            .enumerate()
            .map(|(i, l)| (i + 1, l.to_string()))
            .collect()
    };
    let sources = vec![
        (
            "a.rs".to_string(),
            lines(
                "#[derive(Debug, Deserialize)]\n#[serde(default)]\npub struct Outer {\n    inner: Vec<Inner>,\n}\n\
                 #[derive(Deserialize)]\nstruct Inner {\n    t: Option<Teammate>,\n}\n\
                 #[derive(Deserialize)]\nstruct Plain {\n    teammate: String,\n    base_dir: String,\n}\n",
            ),
        ),
        (
            "b.rs".to_string(),
            lines(
                "let o: Outer = serde_json::from_str(raw)?;\nlet p: Plain = serde_json::from_str(raw)?;\n\
                 let t =\n    serde_json::from_value::<Teammate>(v);\nlet b = Vec::<Base>::new();\n\
                 fn load(raw: &str) -> Option<Inner> {\n    serde_json::from_str(raw).ok()\n}\n\
                 if ok {\n    serde_json::from_str::<Plain>(raw)\n}\n",
            ),
        ),
    ];
    let found = skipped_text_reads(&sources);
    assert_eq!(
        found,
        vec![
            ("b.rs".to_string(), "Outer".to_string(), 1),
            ("b.rs".to_string(), "Teammate".to_string(), 4),
            ("b.rs".to_string(), "Inner".to_string(), 7),
        ]
    );
}

fn forbidden_env_lists(sources: &[(String, String)]) -> Vec<(String, Vec<String>)> {
    let mut lists = Vec::new();
    for (file, text) in sources {
        let mut rest = text.as_str();
        while let Some(at) = rest.find("const FORBIDDEN_ENV:") {
            let after = &rest[at..];
            let open = after.find("= [").map(|i| i + 3).unwrap_or(after.len());
            let close = after[open..].find(']').map_or(after.len(), |i| open + i);
            let names: Vec<String> = after[open..close]
                .split(',')
                .map(|n| n.trim().trim_matches('"').to_string())
                .filter(|n| !n.is_empty())
                .collect();
            lists.push((file.clone(), names));
            rest = &after[close..];
        }
    }
    lists
}

#[test]
fn mut_10_every_forbidden_env_list_names_the_same_keys() {
    let mut sources = Vec::new();
    for krate in [
        "horch-core",
        "horch",
        "horch-marketplace",
        "herdr-install",
        "herdr-docs-sync",
        "horch-e2e",
        "ui-prop-tester",
    ] {
        let root = crate_src(krate);
        let mut files = Vec::new();
        rust_files(&root, &mut files);
        for path in files {
            let text = code_lines(&path)
                .into_iter()
                .map(|(_, l)| l)
                .collect::<Vec<_>>()
                .join("\n");
            sources.push((format!("{krate}/{}", relative(&path, &root)), text));
        }
    }
    let lists = forbidden_env_lists(&sources);
    let (_, want) = lists
        .iter()
        .find(|(file, _)| file == "horch-core/harness/launch.rs")
        .expect("harness::launch::FORBIDDEN_ENV");
    assert!(want.iter().any(|n| n == "ANTHROPIC_API_KEY"), "{want:?}");
    let differ: Vec<String> = lists
        .iter()
        .filter(|(_, names)| names != want)
        .map(|(file, names)| format!("{file}: {names:?}"))
        .collect();
    assert!(
        differ.is_empty(),
        "each FORBIDDEN_ENV list must name {want:?} like harness::launch:\n{}",
        differ.join("\n")
    );
}

#[test]
fn mut_10_the_scan_reads_each_list() {
    let sources = vec![
        (
            "a.rs".to_string(),
            "pub const FORBIDDEN_ENV: [&str; 1] = [\"ANTHROPIC_API_KEY\"];\n".to_string(),
        ),
        (
            "b.rs".to_string(),
            "const FORBIDDEN_ENV: [&str; 2] = [\n    \"A\",\n    \"B\",\n];\nconst X: [&str; 0] = [];\nconst FORBIDDEN_ENV: [&str; 0] = [];\n"
                .to_string(),
        ),
    ];
    assert_eq!(
        forbidden_env_lists(&sources),
        vec![
            ("a.rs".to_string(), vec!["ANTHROPIC_API_KEY".to_string()]),
            ("b.rs".to_string(), vec!["A".to_string(), "B".to_string()]),
            ("b.rs".to_string(), vec![]),
        ]
    );
}
