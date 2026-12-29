use std::fmt;

use super::notes::ReviewTarget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    NoSlug { path: String },
    BadSlug { slug: String },
    NoTarget { path: String },
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolveError::NoSlug { path } => write!(
                f,
                "cannot infer the slug from {path}; pass --slug <slug>"
            ),
            ResolveError::BadSlug { slug } => write!(
                f,
                "slug '{slug}' is not valid; pass --slug <slug> with the characters A-Z a-z 0-9 . _ - only"
            ),
            ResolveError::NoTarget { path } => write!(
                f,
                "cannot infer the target from {path}; pass --target spec|map"
            ),
        }
    }
}

impl std::error::Error for ResolveError {}

pub fn resolve_slug(path: &str, explicit: Option<&str>) -> Result<String, ResolveError> {
    let slug = explicit
        .or_else(|| slug_of(path))
        .ok_or_else(|| ResolveError::NoSlug { path: path.into() })?;
    if valid_slug(slug) {
        Ok(slug.to_string())
    } else {
        Err(ResolveError::BadSlug { slug: slug.into() })
    }
}

fn slug_of(path: &str) -> Option<&str> {
    let slug = match path.split('/').collect::<Vec<_>>().as_slice() {
        ["docs", "specs", file] => file.strip_suffix(".md")?,
        ["docs", "tickets", slug, file]
        | ["ai_docs", "plans", slug, file]
        | ["ai_docs", "plans", slug, "tickets", file]
            if file.ends_with(".md") =>
        {
            slug
        }
        _ => return None,
    };
    (!slug.is_empty()).then_some(slug)
}

fn valid_slug(slug: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    !matches!(slug, "" | "." | "..") && slug.chars().all(allowed)
}

pub fn resolve_target(
    path: &str,
    explicit: Option<ReviewTarget>,
) -> Result<ReviewTarget, ResolveError> {
    explicit
        .or_else(|| target_of(path))
        .ok_or_else(|| ResolveError::NoTarget { path: path.into() })
}

fn target_of(path: &str) -> Option<ReviewTarget> {
    match path.split('/').collect::<Vec<_>>().as_slice() {
        ["docs", "specs", _, ..] => Some(ReviewTarget::Spec),
        ["docs", "tickets", _, ..] | ["ai_docs", "plans", _, "tickets", _, ..] => {
            Some(ReviewTarget::Map)
        }
        [.., "MAP.md"] => Some(ReviewTarget::Map),
        [.., name] if name.ends_with("spec.md") => Some(ReviewTarget::Spec),
        _ => None,
    }
}

pub fn next_round<S: AsRef<str>>(names: &[S], target: ReviewTarget) -> u32 {
    let prefix = format!("review-{target}-");
    names
        .iter()
        .filter_map(|name| round_of(name.as_ref(), &prefix))
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

fn round_of(name: &str, prefix: &str) -> Option<u32> {
    name.strip_prefix(prefix)?.strip_suffix(".md")?.parse().ok()
}

pub fn notes_path(slug: &str, target: ReviewTarget, round: u32) -> String {
    format!("ai_docs/plans/{slug}/review-{target}-{round}.md")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn story_2_a_spec_path_gives_the_slug_and_the_target() {
        let path = "ai_docs/plans/retry-limit/spec.md";
        assert_eq!(resolve_slug(path, None).unwrap(), "retry-limit");
        assert_eq!(resolve_target(path, None).unwrap(), ReviewTarget::Spec);
    }

    #[test]
    fn story_3_a_map_path_gives_the_slug_and_the_target() {
        for path in [
            "ai_docs/plans/retry-limit/tickets/MAP.md",
            "ai_docs/plans/retry-limit/tickets/01-spec.md",
        ] {
            assert_eq!(resolve_slug(path, None).unwrap(), "retry-limit");
            assert_eq!(resolve_target(path, None).unwrap(), ReviewTarget::Map);
        }
    }

    #[test]
    fn story_3_the_layout_under_docs_still_gives_the_slug_and_the_target() {
        let spec = "docs/specs/retry-limit.md";
        assert_eq!(resolve_slug(spec, None).unwrap(), "retry-limit");
        assert_eq!(resolve_target(spec, None).unwrap(), ReviewTarget::Spec);
        for path in [
            "docs/tickets/retry-limit/MAP.md",
            "docs/tickets/retry-limit/01-spec.md",
        ] {
            assert_eq!(resolve_slug(path, None).unwrap(), "retry-limit");
            assert_eq!(resolve_target(path, None).unwrap(), ReviewTarget::Map);
        }
    }

    #[test]
    fn story_3_a_plan_folder_gives_the_slug_and_the_file_name_the_target() {
        let spec = "ai_docs/plans/retry/rough-spec.md";
        assert_eq!(resolve_slug(spec, None).unwrap(), "retry");
        assert_eq!(resolve_target(spec, None).unwrap(), ReviewTarget::Spec);
        let map = "ai_docs/plans/retry/MAP.md";
        assert_eq!(resolve_target(map, None).unwrap(), ReviewTarget::Map);
    }

    #[test]
    fn story_4_explicit_values_win() {
        let path = "ai_docs/plans/retry-limit/spec.md";
        assert_eq!(resolve_slug(path, Some("other")).unwrap(), "other");
        assert_eq!(
            resolve_target(path, Some(ReviewTarget::Map)).unwrap(),
            ReviewTarget::Map
        );
        assert_eq!(resolve_slug("/tmp/x.md", Some("x")).unwrap(), "x");
    }

    #[test]
    fn story_5_a_path_that_names_no_slug_or_target_is_an_error() {
        for path in [
            "README.md",
            "docs/specs/hark/a.md",
            "docs/specs/a.txt",
            "docs/specs/.md",
            "ai_docs/plans/retry/tickets/01-x.txt",
            "ai_docs/plans/retry/tickets/deep/01-x.md",
            "ai_docs/plans/retry/notes/01-x.md",
            "/tmp/a.md",
        ] {
            let error = resolve_slug(path, None).unwrap_err();
            assert_eq!(error, ResolveError::NoSlug { path: path.into() });
            assert!(error.to_string().contains("--slug <slug>"));
        }
        let error = resolve_target("README.md", None).unwrap_err();
        assert!(matches!(error, ResolveError::NoTarget { .. }));
        assert!(error.to_string().contains("--target spec|map"));
    }

    #[test]
    fn story_5_a_slug_never_leaves_the_plans_folder() {
        for slug in ["", ".", "..", "a/b", "a\\b", "a b"] {
            let error = resolve_slug("docs/specs/x.md", Some(slug)).unwrap_err();
            assert_eq!(error, ResolveError::BadSlug { slug: slug.into() });
        }
        let inferred = resolve_slug("docs/specs/a b.md", None).unwrap_err();
        assert!(matches!(inferred, ResolveError::BadSlug { .. }));
    }

    #[test]
    fn story_6_the_round_is_one_after_the_highest() {
        let none: [&str; 0] = [];
        assert_eq!(next_round(&none, ReviewTarget::Spec), 1);
        let names = [
            "review-spec-1.md",
            "review-spec-3.md",
            "review-map-7.md",
            "review-spec-x.md",
            "review-spec-9.md.bak",
            "decisions.md",
        ];
        assert_eq!(next_round(&names, ReviewTarget::Spec), 4);
        assert_eq!(next_round(&names, ReviewTarget::Map), 8);
    }

    #[test]
    fn story_6_the_notes_path_names_the_target_and_the_round() {
        assert_eq!(
            notes_path("retry", ReviewTarget::Map, 2),
            "ai_docs/plans/retry/review-map-2.md"
        );
    }
}
