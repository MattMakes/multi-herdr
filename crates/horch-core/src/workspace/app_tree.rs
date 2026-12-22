use serde_json::{Map, Value};

use crate::workspace::model::Direction;
use crate::workspace::place::Split;
use crate::workspace::tile::{CAPACITY, COLUMNS, ROWS};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AppTab {
    pub id: String,
    pub label: String,
    pub terminals: Vec<String>,
    pub grid: Option<Grid>,
}

pub(crate) fn tabs(document: &Value, space: &str) -> Option<Vec<AppTab>> {
    let spaces = document.get("spaces")?.as_array()?;
    let space = spaces.iter().find(|s| s["id"] == space)?;
    space.get("tabs")?.as_array()?.iter().map(tab).collect()
}

fn tab(node: &Value) -> Option<AppTab> {
    let root = node.get("root")?;
    let mut terminals = Vec::new();
    collect_terminals(root, &mut terminals);
    Some(AppTab {
        id: text(node, "id")?,
        label: text(node, "name").unwrap_or_default(),
        terminals,
        grid: Grid::read(root),
    })
}

fn text(node: &Value, key: &str) -> Option<String> {
    node.get(key)?.as_str().map(str::to_owned)
}

fn collect_terminals(node: &Value, found: &mut Vec<String>) {
    if let Some(terminal) = node["content"]["terminal"].as_str() {
        found.push(terminal.to_owned());
    }
    for child in node["children"].as_array().into_iter().flatten() {
        collect_terminals(child, found);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grid {
    columns: Vec<Column>,
}

#[derive(Debug, Clone, PartialEq)]
struct Column {
    weight: f64,
    cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq)]
struct Cell {
    terminal: String,
    weight: f64,
}

impl Grid {
    fn read(root: &Value) -> Option<Self> {
        let columns = container(root, "row")?.iter().map(column);
        columns
            .collect::<Option<_>>()
            .map(|columns| Self { columns })
    }

    pub(crate) fn next_split(&self) -> Option<Split> {
        let panes: usize = self.columns.iter().map(|c| c.cells.len()).sum();
        if panes >= CAPACITY {
            return None;
        }
        let mut with_room = self.columns.iter().filter(|c| c.cells.len() < ROWS);
        let (column, direction) = if self.columns.len() < COLUMNS {
            (with_room.next_back(), Direction::Right)
        } else {
            (with_room.next(), Direction::Down)
        };
        column.map(|column| Split {
            from: column.cells[0].terminal.clone(),
            direction,
        })
    }
}

fn column(node: &Value) -> Option<Column> {
    let weight = weight(node)?;
    let cells = if let Some(only) = cell(node) {
        vec![Cell {
            weight: 1.0,
            ..only
        }]
    } else {
        let stacked = container(node, "column")?;
        stacked.iter().map(cell).collect::<Option<_>>()?
    };
    Some(Column { weight, cells })
}

fn cell(node: &Value) -> Option<Cell> {
    let node_fields = known_fields(node, &["type", "id", "size", "content"])?;
    let content = known_fields(node_fields.get("content")?, &["terminal"])?;
    if node_fields.get("type")? != "block" || !node_fields.get("id")?.is_string() {
        return None;
    }
    Some(Cell {
        terminal: content.get("terminal")?.as_str()?.to_owned(),
        weight: weight(node)?,
    })
}

fn container<'n>(node: &'n Value, kind: &str) -> Option<&'n Vec<Value>> {
    let fields = known_fields(node, &["type", "id", "size", "children"])?;
    let children = fields.get("children")?.as_array()?;
    (fields.get("type")? == kind && !children.is_empty()).then_some(children)
}

fn weight(node: &Value) -> Option<f64> {
    let Some(size) = node.get("size") else {
        return Some(1.0);
    };
    let weight = known_fields(size, &["weight"])?.get("weight")?.as_f64()?;
    (weight > 0.0).then_some(weight)
}

