use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::schema::{Question, QuestionType};
use super::slug;

pub type Answers = BTreeMap<String, String>;

const LINE: &str = "Answers: ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerError {
    NotAPair {
        text: String,
    },
    Twice {
        key: String,
    },
    UnknownQuestion {
        key: String,
        known: Vec<String>,
    },
    NotAnOption {
        key: String,
        value: String,
        options: Vec<String>,
    },
    NotANumber {
        key: String,
        value: String,
    },
    NotASlug {
        value: String,
    },
    Missing {
        questions: Vec<(String, String)>,
    },
}

impl fmt::Display for AnswerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnswerError::NotAPair { text } => write!(f, "the answer '{text}' is not key=value"),
            AnswerError::Twice { key } => write!(f, "the question '{key}' has 2 answers"),
            AnswerError::UnknownQuestion { key, known } => write!(
                f,
                "'{key}' is not a question of the workflow; the questions are: {}",
                known.join(", ")
            ),
            AnswerError::NotAnOption {
                key,
                value,
                options,
            } => write!(
                f,
                "'{value}' is not an answer to '{key}'; answer with one of: {}",
                options.join(", ")
            ),
            AnswerError::NotANumber { key, value } => {
                write!(
                    f,
                    "'{value}' is not an answer to '{key}'; answer with a number"
                )
            }
            AnswerError::NotASlug { value } => write!(
                f,
                "'{value}' is not an answer to '{}'; answer with lowercase words and digits, with 1 hyphen between them",
                slug::QUESTION
            ),
            AnswerError::Missing { questions } => {
                f.write_str("these questions need an answer:")?;
                questions
                    .iter()
                    .try_for_each(|(key, ask)| write!(f, "\n  --answer {key}=<value>  {ask}"))
            }
        }
    }
}

impl std::error::Error for AnswerError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub answers: Answers,
    pub defaulted: Vec<String>,
    pub missing: Vec<(String, String)>,
}

pub fn parse_pairs(pairs: &[String]) -> Result<Answers, AnswerError> {
    let mut answers = Answers::new();
    for pair in pairs {
        let (key, value) = pair
            .split_once('=')
            .filter(|(key, _)| !key.trim().is_empty())
            .ok_or_else(|| AnswerError::NotAPair { text: pair.clone() })?;
        insert_once(
            &mut answers,
            key.trim().to_string(),
            value.trim().to_string(),
        )?;
    }
    Ok(answers)
}

fn insert_once(answers: &mut Answers, key: String, value: String) -> Result<(), AnswerError> {
    if answers.contains_key(&key) {
        return Err(AnswerError::Twice { key });
    }
    answers.insert(key, value);
    Ok(())
}

pub fn resolve(questions: &[Question], given: &Answers) -> Result<Resolved, AnswerError> {
    if let Some(key) = given
        .keys()
        .find(|k| !questions.iter().any(|q| q.id == **k))
    {
        return Err(AnswerError::UnknownQuestion {
            key: key.clone(),
            known: questions.iter().map(|q| q.id.clone()).collect(),
        });
    }
    let mut resolved = Resolved {
        answers: Answers::new(),
        defaulted: Vec::new(),
        missing: Vec::new(),
    };
    for question in questions {
        if let Some(value) = given.get(&question.id) {
            accepts(question, value)?;
            resolved.answers.insert(question.id.clone(), value.clone());
        } else if let Some(default) = &question.default {
            resolved
                .answers
                .insert(question.id.clone(), default.0.clone());
            resolved.defaulted.push(question.id.clone());
        } else {
            resolved
                .missing
                .push((question.id.clone(), question.ask.clone()));
        }
    }
    Ok(resolved)
}

