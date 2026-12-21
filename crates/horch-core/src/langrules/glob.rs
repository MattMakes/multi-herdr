const MAX_EXPANSIONS: usize = 64;

pub fn matches(pattern: &str, path: &str) -> bool {
    let Ok(expanded) = expand_braces(pattern) else {
        return false;
    };
    let path: Vec<&str> = path.split('/').collect();
    expanded.iter().any(|one| {
        let segments: Vec<&str> = one.split('/').collect();
        segments_match(&segments, &path)
    })
}

pub fn pattern_problem(pattern: &str) -> Option<String> {
    if !pattern.starts_with("**/") {
        return Some(format!(
            "pattern '{pattern}' does not start with '**/'; write '**/{pattern}'"
        ));
    }
    if pattern.contains('[') {
        return Some(format!(
            "pattern '{pattern}' uses '[', which rule format 1 does not support"
        ));
    }
    expand_braces(pattern)
        .err()
        .map(|why| format!("pattern '{pattern}' {why}"))
}

fn expand_braces(pattern: &str) -> Result<Vec<String>, String> {
    let Some(open) = pattern.find('{') else {
        if pattern.contains('}') {
            return Err("has a '}' with no '{'".to_string());
        }
        return Ok(vec![pattern.to_string()]);
    };
    let close = matching_brace(pattern, open).ok_or("has a '{' with no '}'")?;
    let (head, tail) = (&pattern[..open], &pattern[close + 1..]);
    let mut out = Vec::new();
    for choice in top_level_choices(&pattern[open + 1..close]) {
        for rest in expand_braces(&format!("{head}{choice}{tail}"))? {
            out.push(rest);
            if out.len() > MAX_EXPANSIONS {
                return Err(format!("expands to more than {MAX_EXPANSIONS} patterns"));
            }
        }
    }
    Ok(out)
}

fn matching_brace(pattern: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in pattern.char_indices().skip_while(|(at, _)| *at < open) {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

fn top_level_choices(inner: &str) -> Vec<&str> {
    let mut choices = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (at, c) in inner.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                choices.push(&inner[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    choices.push(&inner[start..]);
    choices
}

fn segments_match(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| segments_match(rest, &path[skip..])),
        Some((first, rest)) => match path.split_first() {
            Some((name, path_rest)) => {
                let pattern: Vec<char> = first.chars().collect();
                let name: Vec<char> = name.chars().collect();
                segment_matches(&pattern, &name) && segments_match(rest, path_rest)
            }
            None => false,
        },
    }
}

fn segment_matches(pattern: &[char], name: &[char]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some(('*', rest)) => (0..=name.len()).any(|skip| segment_matches(rest, &name[skip..])),
        Some(('?', rest)) => !name.is_empty() && segment_matches(rest, &name[1..]),
        Some((c, rest)) => name.first() == Some(c) && segment_matches(rest, &name[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches_the_table_of_claude_patterns() {
        let table = [
            ("**/*.rs", "a.rs", true),
            ("**/*.rs", "src/a.rs", true),
            ("**/*.rs", ".worktrees/w/src/a.rs", true),
            ("**/*.rs", "a.rsx", false),
            ("**/*.rs", "src/a.rs/b.txt", false),
            ("**/*.{ts,mts}", "web/a.ts", true),
            ("**/*.{ts,mts}", "web/a.mts", true),
            ("**/*.{ts,mts}", "web/a.cts", false),
            ("**/crates/horch/**/*.rs", "crates/horch/src/main.rs", true),
            ("**/crates/horch/**/*.rs", "crates/horch/main.rs", true),
            (
                "**/crates/horch/**/*.rs",
                ".worktrees/w/crates/horch/src/cmd/a.rs",
                true,
            ),
            (
                "**/crates/horch/**/*.rs",
                "crates/horch-core/src/a.rs",
                false,
            ),
            ("**/a?.py", "pkg/ab.py", true),
            ("**/a?.py", "pkg/a.py", false),
            ("**/a?.py", "pkg/abc.py", false),
            ("**/*.py", "pkg/sub/x.py", true),
            ("**/src/*.rs", "src/sub/a.rs", false),
            ("**/.github/**/*.yml", ".github/workflows/ci.yml", true),
        ];
        for (pattern, path, expected) in table {
            assert_eq!(matches(pattern, path), expected, "{pattern} against {path}");
        }
    }

    #[test]
    fn a_pattern_that_does_not_start_with_two_stars_is_a_problem() {
        let problem = pattern_problem("src/**/*.rs").expect("an anchored pattern is a problem");
        assert!(problem.contains("**/"), "{problem}");
        assert_eq!(pattern_problem("**/*.rs"), None);
        assert!(pattern_problem("**/[ab].rs").is_some());
        assert!(pattern_problem("**/*.{rs").is_some());
        let wide = format!("**/{}", "{a,b}".repeat(7));
        assert!(pattern_problem(&wide).is_some(), "128 expansions");
        let fits = format!("**/{}", "{a,b}".repeat(6));
        assert_eq!(pattern_problem(&fits), None, "64 expansions");
    }
}
