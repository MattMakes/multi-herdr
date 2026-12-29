use std::borrow::Cow;
use std::ops::Range;

use serde::de::DeserializeOwned;
use serde_saphyr::granit_parser::{self, Event, Parser, ScalarStyle};
use serde_saphyr::{alias_limits, budget, options, DuplicateKeyPolicy, MergeKeyPolicy, Options};

pub use serde_saphyr::Error;

const MAX_DEPTH: usize = 64;
const MAX_ALIASES: usize = 1_000;
const MAX_REPLAYED_EVENTS: usize = 10_000;

pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, Error> {
    serde_saphyr::from_str_with_options(&without_added_line_feed(text), reader_options())
}

pub fn line_of(error: &Error) -> usize {
    error
        .location()
        .and_then(|at| usize::try_from(at.line()).ok())
        .unwrap_or(1)
}

fn reader_options() -> Options {
    options! {
        budget: budget! {
            max_depth: MAX_DEPTH,
            max_aliases: MAX_ALIASES,
            enforce_alias_anchor_ratio: false,
        },
        alias_limits: alias_limits! { max_total_replayed_events: MAX_REPLAYED_EVENTS },
        duplicate_keys: DuplicateKeyPolicy::PassThrough,
        merge_keys: MergeKeyPolicy::AsOrdinary,
        strict_booleans: true,
        null_as_string: true,
        ignore_binary_tag_for_string: true,
        leading_zero_numbers_as_strings: true,
        allow_numeric_underscores: false,
        lowercase_radix_prefixes_only: true,
        reject_tagged_field_names: false,
        non_finite_float_policy: serde_saphyr::options::NonFiniteFloatPolicy::PassThrough,
        with_snippet: false,
    }
}

fn without_added_line_feed(text: &str) -> Cow<'_, str> {
    if text.ends_with('\n') || !text.contains(['|', '>']) {
        return Cow::Borrowed(text);
    }
    let Some(header) = header_of_block_cut_by_the_end(text) else {
        return Cow::Borrowed(text);
    };
    let indicators = &text[header.clone()];
    if indicators.contains('-') {
        return Cow::Borrowed(text);
    }
    let mut stripped = text.to_owned();
    stripped.replace_range(header, &format!("{}-", indicators.replace('+', "")));
    Cow::Owned(stripped)
}

fn header_of_block_cut_by_the_end(text: &str) -> Option<Range<usize>> {
    let as_libyaml = granit_parser::options! { block_scalar_eof_without_line_feed: true };
    let mut previous_end = 0;
    let mut last_scalar = None;
    for (event, span) in Parser::new_from_str_with_options(text, as_libyaml).map_while(Result::ok) {
        if let Event::Scalar { value, style, .. } = event {
            last_scalar = Some((value, style, previous_end..span.start.byte_offset()?));
        }
        previous_end = span.end.byte_offset()?;
    }
    let (value, style, before_content) = last_scalar?;
    let is_block = matches!(
        style,
        ScalarStyle::Literal { .. } | ScalarStyle::Folded { .. }
    );
    if !is_block || value.ends_with('\n') {
        return None;
    }
    let between = text.get(before_content.clone())?;
    let start = between
        .match_indices(['|', '>'])
        .map(|(at, _)| at)
        .find(|&at| at == 0 || between[..at].ends_with(char::is_whitespace))?;
    let length = 1 + between[start + 1..]
        .bytes()
        .take_while(|b| matches!(b, b'+' | b'-' | b'0'..=b'9'))
        .count();
    let start = before_content.start + start;
    Some(start..start + length)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{json, Value};

    use super::*;

    fn read(text: &str) -> Value {
        from_str(text).unwrap_or_else(|e| panic!("{text:?}: {e}"))
    }

    #[test]
    fn an_alias_bomb_is_refused() {
        let mut text = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for level in 1..5 {
            let items = vec![format!("*a{}", level - 1); 10].join(", ");
            text.push_str(&format!("a{level}: &a{level} [{items}]\n"));
        }
        let error = from_str::<Value>(&text).unwrap_err();
        assert!(
            matches!(
                error.original_error(),
                Error::AliasReplayLimitExceeded { .. }
            ),
            "{error}"
        );
    }

    #[test]
    fn deep_nesting_is_refused() {
        let flow = |depth: usize| format!("a: {}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(from_str::<Value>(&flow(MAX_DEPTH - 1)).is_ok());
        for text in [flow(MAX_DEPTH), flow(100_000), "- ".repeat(100_000)] {
            assert!(from_str::<Value>(&text).is_err(), "{} bytes", text.len());
        }
    }

    #[test]
    fn a_small_alias_is_read_as_its_anchor() {
        assert_eq!(
            read("a: &x [1, 2]\nb: *x\n"),
            json!({"a": [1, 2], "b": [1, 2]})
        );
    }

    #[test]
    fn only_true_and_false_are_booleans() {
        assert_eq!(
            read("[true, False, yes, no, on, off, y, N]"),
            json!([true, false, "yes", "no", "on", "off", "y", "N"])
        );
        assert!(from_str::<bool>("yes").is_err());
    }

    #[test]
    fn a_number_with_a_leading_zero_or_an_underscore_is_text() {
        assert_eq!(
            read("[0755, 0o17, 0x1F, 0X1F, 1_000, 010, 1.10]"),
            json!(["0755", 15, 31, "0X1F", "1_000", "010", 1.1])
        );
        assert!(from_str::<u64>("010").is_err());
    }

    #[test]
    fn an_empty_value_is_null_or_the_empty_form_of_its_type() {
        assert_eq!(read("a:\nb: ~\n"), json!({"a": null, "b": null}));
        let text: BTreeMap<String, String> = from_str("a:\n").unwrap();
        assert_eq!(text["a"], "");
        let list: BTreeMap<String, Vec<String>> = from_str("a:\n").unwrap();
        assert!(list["a"].is_empty());
        let none: BTreeMap<String, Option<String>> = from_str("a:\n").unwrap();
        assert_eq!(none["a"], None);
    }

    #[test]
    fn the_last_of_2_equal_map_keys_wins_and_a_merge_key_is_an_ordinary_key() {
        assert_eq!(read("a: 1\na: 2\n"), json!({"a": 2}));
        assert_eq!(read("<<: {a: 1}\n"), json!({"<<": {"a": 1}}));
    }

    #[test]
    fn a_block_scalar_cut_by_the_end_of_the_text_gets_no_line_feed() {
        for (text, want) in [
            ("a: >\n  x\n  y", "x y"),
            ("a: |\n  x\n  y", "x\ny"),
            ("a: |+ # note\n  x", "x"),
            ("a: |2-\n   x", " x"),
            ("a: |2\n   x", " x"),
            ("é: 1\na: >\n  x", "x"),
            ("\"a\": |\n\n  x", "\nx"),
            ("\"b > # c\": 1\na: !t >\n  x", "x"),
            ("a: >\n  x\n", "x\n"),
            ("a: |+\n  x\n\n", "x\n\n"),
            ("a: \"x >\n  y\"", "x > y"),
        ] {
            assert_eq!(read(text)["a"], json!(want), "{text:?}");
        }
    }

    #[test]
    fn an_error_names_its_line_and_column() {
        let error = from_str::<Value>("a: 1\nb: [1\n").unwrap_err();
        assert!(error.location().is_some(), "{error}");
        let error = from_str::<BTreeMap<String, u64>>("a: 1\nb: x\n").unwrap_err();
        let at = error.location().unwrap();
        assert_eq!((at.line(), at.column()), (2, 4));
    }
}
