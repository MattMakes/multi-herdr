use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    comparisons: Vec<Comparison>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Comparison {
    key: String,
    value: String,
    is_equal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhenError {
    NotAComparison { text: String },
    UnknownKey { key: String },
}

impl fmt::Display for WhenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WhenError::NotAComparison { text } => write!(
                f,
                "'{text}' is not 'key = value' or 'key != value'; join 2 comparisons with and"
            ),
            WhenError::UnknownKey { key } => write!(f, "no question has the key '{key}'"),
        }
    }
}

impl std::error::Error for WhenError {}

impl Condition {
    pub fn parse(text: &str) -> Result<Condition, WhenError> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let comparisons = words
            .split(|word| *word == "and")
            .map(Comparison::parse)
            .collect::<Result<_, _>>()?;
        Ok(Condition { comparisons })
    }

    pub fn keys(&self) -> BTreeSet<&str> {
        self.comparisons.iter().map(|c| c.key.as_str()).collect()
    }

    pub fn comparisons(&self) -> impl Iterator<Item = (&str, &str)> {
        self.comparisons
            .iter()
            .map(|c| (c.key.as_str(), c.value.as_str()))
    }

    pub fn eval(&self, answers: &BTreeMap<String, String>) -> Result<bool, WhenError> {
        self.comparisons.iter().try_fold(true, |holds, comparison| {
            Ok(comparison.eval(answers)? && holds)
        })
    }
}

impl Comparison {
    fn parse(words: &[&str]) -> Result<Comparison, WhenError> {
        let malformed = || WhenError::NotAComparison {
            text: words.join(" "),
        };
        let [key, operator, value] = words else {
            return Err(malformed());
        };
        let is_equal = match *operator {
            "=" => true,
            "!=" => false,
            _ => return Err(malformed()),
        };
        if !is_word(key) || !is_word(value) {
            return Err(malformed());
        }
        Ok(Comparison {
            key: key.to_string(),
            value: value.to_string(),
            is_equal,
        })
    }

    fn eval(&self, answers: &BTreeMap<String, String>) -> Result<bool, WhenError> {
        let answer = answers
            .get(&self.key)
            .ok_or_else(|| WhenError::UnknownKey {
                key: self.key.clone(),
            })?;
        Ok((*answer == self.value) == self.is_equal)
    }
}

fn is_word(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers() -> BTreeMap<String, String> {
        [("size", "small"), ("web_ui", "yes")]
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .into()
    }

    fn holds(text: &str) -> bool {
        Condition::parse(text).unwrap().eval(&answers()).unwrap()
    }

    #[test]
    fn an_equal_comparison_holds_only_for_its_value() {
        assert!(holds("web_ui = yes"));
        assert!(!holds("web_ui = no"));
    }

    #[test]
    fn a_not_equal_comparison_holds_for_each_other_value() {
        assert!(holds("size != large"));
        assert!(!holds("size != small"));
    }

    #[test]
    fn a_condition_with_and_holds_when_each_comparison_holds() {
        assert!(holds("size != large and web_ui = yes"));
        assert!(!holds("size = large and web_ui = yes"));
        assert!(!holds("web_ui = yes and size = large"));
    }

    #[test]
    fn an_unknown_key_is_an_error_also_after_a_false_comparison() {
        for text in ["color = red", "web_ui = no and color != red"] {
            let error = Condition::parse(text).unwrap().eval(&answers());
            let key = "color".to_string();
            assert_eq!(error, Err(WhenError::UnknownKey { key }), "{text}");
        }
    }

    #[test]
    fn text_that_is_no_comparison_is_an_error_with_that_text() {
        for (condition, part) in [
            ("", ""),
            ("size", "size"),
            ("size == small", "size == small"),
            ("size = very small", "size = very small"),
            ("size = !small", "size = !small"),
            ("size = small and", ""),
            (
                "size = small or web_ui = yes",
                "size = small or web_ui = yes",
            ),
            ("size = small and web_ui", "web_ui"),
        ] {
            let text = part.to_string();
            let error = WhenError::NotAComparison { text };
            assert_eq!(Condition::parse(condition), Err(error), "{condition}");
        }
    }

    #[test]
    fn keys_names_each_question_1_time() {
        let condition = Condition::parse("size != small and web_ui = yes and size != large");
        let keys: Vec<&str> = condition.as_ref().unwrap().keys().into_iter().collect();
        assert_eq!(keys, ["size", "web_ui"]);
    }
}
