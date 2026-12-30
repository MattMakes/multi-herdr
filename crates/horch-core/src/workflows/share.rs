use serde_json::{json, Value};

use super::graph::{Graph, GraphError, Problem, MAX_FILE_BYTES};

const PLACEHOLDER_ID: &str = "imported";
const COLOR_FORM: char = '\u{FE0F}';
const KEY_CAP: char = '\u{20E3}';
const FILE_ENDING: &str = ".workflow.json";

pub(super) fn file_name(id: &str) -> String {
    format!("{id}{FILE_ENDING}")
}

pub(super) fn read(text: &str, name: Option<&str>) -> Result<Graph, GraphError> {
    require_size(text)?;
    let syntax = |source| GraphError::Syntax { source };
    require_visible(&serde_json::from_str(text).map_err(syntax)?)?;
    let mut graph: Graph = serde_json::from_str(text).map_err(syntax)?;
    graph.id = PLACEHOLDER_ID.to_string();
    if let Some(name) = name {
        graph.name = name.to_string();
    }
    graph.require_form()?;
    Ok(graph)
}

pub(super) fn require_a_file(graph: &Graph) -> Result<(), GraphError> {
    graph.require_form()?;
    require_visible(&json!(graph))
}

fn require_visible(file: &Value) -> Result<(), GraphError> {
    let mut problems = Vec::new();
    find_hidden_characters(file, "", &mut problems);
    match problems.is_empty() {
        true => Ok(()),
        false => Err(GraphError::Refused { problems }),
    }
}

pub(super) fn require_size(text: &str) -> Result<(), GraphError> {
    if text.len() <= MAX_FILE_BYTES {
        return Ok(());
    }
    let text = format!(
        "the file has {} bytes; the limit is {MAX_FILE_BYTES}",
        text.len()
    );
    Err(GraphError::Refused {
        problems: vec![Problem::of_graph(text)],
    })
}

fn find_hidden_characters(value: &Value, place: &str, found: &mut Vec<Problem>) {
    let mut report = |text: &str, place: &str| {
        if let Some(hidden) = hidden_character(text) {
            let code = u32::from(hidden);
            let place = place.escape_debug();
            found.push(Problem::of_graph(format!(
                "the text at {place} has a character that a person cannot see (U+{code:04X}): remove it"
            )));
        }
    };
    match value {
        Value::String(text) => report(text, place),
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                find_hidden_characters(item, &format!("{place}[{at}]"), found);
            }
        }
        Value::Object(entries) => {
            for (key, value) in entries {
                let place = match place {
                    "" => key.clone(),
                    _ => format!("{place}.{key}"),
                };
                if key.chars().any(is_hidden) {
                    let text = format!("the key {} is unknown: remove it", place.escape_debug());
                    found.push(Problem::of_graph(text));
                }
                find_hidden_characters(value, &place, found);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn hidden_character(text: &str) -> Option<char> {
    let mut before = None;
    let mut left = text.chars().peekable();
    while let Some(c) = left.next() {
        let is_a_key =
            matches!(before, Some('0'..='9' | '#' | '*')) && left.peek() == Some(&KEY_CAP);
        let is_color = c == COLOR_FORM && (is_a_key || before.is_some_and(is_emoji));
        if is_hidden(c) && !is_color {
            return Some(c);
        }
        before = Some(c);
    }
    None
}

fn is_emoji(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00A9
            | 0x00AE
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2190..=0x21FF
            | 0x2300..=0x23FF
            | 0x24C2
            | 0x25A0..=0x27BF
            | 0x2934..=0x2935
            | 0x2B00..=0x2BFF
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
    )
}

fn is_hidden(c: char) -> bool {
    let is_control = c.is_control() && !matches!(c, '\n' | '\t');
    is_control
        || matches!(
            u32::from(c),
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F..=0x1160
                | 0x17B4..=0x17B5
                | 0x180B..=0x180F
                | 0x200B
                | 0x200E..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x206F
                | 0x2800
                | 0x3164
                | 0xFE00..=0xFE0F
                | 0xFEFF
                | 0xFFA0
                | 0xFFF0..=0xFFFB
                | 0x1D173..=0x1D17A
                | 0xE0000..=0xE0FFF
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::graph::tests::pair;

    fn refusal(change: impl FnOnce(&mut Value)) -> String {
        let mut file = serde_json::to_value(pair()).unwrap();
        change(&mut file);
        read(&file.to_string(), None).unwrap_err().to_string()
    }

    #[test]
    fn a_text_that_is_no_workflow_file_says_what_to_repair() {
        let cut = read("{ \"version\": 1,", None).unwrap_err().to_string();
        assert!(cut.contains("not complete JSON"), "{cut}");
        for (key, value) in [("checks", json!({"x": "rm -rf ~"})), ("hooks", json!({}))] {
            let said = refusal(|file| file[key] = value);
            assert!(said.contains(&format!("unknown field `{key}`")), "{said}");
        }
        let said = refusal(|file| file["nodes"][1]["checks"] = json!(["repo"]));
        assert!(said.contains("unknown field `checks`"), "{said}");
    }

    #[test]
    fn a_character_that_nobody_sees_is_refused_with_its_place() {
        for hidden in [
            "\u{1b}[2J",
            "\u{202e}",
            "\u{200b}",
            "\u{e0041}",
            "\r",
            "\u{2800}",
            "\u{fe00}",
            "\u{fe0e}",
            "\u{fe0f}",
            "❤\u{fe0f}\u{fe0f}",
            "1\u{fe0f}",
        ] {
            let said =
                refusal(|file| file["nodes"][1]["instructions"] = json!(format!("a{hidden}")));
            assert!(said.contains("nodes[1].instructions"), "{said}");
            assert!(!said.contains(hidden), "{said:?}");
        }
        let said = refusal(|file| file["a\u{1b}b"] = json!(1));
        assert!(!said.contains('\u{1b}'), "{said:?}");
    }

    #[test]
    fn text_of_other_languages_and_line_breaks_are_read() {
        let mut graph = pair();
        graph.nodes[0].instructions = "Zeile 1\n\tمرحبا 👩‍💻 日本語 ❤️ ⚠️ 🏳️‍🌈 ☁️ ©️ 1️⃣ #️⃣".into();
        let text = serde_json::to_string(&graph).unwrap();
        let read = read(&text, None).unwrap();
        assert_eq!(read.nodes, graph.nodes);
    }

    #[test]
    fn a_file_over_the_limit_is_refused_before_it_is_read() {
        let said = read(&" ".repeat(MAX_FILE_BYTES + 1), None).unwrap_err();
        assert!(said.to_string().contains("the limit is"), "{said}");
    }
}
