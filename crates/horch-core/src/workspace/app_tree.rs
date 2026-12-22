use serde_json::{json, Map, Value};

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

    pub(crate) fn panes(&self) -> usize {
        self.columns.iter().map(|c| c.cells.len()).sum()
    }

    pub(crate) fn is_even(&self) -> bool {
        self.columns.len() == self.panes().min(COLUMNS)
            && equal_shares(self.columns.iter().map(|c| c.weight))
            && self
                .columns
                .iter()
                .all(|c| c.cells.len() <= ROWS && equal_shares(c.cell_weights()))
    }

    pub(crate) fn place_of(&self, terminal: &str) -> Option<String> {
        let share = |weight: f64, total: f64| (100.0 * weight / total).round();
        let width: f64 = self.columns.iter().map(|c| c.weight).sum();
        (1..).zip(&self.columns).find_map(|(number, column)| {
            let row = column.cells.iter().position(|c| c.terminal == terminal)?;
            Some(format!(
                "column {number} row {}, {}% x {}%",
                row + 1,
                share(column.weight, width),
                share(column.cells[row].weight, column.cell_weights().sum())
            ))
        })
    }

    pub(crate) fn next_split(&self) -> Option<Split> {
        if self.panes() >= CAPACITY {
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

impl Column {
    fn cell_weights(&self) -> impl Iterator<Item = f64> + Clone + '_ {
        self.cells.iter().map(|c| c.weight)
    }
}

const SHARE_TOLERANCE: f64 = 0.001;

fn equal_shares(weights: impl Iterator<Item = f64> + Clone) -> bool {
    let even = 1.0 / weights.clone().count() as f64;
    let total: f64 = weights.clone().sum();
    weights
        .into_iter()
        .all(|w| (w / total - even).abs() <= SHARE_TOLERANCE)
}

pub(crate) fn even_out(document: &mut Value, tab_id: &str) {
    let mut tabs = items(document, "spaces").flat_map(|space| items(space, "tabs"));
    let columns = tabs
        .find(|tab| tab.get("id").is_some_and(|id| id == tab_id))
        .and_then(|tab| tab.get_mut("root")?.get_mut("children")?.as_array_mut());
    if let Some(columns) = columns {
        *columns = even_columns(std::mem::take(columns));
    }
}

fn items<'n>(node: &'n mut Value, key: &str) -> impl Iterator<Item = &'n mut Value> {
    let list = node.get_mut(key).and_then(Value::as_array_mut);
    list.into_iter().flatten()
}

struct Stack {
    column: Option<Value>,
    blocks: Vec<Value>,
}

fn even_columns(columns: Vec<Value>) -> Vec<Value> {
    let mut stacks: Vec<Stack> = columns.into_iter().map(stack).collect();
    let panes: usize = stacks.iter().map(|s| s.blocks.len()).sum();
    let wanted = panes.min(COLUMNS);

    let surplus = stacks.split_off(wanted.min(stacks.len()));
    let mut homeless: Vec<Value> = surplus.into_iter().flat_map(|s| s.blocks).collect();
    for stack in &mut stacks {
        homeless.extend(stack.blocks.drain(ROWS.min(stack.blocks.len())..));
    }
    while stacks.len() < wanted {
        let block = homeless
            .pop()
            .or_else(|| bottom_of_the_last_full_column(&mut stacks));
        stacks.push(Stack {
            column: None,
            blocks: block.into_iter().collect(),
        });
    }
    for block in homeless {
        if let Some(shortest) = stacks.iter_mut().min_by_key(|s| s.blocks.len()) {
            shortest.blocks.push(block);
        }
    }
    stacks.into_iter().map(unstack).collect()
}

fn bottom_of_the_last_full_column(stacks: &mut [Stack]) -> Option<Value> {
    let full = stacks.iter_mut().rfind(|s| s.blocks.len() > 1)?;
    full.blocks.pop()
}

fn stack(mut column: Value) -> Stack {
    let stacked = column.get_mut("children").and_then(Value::as_array_mut);
    match stacked.map(std::mem::take) {
        Some(blocks) => Stack {
            column: Some(column),
            blocks,
        },
        None => Stack {
            column: None,
            blocks: vec![column],
        },
    }
}

