use super::HookInput;
use crate::roster::hooks::HookMatch;

pub(super) fn applies(matcher: Option<&HookMatch>, input: &HookInput) -> bool {
    let Some(matcher) = matcher else {
        return true;
    };
    let tool = matcher.tool.is_none_or(|tool| input.tool == Some(tool));
    let command = matcher.command.as_deref().is_none_or(|pattern| {
        let command = input.command.as_deref();
        command.is_some_and(|command| wildcard(pattern, command))
    });
    let path = matcher
        .path
        .as_deref()
        .is_none_or(|pattern| input.paths.iter().any(|path| wildcard(pattern, path)));
    tool && command && path
}

fn wildcard(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut last_star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                last_star = Some((p, t));
                p += 1;
            }
            Some(c) if *c == '?' || *c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => match last_star {
                Some((star, from)) => {
                    last_star = Some((star, from + 1));
                    p = star + 1;
                    t = from + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::hooks::HookTool;

    fn matcher(yaml: &str) -> HookMatch {
        horch_marketplace::yaml::from_str(yaml).unwrap()
    }

    fn shell(command: &str) -> HookInput {
        HookInput {
            tool: Some(HookTool::Shell),
            command: Some(command.into()),
            ..HookInput::default()
        }
    }

    #[test]
    fn a_star_matches_any_text_also_a_slash_and_a_newline() {
        let git = matcher("{command: 'git * --force*'}");
        assert!(applies(
            Some(&git),
            &shell("git push a/b\n --force-with-lease")
        ));
        assert!(!applies(Some(&git), &shell("git push a/b")));
        assert!(!applies(Some(&git), &shell("echo git push --force")));
    }

    #[test]
    fn each_field_of_a_match_must_hold() {
        let both = matcher("{tool: edit, path: '*.rs'}");
        let edit = |paths: &[&str]| HookInput {
            tool: Some(HookTool::Edit),
            paths: paths.iter().map(|p| p.to_string()).collect(),
            ..HookInput::default()
        };
        assert!(applies(Some(&both), &edit(&["/w/a.md", "/w/src/b.rs"])));
        assert!(!applies(Some(&both), &edit(&["/w/a.md"])));
        assert!(!applies(Some(&both), &shell("cat b.rs")));
        assert!(applies(None, &HookInput::default()));
    }

    #[test]
    fn a_question_mark_matches_1_character() {
        assert!(wildcard("a?c", "abc"));
        assert!(!wildcard("a?c", "ac"));
        assert!(wildcard("*a*b", "aabxab"));
    }
}