pub fn accepts(question: &Question, value: &str) -> Result<(), AnswerError> {
    let choices = question.choices();
    let is_accepted = match question.kind {
        QuestionType::Choice | QuestionType::YesNo => choices.contains(&value),
        QuestionType::Text => !value.trim().is_empty(),
        QuestionType::Number => value.parse::<f64>().is_ok_and(f64::is_finite),
    };
    if is_accepted && question.id == slug::QUESTION && !slug::is_slug(value) {
        return Err(AnswerError::NotASlug {
            value: value.to_string(),
        });
    }
    if is_accepted {
        return Ok(());
    }
    let (key, value) = (question.id.clone(), value.to_string());
    Err(match question.kind {
        QuestionType::Number => AnswerError::NotANumber { key, value },
        QuestionType::Text => AnswerError::Missing {
            questions: vec![(key, question.ask.clone())],
        },
        QuestionType::Choice | QuestionType::YesNo => AnswerError::NotAnOption {
            key,
            value,
            options: choices.iter().map(|c| c.to_string()).collect(),
        },
    })
}

pub fn combinations(
    questions: &[Question],
    used: &BTreeSet<String>,
    limit: usize,
) -> Option<Vec<Answers>> {
    let mut all = vec![Answers::new()];
    for question in questions.iter().filter(|q| used.contains(&q.id)) {
        let choices = question.choices();
        if all.len().saturating_mul(choices.len()) > limit {
            return None;
        }
        all = all
            .iter()
            .flat_map(|answers| {
                choices.iter().map(|choice| {
                    let mut next = answers.clone();
                    next.insert(question.id.clone(), choice.to_string());
                    next
                })
            })
            .collect();
    }
    Some(all)
}

pub fn line(answers: &Answers) -> Option<String> {
    let pairs: Vec<String> = answers
        .iter()
        .map(|(key, value)| format!("{key}={}", written(value)))
        .collect();
    (!pairs.is_empty()).then(|| format!("{LINE}{}", pairs.join(", ")))
}

fn written(value: &str) -> String {
    let is_plain = !value.is_empty()
        && value.trim() == value
        && !value.contains([',', '"'])
        && !value.contains(char::is_control);
    if is_plain {
        value.to_string()
    } else {
        serde_json::Value::from(value).to_string()
    }
}

pub fn read_line(text: &str) -> Result<Answers, AnswerError> {
    let Some(mut rest) = text.lines().find_map(|l| l.strip_prefix(LINE)) else {
        return Ok(Answers::new());
    };
    let mut answers = Answers::new();
    while !rest.trim().is_empty() {
        let malformed = || AnswerError::NotAPair {
            text: rest.to_string(),
        };
        let (key, after) = rest.split_once('=').ok_or_else(malformed)?;
        let (value, next) = first_value(after).ok_or_else(malformed)?;
        insert_once(&mut answers, key.trim().to_string(), value)?;
        rest = next;
    }
    Ok(answers)
}