fn known_fields<'n>(node: &'n Value, known: &[&str]) -> Option<&'n Map<String, Value>> {
    let fields = node.as_object()?;
    let all_known = fields.keys().all(|k| known.contains(&k.as_str()));
    all_known.then_some(fields)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn block(terminal: &str) -> Value {
        json!({"type": "block", "id": format!("p-{terminal}"), "content": {"terminal": terminal}})
    }

    fn row(columns: &[&[&str]]) -> Value {
        let columns: Vec<Value> = columns
            .iter()
            .map(|terminals| match terminals {
                [only] => block(only),
                stacked => json!({
                    "type": "column",
                    "id": format!("s-{}", stacked[0]),
                    "children": stacked.iter().map(|t| block(t)).collect::<Vec<_>>(),
                }),
            })
            .collect();
        json!({"type": "row", "id": "tb1", "children": columns})
    }

    fn next(columns: &[&[&str]]) -> Option<(String, Direction)> {
        let grid = Grid::read(&row(columns)).expect("a grid");
        grid.next_split().map(|s| (s.from, s.direction))
    }

    #[test]
    fn hcb_15_a_tab_opens_3_columns_before_it_opens_a_second_row() {
        let right = |t: &str| Some((t.to_owned(), Direction::Right));
        let down = |t: &str| Some((t.to_owned(), Direction::Down));
        assert_eq!(next(&[&["a"]]), right("a"));
        assert_eq!(next(&[&["a"], &["b"]]), right("b"));
        assert_eq!(next(&[&["a"], &["b"], &["c"]]), down("a"));
        assert_eq!(next(&[&["a", "d"], &["b"], &["c"]]), down("b"));
        assert_eq!(next(&[&["a", "d"], &["b", "e"], &["c"]]), down("c"));
        assert_eq!(next(&[&["a", "d"], &["b", "e"], &["c", "f"]]), None);
    }

    #[test]
    fn hcb_15_the_next_worker_goes_to_the_column_with_the_hole() {
        let down = |t: &str| Some((t.to_owned(), Direction::Down));
        assert_eq!(next(&[&["d"], &["b", "e"], &["c", "f"]]), down("d"));
        assert_eq!(next(&[&["a", "d"], &["e"], &["c", "f"]]), down("e"));
        assert_eq!(next(&[&["a", "d"], &["b", "e"], &["f"]]), down("f"));
    }

    #[test]
    fn hcb_15_no_split_nests_a_row_in_a_full_column() {
        assert_eq!(next(&[&["a", "b"], &["c", "d"]]), None);
        assert_eq!(
            next(&[&["a"], &["b", "c"]]),
            Some(("a".to_owned(), Direction::Right))
        );
    }

    #[test]
    fn hcb_16_an_unknown_field_type_or_nesting_is_not_a_grid() {
        let grid = row(&[&["a", "b"], &["c"]]);
        assert!(Grid::read(&grid).is_some());
        let edits: [fn(&mut Value); 7] = [
            |root| root["type"] = json!("column"),
            |root| root["children"][1]["type"] = json!("canvas"),
            |root| root["children"][1]["pinned"] = json!(true),
            |root| root["children"][1]["content"] = json!({"mod": "clock"}),
            |root| root["children"][1]["size"] = json!({"px": 240}),
            |root| root["children"][0]["children"][0] = row(&[&["x"], &["y"]]),
            |root| root["children"] = json!([]),
        ];
        for (n, edit) in edits.iter().enumerate() {
            let mut changed = grid.clone();
            edit(&mut changed);
            assert_eq!(Grid::read(&changed), None, "edit {n}");
        }
    }

    #[test]
    fn hcb_16_only_the_tabs_of_the_named_space_are_read() {
        let document = json!({"spaces": [
            {"id": "sp1", "tabs": [{"id": "tb1", "name": "workers 1", "root": row(&[&["a", "b"]])}]},
            {"id": "sp2", "tabs": [{"id": "tb2", "name": "workers 1", "root": row(&[&["c"]])}]},
        ]});
        let read = tabs(&document, "sp1").unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].terminals, ["a", "b"]);
        assert_eq!(tabs(&document, "sp3"), None);
        assert_eq!(tabs(&json!({"rooms": []}), "sp1"), None);
    }
}
