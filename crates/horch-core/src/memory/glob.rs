pub(super) fn matches(glob: &str, path: &str) -> bool {
    let glob = normalize(glob);
    let path = normalize(path);
    let pattern: Vec<&str> = glob.split('/').collect();
    let segments: Vec<&str> = path.split('/').collect();
    match_segments(&pattern, &segments)
}

fn normalize(text: &str) -> String {
    let text = text.trim().replace('\\', "/");
    let mut rest = text.as_str();
    while let Some(stripped) = rest.strip_prefix("./") {
        rest = stripped;
    }
    rest.to_string()
}

fn match_segments(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skip| match_segments(rest, &path[skip..])),
        Some((first, rest)) => path.split_first().is_some_and(|(segment, tail)| {
            let glob: Vec<char> = first.chars().collect();
            let text: Vec<char> = segment.chars().collect();
            match_segment(&glob, &text) && match_segments(rest, tail)
        }),
    }
}

fn match_segment(glob: &[char], text: &[char]) -> bool {
    match glob.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => (0..=text.len()).any(|skip| match_segment(rest, &text[skip..])),
        Some((wanted, rest)) => text.split_first().is_some_and(|(got, tail)| {
            (*wanted == '?' || wanted == got) && match_segment(rest, tail)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn star_matches_within_one_segment_only() {
        assert!(matches("src/*.rs", "src/lib.rs"));
        assert!(matches("*", "README.md"));
        assert!(!matches("*.rs", "src/lib.rs"));
        assert!(!matches("src/*.rs", "src/memory/recall.rs"));
    }

    #[test]
    fn double_star_matches_zero_or_more_segments() {
        assert!(matches("src/**/*.rs", "src/lib.rs"));
        assert!(matches("src/**/*.rs", "src/memory/store/x.rs"));
        assert!(matches(
            "**/recall.rs",
            "crates/horch-core/src/memory/recall.rs"
        ));
        assert!(matches("docs/**", "docs"));
        assert!(matches("docs/**", "docs/adr/0001.md"));
        assert!(!matches("docs/**", "crates/docs.rs"));
    }

    #[test]
    fn question_mark_matches_exactly_one_character() {
        assert!(matches("src/?.rs", "src/a.rs"));
        assert!(matches("t??t.md", "test.md"));
        assert!(!matches("src/?.rs", "src/ab.rs"));
        assert!(!matches("src/?.rs", "src/.rs"));
        assert!(!matches("a?b", "a/b"));
    }

    #[test]
    fn prefix_and_suffix_patterns_match_only_their_side() {
        assert!(matches("crates/*", "crates/horch"));
        assert!(matches("*_test.rs", "store_test.rs"));
        assert!(matches("store*", "store.rs"));
        assert!(!matches("*_test.rs", "store.rs"));
        assert!(!matches("crates/horch", "crates/horch-core"));
        assert!(!matches("store*", "a_store.rs"));
    }

    #[test]
    fn backslashes_and_leading_dot_slash_are_normalized() {
        assert!(matches("src\\*.rs", "src/lib.rs"));
        assert!(matches("./src/*.rs", "src\\lib.rs"));
        assert!(matches("src/*.rs", "./src/lib.rs"));
    }
}