fn first_value(text: &str) -> Option<(String, &str)> {
    if !text.starts_with('"') {
        let (value, rest) = text.split_once(", ").unwrap_or((text, ""));
        return Some((value.trim().to_string(), rest));
    }
    let mut values = serde_json::Deserializer::from_str(text).into_iter::<String>();
    let value = values.next()?.ok()?;
    let rest = &text[values.byte_offset()..];
    Some((value, rest.strip_prefix(", ").unwrap_or(rest)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::schema::Scalar;

    fn question(id: &str, kind: QuestionType, default: Option<&str>) -> Question {
        Question {
            id: id.into(),
            ask: format!("What is {id}?"),
            kind,
            options: match kind {
                QuestionType::Choice => vec!["small".into(), "large".into()],
                _ => Vec::new(),
            },
            default: default.map(|d| Scalar(d.into())),
            required: default.is_none(),
            informs: Vec::new(),
        }
    }

    fn questions() -> Vec<Question> {
        vec![
            question("size", QuestionType::Choice, Some("small")),
            question("web_ui", QuestionType::YesNo, Some("no")),
            question("source", QuestionType::Text, None),
            question("limit", QuestionType::Number, Some("5")),
        ]
    }

    fn given(pairs: &[&str]) -> Answers {
        let pairs: Vec<String> = pairs.iter().map(|p| p.to_string()).collect();
        parse_pairs(&pairs).unwrap()
    }

    #[test]
    fn an_absent_answer_takes_the_default_and_is_named() {
        let resolved = resolve(&questions(), &given(&["size=large", "source=a=b"])).unwrap();
        let want = given(&["size=large", "web_ui=no", "source=a=b", "limit=5"]);
        assert_eq!(resolved.answers, want);
        assert_eq!(resolved.defaulted, ["web_ui", "limit"]);
        assert_eq!(resolved.missing, []);
    }

    #[test]
    fn a_required_question_without_an_answer_is_missing() {
        let resolved = resolve(&questions(), &Answers::new()).unwrap();
        let source = ("source".to_string(), "What is source?".to_string());
        assert_eq!(resolved.missing, [source]);
    }

    #[test]
    fn a_wrong_answer_is_refused_with_its_key() {
        let refused = |pair: &str| resolve(&questions(), &given(&[pair])).unwrap_err();
        assert!(matches!(
            refused("size=huge"),
            AnswerError::NotAnOption { key, value, options }
                if key == "size" && value == "huge" && options == ["small", "large"]
        ));
        assert!(matches!(
            refused("web_ui=true"),
            AnswerError::NotAnOption { key, .. } if key == "web_ui"
        ));
        assert!(matches!(
            refused("limit=many"),
            AnswerError::NotANumber { key, .. } if key == "limit"
        ));
        assert!(matches!(
            refused("source="),
            AnswerError::Missing { questions } if questions[0].0 == "source"
        ));
        assert!(matches!(
            refused("color=red"),
            AnswerError::UnknownQuestion { key, .. } if key == "color"
        ));
    }

    #[test]
    fn a_slug_is_lowercase_words_and_digits_with_hyphens() {
        let slug = question("slug", QuestionType::Text, None);
        for value in ["tree-cooling", "gpt-5", "x"] {
            assert_eq!(accepts(&slug, value), Ok(()), "{value}");
        }
        for value in ["Tree", "a b", "-a", "a--b", "a/b", "../a", "a_b", "é"] {
            assert!(
                matches!(accepts(&slug, value), Err(AnswerError::NotASlug { .. })),
                "{value}"
            );
        }
        let other = question("source", QuestionType::Text, None);
        assert_eq!(accepts(&other, "a b"), Ok(()));
    }

    #[test]
    fn a_pair_without_a_key_and_a_second_answer_are_refused() {
        for text in ["size", "=small"] {
            let error = parse_pairs(&[text.to_string()]).unwrap_err();
            assert_eq!(error, AnswerError::NotAPair { text: text.into() });
        }
        let twice = parse_pairs(&["size=small".into(), "size=large".into()]);
        assert_eq!(twice, Err(AnswerError::Twice { key: "size".into() }));
    }

    #[test]
    fn the_line_of_the_map_gives_back_the_same_answers() {
        let answers: Answers = [
            ("a", "plain text"),
            ("b", "one, two=3"),
            ("c", "say \"hi\"\nnext"),
            ("d", ""),
            ("e", " space "),
            ("f", "https://x.test/?q=1"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .into();
        let line = line(&answers).unwrap();
        assert_eq!(line.lines().count(), 1);
        let map = format!("# Map: wf-x\n\nSpec: `a`\n{line}\n\n| # |\n");
        assert_eq!(read_line(&map), Ok(answers));
    }

    #[test]
    fn no_answers_write_no_line() {
        assert_eq!(line(&Answers::new()), None);
        assert_eq!(read_line("# Map: wf-x\n"), Ok(Answers::new()));
    }

    #[test]
    fn combinations_covers_each_pair_of_the_used_questions() {
        let used: BTreeSet<String> = ["size".to_string(), "web_ui".to_string()].into();
        let all = combinations(&questions(), &used, 4).unwrap();
        let distinct: BTreeSet<Answers> = all.iter().cloned().collect();
        assert_eq!((all.len(), distinct.len()), (4, 4));
        assert_eq!(combinations(&questions(), &used, 3), None);
        assert_eq!(
            combinations(&questions(), &BTreeSet::new(), 1),
            Some(vec![Answers::new()])
        );
    }
}