fn unstack(stack: Stack) -> Value {
    let mut blocks: Vec<Value> = stack.blocks.into_iter().map(without_size).collect();
    if blocks.len() == 1 {
        return blocks.remove(0);
    }
    let mut column = stack.column.map_or_else(
        || {
            let top = blocks[0]["id"].as_str().unwrap_or_default();
            json!({"type": "column", "id": format!("s{}", top.trim_start_matches('p'))})
        },
        without_size,
    );
    column["children"] = Value::Array(blocks);
    column
}

fn without_size(mut node: Value) -> Value {
    if let Some(fields) = node.as_object_mut() {
        fields.remove("size");
    }
    node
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
    use super::*;

    #[derive(Clone)]
    struct AppModel {
        columns: Vec<(f64, Vec<(String, f64)>)>,
    }

    impl AppModel {
        fn open(terminal: &str) -> Self {
            Self {
                columns: vec![(1.0, vec![(terminal.to_owned(), 1.0)])],
            }
        }

        fn split(&mut self, at: &Split, added: &str) {
            let position = self
                .columns
                .iter()
                .position(|(_, cells)| cells[0].0 == at.from)
                .expect("the target of the split is a pane");
            let (weight, cells) = &mut self.columns[position];
            assert_eq!(cells.len(), 1, "a split of a full column nests or stacks 3");
            if at.direction == Direction::Right {
                *weight /= 2.0;
                let half = *weight;
                let column = (half, vec![(added.to_owned(), 1.0)]);
                self.columns.insert(position + 1, column);
            } else {
                cells[0].1 = 0.5;
                cells.push((added.to_owned(), 0.5));
            }
        }

        fn close(&mut self, terminal: &str) {
            for (_, cells) in &mut self.columns {
                cells.retain(|(t, _)| t != terminal);
            }
            if let Some(empty) = self.columns.iter().position(|(_, cells)| cells.is_empty()) {
                let (freed, _) = self.columns.remove(empty);
                if let Some((heir, _)) = self.columns.get_mut(empty.saturating_sub(1)) {
                    *heir += freed;
                }
            }
        }

        fn terminals(&self) -> Vec<String> {
            let cells = self.columns.iter().flat_map(|(_, cells)| cells);
            cells.map(|(t, _)| t.clone()).collect()
        }

        fn document(&self) -> Value {
            let sized = |mut node: Value, weight: f64| {
                node["size"] = json!({"weight": weight});
                node
            };
            let columns: Vec<Value> = self
                .columns
                .iter()
                .map(|(weight, cells)| match cells.as_slice() {
                    [(only, _)] => sized(block(only), *weight),
                    cells => sized(
                        json!({
                            "type": "column",
                            "id": format!("s-{}", cells[0].0),
                            "children": cells
                                .iter()
                                .map(|(t, w)| sized(block(t), *w))
                                .collect::<Vec<_>>(),
                        }),
                        *weight,
                    ),
                })
                .collect();
            json!({"spaces": [{"id": "sp1", "tabs": [
                {"id": "tb1", "name": "workers 1",
                 "root": {"type": "row", "id": "tb1", "children": columns}},
            ]}]})
        }

        fn take(&mut self, grid: &Grid) {
            let cell = |c: &Cell| (c.terminal.clone(), c.weight);
            let column = |c: &Column| (c.weight, c.cells.iter().map(cell).collect());
            self.columns = grid.columns.iter().map(column).collect();
        }
    }

    fn grid_of(document: &Value) -> Grid {
        let mut tabs = tabs(document, "sp1").expect("the space");
        tabs.remove(0).grid.expect("a grid")
    }

    fn assert_within_the_limits(grid: &Grid, seed: u64) {
        assert!(grid.panes() <= CAPACITY, "seed {seed}: {grid:?}");
        assert!(grid.columns.len() <= COLUMNS, "seed {seed}: {grid:?}");
        let rows = grid.columns.iter().map(|c| c.cells.len()).max();
        assert!(rows.unwrap() <= ROWS, "seed {seed}: {grid:?}");
    }

    fn repaired(app: &AppModel, seed: u64) -> Grid {
        let mut document = app.document();
        if !grid_of(&document).is_even() {
            even_out(&mut document, "tb1");
        }
        let grid = grid_of(&document);
        assert!(grid.is_even(), "seed {seed}: {grid:?}");
        let mut kept: Vec<&str> = grid
            .columns
            .iter()
            .flat_map(|c| c.cells.iter().map(|c| c.terminal.as_str()))
            .collect();
        let mut before = app.terminals();
        kept.sort_unstable();
        before.sort_unstable();
        assert_eq!(kept, before, "seed {seed}: a repair lost a worker");
        grid
    }

    #[test]
    fn hcb_15_any_order_of_spawns_and_closes_keeps_the_grid() {
        for seed in 1..=300u64 {
            let mut dice = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut roll = move |sides: usize| {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice % sides as u64) as usize
            };
            let mut app = AppModel::open("t0");
            let repairs = !seed.is_multiple_of(4);
            for step in 1..60 {
                let terminals = app.terminals();
                let next = grid_of(&app.document()).next_split();
                match next {
                    Some(at) if terminals.len() == 1 || roll(2) == 0 => {
                        app.split(&at, &format!("t{step}"));
                    }
                    _ => app.close(&terminals[roll(terminals.len())]),
                }
                if app.columns.is_empty() {
                    app = AppModel::open(&format!("t{step}"));
                }
                if repairs {
                    app.take(&repaired(&app, seed));
                }
                assert_within_the_limits(&grid_of(&app.document()), seed);
            }
        }
    }

    #[test]
    fn hcb_15_a_repair_moves_only_the_panes_that_it_must() {
        let even = |columns: &[&[&str]]| {
            let children = row(columns)["children"].as_array().unwrap().clone();
            let root = json!({"type": "row", "id": "tb1", "children": even_columns(children)});
            let grid = Grid::read(&root).expect("a grid");
            assert!(grid.is_even(), "{grid:?}");
            let names = |c: &Column| c.cells.iter().map(|c| c.terminal.clone()).collect();
            grid.columns.iter().map(names).collect::<Vec<Vec<_>>>()
        };
        assert_eq!(
            even(&[&["a", "d"], &["b", "e"]]),
            [vec!["a", "d"], vec!["b"], vec!["e"]]
        );
        assert_eq!(even(&[&["a", "b"]]), [["a"], ["b"]]);
        assert_eq!(
            even(&[&["a", "b", "c"], &["d"], &["e", "f"]]),
            [["a", "b"], ["d", "c"], ["e", "f"]]
        );
        assert_eq!(
            even(&[&["a"], &["b"], &["c"], &["d"]]),
            [vec!["a", "d"], vec!["b"], vec!["c"]]
        );
    }

    #[test]
    fn hcb_16_a_repair_adds_no_field_to_a_space_or_tab_without_a_grid() {
        let uneven = row(&[&["a", "b"], &["c"]]);
        let others = json!([{"id": "sp1"}, {"id": "sp2", "tabs": [{"id": "tb0"}, {"name": "x"}]}]);
        let mut document = json!({"spaces": others});
        let worker_space = json!({"id": "sp3", "tabs": [{"id": "tb1", "root": uneven}]});
        document["spaces"]
            .as_array_mut()
            .unwrap()
            .push(worker_space);
        even_out(&mut document, "tb1");
        let mut spaces = document["spaces"].as_array().unwrap().clone();
        let repaired = spaces.pop().unwrap();
        assert_eq!(Value::Array(spaces), others);
        assert!(Grid::read(&repaired["tabs"][0]["root"]).unwrap().is_even());
    }

    #[test]
    fn hcb_15_equal_shares_are_even_whatever_the_weights_are() {
        let mut root = row(&[&["a", "b"], &["c"]]);
        assert!(!Grid::read(&root).unwrap().is_even(), "3 panes, 2 columns");
        root["children"][0] = block("a");
        assert!(Grid::read(&root).unwrap().is_even());
        root["children"][0]["size"] = json!({"weight": 0.5});
        assert!(!Grid::read(&root).unwrap().is_even(), "0.5 and 1");
        root["children"][1]["size"] = json!({"weight": 0.5});
        assert!(Grid::read(&root).unwrap().is_even());
    }

    #[test]
    fn hcb_16_the_layout_document_keeps_every_digit_of_a_weight() {
        for weight in [
            "122.41629403378658",
            "31.245270191439438",
            "0.3333333333333333",
        ] {
            let read: Value = serde_json::from_str(weight).unwrap();
            assert_eq!(read.to_string(), weight);
        }
    }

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
