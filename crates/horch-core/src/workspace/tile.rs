use std::collections::HashMap;

use crate::workspace::balance::{ResizeDir, ResizeOp};
use crate::workspace::model::{Direction, FocusDir, Layout, Rect};

pub(crate) const COLUMNS: usize = 3;
pub(crate) const ROWS: usize = 2;
pub(crate) const CAPACITY: usize = COLUMNS * ROWS;

pub(crate) const TOLERANCE: i64 = 1;

const WORKER_TAB: &str = "workers ";

pub(crate) fn worker_tab_label(number: usize) -> String {
    format!("{WORKER_TAB}{number}")
}

pub(crate) fn is_worker_tab_label(label: &str) -> bool {
    label
        .strip_prefix(WORKER_TAB)
        .is_some_and(|n| n.parse::<usize>().is_ok())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Row {
    Top,
    Bottom,
}

impl Row {
    pub fn as_str(self) -> &'static str {
        match self {
            Row::Top => "top",
            Row::Bottom => "bottom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot {
    pub tab_index: usize,
    pub column: usize,
    pub row: Row,
}

fn slot(index: usize) -> Slot {
    let in_tab = index % CAPACITY;
    Slot {
        tab_index: index / CAPACITY + 1,
        column: in_tab / ROWS + 1,
        row: if in_tab.is_multiple_of(ROWS) {
            Row::Top
        } else {
            Row::Bottom
        },
    }
}

pub(crate) fn tab_count(workers: usize) -> usize {
    workers.div_ceil(CAPACITY)
}

pub(crate) fn workers_on_tab(tab_index: usize, workers: usize) -> usize {
    workers
        .saturating_sub((tab_index - 1) * CAPACITY)
        .min(CAPACITY)
}

fn columns_used(workers: usize) -> usize {
    workers.div_ceil(ROWS)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    NewTab {
        pane: String,
        tab_index: usize,
    },
    Move {
        pane: String,
        tab_index: usize,
        split: Direction,
        target: String,
        ratio: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worker {
    pub pane: String,
    pub tab_id: String,
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone)]
pub struct Fleet {
    pub tabs: Vec<String>,
    pub workers: Vec<Worker>,
    pub newcomer: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub ops: Vec<Op>,
    pub placement: Vec<(String, Slot)>,
}

pub(crate) fn order_workers(fleet: &Fleet) -> Vec<&Worker> {
    let tab_index = |tab_id: &str| {
        fleet
            .tabs
            .iter()
            .position(|t| t == tab_id)
            .unwrap_or(usize::MAX)
    };

    let column_key = |w: &Worker| -> usize {
        let mut xs: Vec<i64> = fleet
            .workers
            .iter()
            .filter(|o| o.tab_id == w.tab_id)
            .map(|o| o.x)
            .collect();
        xs.sort_unstable();
        let mut clusters: Vec<i64> = Vec::new();
        for x in xs {
            match clusters.last() {
                Some(last) if x - last <= TOLERANCE => {}
                _ => clusters.push(x),
            }
        }
        clusters
            .iter()
            .rposition(|c| w.x - *c >= 0 && w.x - *c <= TOLERANCE)
            .unwrap_or(0)
    };

    let mut ordered: Vec<&Worker> = fleet
        .workers
        .iter()
        .filter(|w| Some(w.pane.as_str()) != fleet.newcomer.as_deref())
        .collect();
    ordered.sort_by_key(|w| (tab_index(&w.tab_id), column_key(w), w.y, w.pane.clone()));

    if let Some(newcomer) = fleet.newcomer.as_deref() {
        if let Some(w) = fleet.workers.iter().find(|w| w.pane == newcomer) {
            ordered.push(w);
        }
    }
    ordered
}

fn column_ratio(c: usize, total: usize) -> f64 {
    1.0 / (total.saturating_sub(c) + 2) as f64
}

fn grid_ops(panes: &[&str], tab_index: usize) -> Vec<Op> {
    let total_columns = columns_used(panes.len());
    panes
        .iter()
        .enumerate()
        .map(|(i, pane)| {
            let (split, target, ratio) = match i {
                0 => {
                    return Op::NewTab {
                        pane: pane.to_string(),
                        tab_index,
                    }
                }
                1 => (Direction::Down, panes[0], 1.0 / ROWS as f64),
                _ => (
                    Direction::Right,
                    panes[i - ROWS],
                    column_ratio(slot(i).column, total_columns),
                ),
            };
            Op::Move {
                pane: pane.to_string(),
                tab_index,
                split,
                target: target.to_string(),
                ratio,
            }
        })
        .collect()
}

pub fn plan(fleet: &Fleet) -> Plan {
    let ordered = order_workers(fleet);
    let panes: Vec<&str> = ordered.iter().map(|w| w.pane.as_str()).collect();
    Plan {
        ops: (1..)
            .zip(panes.chunks(CAPACITY))
            .flat_map(|(tab_index, on_tab)| grid_ops(on_tab, tab_index))
            .collect(),
        placement: panes
            .iter()
            .enumerate()
            .map(|(i, p)| ((*p).to_string(), slot(i)))
            .collect(),
    }
}

pub fn command_line(op: &Op) -> String {
    match op {
        Op::NewTab { pane, tab_index } => {
            let label = worker_tab_label(*tab_index);
            format!("herdr pane move {pane} --new-tab --label \"{label}\" --no-focus")
        }
        Op::Move {
            pane,
            tab_index,
            split,
            target,
            ratio,
        } => format!(
            "herdr pane move {pane} --tab <{}> --split {} --target-pane {target} --ratio {ratio:.4} --no-focus",
            worker_tab_label(*tab_index),
            split.as_str()
        ),
    }
}

pub(crate) fn render_target(
    plan: &Plan,
    orchestrator: &str,
    roles: &HashMap<String, String>,
) -> String {
    let alone = format!(
        "after: the orchestrator {} is alone in its tab\n",
        target_label(roles, orchestrator)
    );
    let tabs = (1..=tab_count(plan.placement.len())).map(|tab_index| {
        let on_tab: Vec<&(String, Slot)> = plan
            .placement
            .iter()
            .filter(|(_, s)| s.tab_index == tab_index)
            .collect();
        render_tab(tab_index, &on_tab, roles)
    });
    std::iter::once(alone).chain(tabs).collect()
}

fn target_label(roles: &HashMap<String, String>, id: &str) -> String {
    match roles.get(id) {
        Some(role) => format!("{role}({id})"),
        None => id.to_string(),
    }
}

fn render_tab(
    tab_index: usize,
    on_tab: &[&(String, Slot)],
    roles: &HashMap<String, String>,
) -> String {
    let used = columns_used(on_tab.len());
    let at = |column: usize, row: Row| -> String {
        on_tab
            .iter()
            .find(|(_, s)| s.column == column && s.row == row)
            .map_or_else(|| "-".to_string(), |(p, _)| target_label(roles, p))
    };
    let header = format!(
        "       {}  {} worker(s), {used} column(s)\n",
        worker_tab_label(tab_index),
        on_tab.len()
    );
    let cells: Vec<(String, String, String)> = (1..=used)
        .map(|c| (format!("c{c}"), at(c, Row::Top), at(c, Row::Bottom)))
        .collect();
    header + &grid_lines(&cells)
}

fn grid_lines(cells: &[(String, String, String)]) -> String {
    let widths: Vec<usize> = cells
        .iter()
        .map(|(h, t, b)| {
            h.chars()
                .count()
                .max(t.chars().count())
                .max(b.chars().count())
        })
        .collect();
    let mut out = String::new();
    for (prefix, pick) in [("         ", 0usize), ("  top    ", 1), ("  bottom ", 2)] {
        out.push_str(prefix);
        for (cell, w) in cells.iter().zip(&widths) {
            let text = [&cell.0, &cell.1, &cell.2][pick];
            out.push_str(&format!("{text:<w$}  "));
        }
        out.push('\n');
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FocusState {
    pub tab: String,
    pub pane: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FocusTarget {
    pub tab: String,
    pub pane: Option<String>,
    pub kept: bool,
    pub reason: &'static str,
}

pub(crate) fn focus_target(
    before: &FocusState,
    after: &[TabShape],
    orchestrator: &str,
) -> Option<FocusTarget> {
    let holder = |pane: &str| {
        after
            .iter()
            .find(|t| t.panes.iter().any(|(id, _)| id == pane))
            .map(|t| t.tab_id.clone())
    };
    let orchestrator_tab = holder(orchestrator);

    let (tab, tab_kept, reason) = if after.iter().any(|t| t.tab_id == before.tab) {
        (before.tab.clone(), true, "")
    } else if let Some(tab) = holder(&before.pane) {
        (
            tab,
            false,
            "the viewed tab closed, so the view follows the pane",
        )
    } else {
        let tab = orchestrator_tab
            .clone()
            .or_else(|| after.first().map(|t| t.tab_id.clone()))?;
        (
            tab,
            false,
            "the viewed tab and the focused pane are both gone",
        )
    };

    let on_tab = |pane: &str| {
        after
            .iter()
            .find(|t| t.tab_id == tab)
            .is_some_and(|t| t.panes.iter().any(|(id, _)| id == pane))
    };
    if on_tab(&before.pane) {
        return Some(FocusTarget {
            tab,
            pane: Some(before.pane.clone()),
            kept: tab_kept,
            reason,
        });
    }
    let orchestrator_here = orchestrator_tab.as_deref() == Some(tab.as_str());
    let reason = if !reason.is_empty() {
        reason
    } else if holder(&before.pane).is_some() {
        "the focused pane moved to another tab"
    } else {
        "the focused pane is gone"
    };
    Some(FocusTarget {
        pane: orchestrator_here.then(|| orchestrator.to_string()),
        tab,
        kept: false,
        reason,
    })
}

pub(crate) fn step_toward(from: &Rect, to: &Rect) -> Option<FocusDir> {
    let overlaps_x = spans(from.x, from.x + from.width, to.x, to.x + to.width);
    let overlaps_y = spans(from.y, from.y + from.height, to.y, to.y + to.height);
    let dx = (to.x * 2 + to.width) - (from.x * 2 + from.width);
    let dy = (to.y * 2 + to.height) - (from.y * 2 + from.height);
    let horizontal = toward(dx, FocusDir::Right, FocusDir::Left);
    let vertical = toward(dy, FocusDir::Down, FocusDir::Up);
    match (overlaps_x, overlaps_y) {
        (true, true) => None,
        (false, true) => horizontal,
        (true, false) => vertical,
        (false, false) => {
            if wider_axis(dx, dy) {
                horizontal
            } else {
                vertical
            }
        }
    }
}

fn spans(a0: i64, a1: i64, b0: i64, b1: i64) -> bool {
    a0 < b1 && b0 < a1
}

fn toward(d: i64, positive: FocusDir, negative: FocusDir) -> Option<FocusDir> {
    match d.signum() {
        0 => None,
        1 => Some(positive),
        _ => Some(negative),
    }
}

fn wider_axis(dx: i64, dy: i64) -> bool {
    dx.abs() >= dy.abs()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TabShape {
    pub tab_id: String,
    pub area: Rect,
    pub panes: Vec<(String, Rect)>,
    pub zoomed: bool,
}

impl TabShape {
    pub(crate) fn from_layout(layout: &Layout) -> Self {
        Self {
            tab_id: layout.tab_id.clone(),
            area: layout.area,
            panes: layout
                .panes
                .iter()
                .map(|p| (p.pane_id.clone(), p.rect))
                .collect(),
            zoomed: layout.zoomed,
        }
    }
}

fn near(a: i64, b: i64) -> bool {
    (a - b).abs() <= TOLERANCE
}

pub(crate) fn tab_is_canonical(shape: &TabShape, workers: usize) -> bool {
    let area = shape.area;
    let (x0, x1) = (area.x, area.x + area.width);
    let panes: Vec<&(String, Rect)> = shape.panes.iter().collect();
    panes.len() == workers
        && match workers {
            0 => false,
            1 => single_fills(panes[0], area, x0, x1),
            _ => grid_fills(&panes, area, x0, x1, workers),
        }
}

fn single_fills((_, r): &(String, Rect), area: Rect, x0: i64, x1: i64) -> bool {
    near(r.height, area.height) && near(r.x, x0) && near(r.x + r.width, x1)
}

fn grid_fills(rest: &[&(String, Rect)], area: Rect, x0: i64, x1: i64, workers: usize) -> bool {
    let used = columns_used(workers);
    let (tops, bottoms) = split_rows(rest, area);
    tops.len() == used
        && bottoms.len() == workers - used
        && row_tiles(&tops, x0, x1)
        && row_tiles(&bottoms, x0, x1)
        && rows_stack(&tops, &bottoms, area)
        && bottoms.iter().zip(&tops).all(|(b, t)| near(b.x, t.x))
}

fn split_rows(rest: &[&(String, Rect)], area: Rect) -> (Vec<Rect>, Vec<Rect>) {
    let row = |top: bool| {
        let mut row: Vec<Rect> = rest
            .iter()
            .map(|(_, r)| *r)
            .filter(|r| near(r.y, area.y) == top)
            .collect();
        row.sort_by_key(|r| r.x);
        row
    };
    (row(true), row(false))
}

fn row_tiles(row: &[Rect], x0: i64, x1: i64) -> bool {
    row.first().is_some_and(|r| near(r.x, x0))
        && row.last().is_some_and(|r| near(r.x + r.width, x1))
        && row
            .windows(2)
            .all(|w| near(w[0].x + w[0].width, w[1].x) && w[0].y == w[1].y)
}

fn rows_stack(tops: &[Rect], bottoms: &[Rect], area: Rect) -> bool {
    near(bottoms[0].y, area.y + tops[0].height)
        && near(tops[0].height + bottoms[0].height, area.height)
}

pub(crate) fn is_canonical(worker_tabs: &[TabShape], workers: usize) -> bool {
    worker_tabs.len() == tab_count(workers)
        && (1..)
            .zip(worker_tabs)
            .all(|(index, shape)| tab_is_canonical(shape, workers_on_tab(index, workers)))
}

fn resize_toward(grow: (&str, &str), current: i64, target: i64, container: i64) -> ResizeOp {
    let (pane, direction) = if target > current {
        (grow.0, ResizeDir::Right)
    } else {
        (grow.1, ResizeDir::Left)
    };
    ResizeOp {
        pane: pane.to_string(),
        direction,
        amount: (target - current).abs() as f64 / container as f64,
        from_x: current,
        to_x: target,
    }
}

pub(crate) fn balance_op(shape: &TabShape) -> Option<ResizeOp> {
    let area = shape.area;
    let (x0, width) = (area.x, area.width);
    let x1 = x0 + width;
    let rest = &shape.panes;
    if rest.len() < 2 || width <= 0 {
        return None;
    }
    let used = columns_used(rest.len());
    [true, false].into_iter().find_map(|row_top| {
        let mut row: Vec<&(String, Rect)> = rest
            .iter()
            .filter(|(_, r)| near(r.y, area.y) == row_top)
            .collect();
        row.sort_by_key(|(_, r)| r.x);
        (1..row.len()).find_map(|k| {
            let target = x0 + ((k as f64) * (width as f64) / (used as f64)).round() as i64;
            let current = row[k].1.x;
            let container = x1 - row[k - 1].1.x;
            ((target - current).abs() > TOLERANCE && container > 0)
                .then(|| resize_toward((&row[k - 1].0, &row[k].0), current, target, container))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker(pane: &str, tab: &str, x: i64, y: i64) -> Worker {
        Worker {
            pane: pane.to_string(),
            tab_id: tab.to_string(),
            x,
            y,
        }
    }

    fn fleet(n: usize) -> Fleet {
        Fleet {
            tabs: vec!["t1".to_string()],
            workers: (1..=n)
                .map(|i| worker(&format!("p{i}"), "t1", i as i64 * 10, 0))
                .collect(),
            newcomer: None,
        }
    }

    fn slot(tab_index: usize, column: usize, row: Row) -> Slot {
        Slot {
            tab_index,
            column,
            row,
        }
    }

    fn slots(n: usize) -> Vec<Slot> {
        (0..n).map(super::slot).collect()
    }

    fn moved(pane: &str, split: Direction, target: &str, ratio: f64) -> Op {
        Op::Move {
            pane: pane.into(),
            tab_index: 1,
            split,
            target: target.into(),
            ratio,
        }
    }

    #[test]
    fn slots_fill_a_column_before_opening_the_next_and_a_tab_before_opening_the_next() {
        assert_eq!(
            slots(7),
            [
                slot(1, 1, Row::Top),
                slot(1, 1, Row::Bottom),
                slot(1, 2, Row::Top),
                slot(1, 2, Row::Bottom),
                slot(1, 3, Row::Top),
                slot(1, 3, Row::Bottom),
                slot(2, 1, Row::Top),
            ]
        );
    }

    #[test]
    fn each_worker_tab_holds_6_workers() {
        assert_eq!([0, 1, 6, 7, 12, 13].map(tab_count), [0, 1, 1, 2, 2, 3]);
        assert_eq!(
            [1, 2, 3, 4].map(|tab| workers_on_tab(tab, 14)),
            [6, 6, 2, 0]
        );
    }

    #[test]
    fn only_a_numbered_workers_label_names_a_worker_tab() {
        assert!(is_worker_tab_label(&worker_tab_label(12)));
        for other in [
            "",
            "1",
            "workers",
            "workers x",
            "my workers 1",
            "horch telemetry",
        ] {
            assert!(!is_worker_tab_label(other), "{other:?}");
        }
    }

    #[test]
    fn no_workers_plans_nothing() {
        let plan = plan(&fleet(0));
        assert!(plan.ops.is_empty() && plan.placement.is_empty());
    }

    #[test]
    fn a_full_tab_is_built_as_3_equal_columns_of_2_rows() {
        assert_eq!(
            plan(&fleet(6)).ops,
            [
                Op::NewTab {
                    pane: "p1".into(),
                    tab_index: 1
                },
                moved("p2", Direction::Down, "p1", 0.5),
                moved("p3", Direction::Right, "p1", 1.0 / 3.0),
                moved("p4", Direction::Right, "p2", 1.0 / 3.0),
                moved("p5", Direction::Right, "p3", 0.5),
                moved("p6", Direction::Right, "p4", 0.5),
            ]
        );
    }

    #[test]
    fn the_seventh_worker_opens_a_second_worker_tab() {
        let plan = plan(&fleet(7));
        assert_eq!(
            plan.ops.last().unwrap(),
            &Op::NewTab {
                pane: "p7".into(),
                tab_index: 2
            }
        );
        assert_eq!(
            plan.placement.last().unwrap(),
            &("p7".to_string(), slot(2, 1, Row::Top))
        );
    }

    #[test]
    fn every_worker_moves_once_and_only_next_to_a_worker_that_is_already_placed() {
        for n in [1, 5, 6, 7, 13] {
            let mut placed: Vec<(String, usize)> = Vec::new();
            for op in plan(&fleet(n)).ops {
                let (pane, tab_index) = match op {
                    Op::NewTab { pane, tab_index } => (pane, tab_index),
                    Op::Move {
                        pane,
                        tab_index,
                        target,
                        ..
                    } => {
                        assert!(placed.contains(&(target.clone(), tab_index)), "{target}");
                        (pane, tab_index)
                    }
                };
                placed.push((pane, tab_index));
            }
            let panes: Vec<String> = placed.into_iter().map(|(p, _)| p).collect();
            let expected: Vec<String> = (1..=n).map(|i| format!("p{i}")).collect();
            assert_eq!(panes, expected);
        }
    }

    #[test]
    fn ordering_is_reading_order_and_stable_across_runs() {
        let mut f = fleet(0);
        f.tabs = vec!["t1".into(), "t2".into()];
        f.workers = vec![
            worker("late", "t2", 0, 0),
            worker("b", "t1", 10, 30),
            worker("a", "t1", 10, 0),
            worker("d", "t1", 60, 30),
            worker("c", "t1", 61, 0),
        ];
        let order: Vec<&str> = order_workers(&f).iter().map(|w| w.pane.as_str()).collect();
        assert_eq!(
            order,
            ["a", "b", "c", "d", "late"],
            "tab order, then column, then top before bottom"
        );
        let mut rerun = fleet(0);
        rerun.tabs = f.tabs.clone();
        rerun.workers = vec![
            worker("w", "t1", 60, 30),
            worker("v", "t2", 0, 0),
            worker("y", "t1", 11, 30),
            worker("x", "t1", 61, 0),
            worker("z", "t1", 10, 0),
        ];
        let again: Vec<&str> = order_workers(&rerun)
            .iter()
            .map(|w| w.pane.as_str())
            .collect();
        assert_eq!(again, ["z", "y", "x", "w", "v"]);
    }

    #[test]
    fn a_newcomer_is_placed_last_however_its_rectangle_sorts() {
        let mut f = fleet(0);
        f.workers = vec![
            worker("fresh", "t1", 5, 0),
            worker("a", "t1", 40, 0),
            worker("b", "t1", 40, 30),
        ];
        f.newcomer = Some("fresh".into());
        let p = plan(&f);
        assert_eq!(
            p.placement,
            vec![
                ("a".to_string(), slot(1, 1, Row::Top)),
                ("b".to_string(), slot(1, 1, Row::Bottom)),
                ("fresh".to_string(), slot(1, 2, Row::Top)),
            ]
        );
    }

    fn orchestrator_tab() -> TabShape {
        TabShape {
            tab_id: "t1".into(),
            area: rect(26, 1, 184, 53),
            panes: vec![("orch".into(), rect(26, 1, 184, 53))],
            zoomed: false,
        }
    }

    fn grid_2x2() -> TabShape {
        TabShape {
            tab_id: "t2".into(),
            area: rect(87, 1, 123, 53),
            panes: vec![
                ("p1".into(), rect(87, 1, 62, 27)),
                ("p3".into(), rect(149, 1, 61, 27)),
                ("p2".into(), rect(87, 28, 62, 26)),
                ("p4".into(), rect(149, 28, 61, 26)),
            ],
            zoomed: false,
        }
    }

    fn worker_tab(id: &str, panes: &[&str]) -> TabShape {
        let slots = [
            rect(26, 1, 61, 27),
            rect(87, 1, 62, 27),
            rect(149, 1, 61, 27),
            rect(26, 28, 61, 26),
            rect(87, 28, 62, 26),
            rect(149, 28, 61, 26),
        ];
        TabShape {
            tab_id: id.into(),
            area: rect(26, 1, 184, 53),
            panes: panes
                .iter()
                .zip(slots)
                .map(|(id, r)| ((*id).to_string(), r))
                .collect(),
            zoomed: false,
        }
    }

    #[test]
    fn focus_target_keeps_a_tab_and_pane_that_both_survived() {
        let after = [orchestrator_tab(), grid_2x2()];
        let before = FocusState {
            tab: "t2".into(),
            pane: "p2".into(),
        };
        let target = focus_target(&before, &after, "orch").unwrap();
        assert_eq!(target.tab, "t2");
        assert_eq!(target.pane.as_deref(), Some("p2"));
        assert!(target.kept);
        assert_eq!(target.reason, "");
    }

    #[test]
    fn focus_target_follows_the_pane_when_its_tab_was_rebuilt() {
        let after = [orchestrator_tab(), worker_tab("t8", &["p5", "p6", "p7"])];
        let before = FocusState {
            tab: "t6".into(),
            pane: "p5".into(),
        };
        let target = focus_target(&before, &after, "orch").unwrap();
        assert_eq!(target.tab, "t8", "the pane's new tab, not the old id");
        assert_eq!(target.pane.as_deref(), Some("p5"));
        assert!(!target.kept);
        assert!(
            target.reason.contains("follows the pane"),
            "{}",
            target.reason
        );
    }

    #[test]
    fn focus_target_falls_back_to_the_orchestrator_when_both_are_gone() {
        let after = [orchestrator_tab()];
        let before = FocusState {
            tab: "t6".into(),
            pane: "gone".into(),
        };
        let target = focus_target(&before, &after, "orch").unwrap();
        assert_eq!(target.tab, "t1");
        assert_eq!(target.pane.as_deref(), Some("orch"));
        assert!(!target.kept);
    }

    #[test]
    fn focus_target_leaves_herdrs_choice_on_an_worker_tab() {
        let after = [orchestrator_tab(), worker_tab("t8", &["p5", "p6"])];
        let on_tab1 = focus_target(
            &FocusState {
                tab: "t1".into(),
                pane: "gone".into(),
            },
            &after,
            "orch",
        )
        .unwrap();
        assert_eq!(on_tab1.tab, "t1");
        assert_eq!(on_tab1.pane.as_deref(), Some("orch"));

        let on_worker_tab = focus_target(
            &FocusState {
                tab: "t8".into(),
                pane: "gone".into(),
            },
            &after,
            "orch",
        )
        .unwrap();
        assert_eq!(on_worker_tab.tab, "t8");
        assert_eq!(on_worker_tab.pane, None, "herdr's choice stands");
        assert!(!on_worker_tab.kept);
    }

    #[test]
    fn focus_target_says_whether_the_pane_moved_or_closed() {
        let after = [orchestrator_tab(), worker_tab("t8", &["p5", "p6"])];
        let moved = focus_target(
            &FocusState {
                tab: "t1".into(),
                pane: "p5".into(),
            },
            &after,
            "orch",
        )
        .unwrap();
        assert_eq!(moved.tab, "t1", "the viewed tab wins");
        assert_eq!(moved.pane.as_deref(), Some("orch"));
        assert_eq!(moved.reason, "the focused pane moved to another tab");

        let closed = focus_target(
            &FocusState {
                tab: "t1".into(),
                pane: "gone".into(),
            },
            &after,
            "orch",
        )
        .unwrap();
        assert_eq!(closed.reason, "the focused pane is gone");
    }

    #[test]
    fn focus_target_of_an_empty_workspace_is_none() {
        let before = FocusState {
            tab: "t1".into(),
            pane: "p2".into(),
        };
        assert!(focus_target(&before, &[], "orch").is_none());
    }

    #[test]
    fn step_toward_picks_the_axis_with_the_larger_gap() {
        let here = rect(87, 28, 62, 26);
        assert_eq!(
            step_toward(&here, &rect(149, 28, 61, 26)),
            Some(FocusDir::Right)
        );
        assert_eq!(
            step_toward(&here, &rect(26, 1, 61, 53)),
            Some(FocusDir::Left)
        );
        assert_eq!(step_toward(&here, &rect(87, 1, 62, 27)), Some(FocusDir::Up));
        assert_eq!(
            step_toward(&rect(87, 1, 62, 27), &here),
            Some(FocusDir::Down)
        );
        assert_eq!(step_toward(&here, &here), None, "the same pane");
    }

    #[test]
    fn step_toward_goes_down_to_a_pane_that_spans_the_columns_above_it() {
        let spanning = rect(87, 28, 123, 26);
        assert_eq!(
            step_toward(&rect(149, 1, 61, 27), &spanning),
            Some(FocusDir::Down),
            "from the top-right pane"
        );
        assert_eq!(
            step_toward(&rect(87, 1, 62, 27), &spanning),
            Some(FocusDir::Down),
            "from the top-left pane"
        );
        assert_eq!(
            step_toward(&rect(26, 1, 61, 53), &spanning),
            Some(FocusDir::Right)
        );
    }

    #[test]
    fn step_toward_crosses_the_columns_before_the_rows() {
        let from = rect(26, 1, 61, 53);
        let to = rect(149, 28, 61, 26);
        assert_eq!(step_toward(&from, &to), Some(FocusDir::Right));
        assert_eq!(
            step_toward(&rect(149, 1, 61, 27), &to),
            Some(FocusDir::Down)
        );
    }

    fn rect(x: i64, y: i64, width: i64, height: i64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_grid_the_tiler_builds_reads_back_as_canonical() {
        assert!(is_canonical(&[grid_2x2()], 4));
        let six = ["a", "b", "c", "d", "e", "f"];
        assert!(is_canonical(&[worker_tab("t2", &six), grid_2x2()], 10));
    }

    #[test]
    fn drifted_columns_are_still_canonical_and_balance() {
        let mut shape = grid_2x2();
        shape.panes[0].1.width = 70;
        shape.panes[1].1 = rect(157, 1, 53, 27);
        shape.panes[2].1.width = 70;
        shape.panes[3].1 = rect(157, 28, 53, 26);
        assert!(tab_is_canonical(&shape, 4));
        assert!(balance_op(&shape).is_some());
    }

    #[test]
    fn a_worker_tab_with_a_spanning_bottom_pane_is_canonical() {
        let shape = TabShape {
            tab_id: "t2".into(),
            area: rect(0, 0, 200, 52),
            panes: vec![
                ("p1".into(), rect(0, 0, 100, 26)),
                ("p3".into(), rect(100, 0, 100, 26)),
                ("p2".into(), rect(0, 26, 200, 26)),
            ],
            zoomed: false,
        };
        assert!(tab_is_canonical(&shape, 3));
    }

    #[test]
    fn a_wrong_number_of_tabs_or_workers_is_not_canonical() {
        assert!(!is_canonical(&[grid_2x2()], 7), "tab 2 is missing");
        assert!(
            !is_canonical(&[grid_2x2(), grid_2x2()], 4),
            "1 tab too many"
        );
        assert!(!tab_is_canonical(&grid_2x2(), 3));
        assert!(!tab_is_canonical(&grid_2x2(), 5));
    }

    #[test]
    fn a_plan_prints_as_the_herdr_commands_it_stands_for() {
        let lines: Vec<String> = plan(&fleet(7)).ops.iter().map(command_line).collect();
        assert_eq!(
            lines[0],
            "herdr pane move p1 --new-tab --label \"workers 1\" --no-focus"
        );
        assert_eq!(
            lines[2],
            "herdr pane move p3 --tab <workers 1> --split right --target-pane p1 --ratio 0.3333 --no-focus"
        );
        assert_eq!(
            lines[6],
            "herdr pane move p7 --new-tab --label \"workers 2\" --no-focus"
        );
    }

    #[test]
    fn the_target_grid_names_every_slot_and_marks_the_free_ones() {
        let roles = HashMap::from([
            ("orch".to_string(), "orchestrator".to_string()),
            ("p1".to_string(), "sonnet-1".to_string()),
        ]);
        let out = render_target(&plan(&fleet(9)), "orch", &roles);
        assert!(
            out.starts_with("after: the orchestrator orchestrator(orch) is alone in its tab\n"),
            "{out}"
        );
        assert!(out.contains("sonnet-1(p1)"), "{out}");
        assert!(out.contains("workers 2  3 worker(s), 2 column(s)"), "{out}");
        let bottom = out.lines().rfind(|l| l.starts_with("  bottom")).unwrap();
        assert!(bottom.contains("p8"), "{bottom}");
        assert!(bottom.trim_end().ends_with('-'), "{bottom}");
    }

    #[test]
    fn an_even_grid_balances_to_nothing() {
        assert_eq!(balance_op(&grid_2x2()), None);
    }

    #[test]
    fn a_row_divider_moves_by_a_fraction_of_the_split_that_owns_it() {
        let mut shape = grid_2x2();
        shape.panes[0].1.width = 82;
        shape.panes[1].1 = rect(169, 1, 41, 27);
        let op = balance_op(&shape).expect("the top row is uneven");
        assert_eq!((op.pane.as_str(), op.direction), ("p3", ResizeDir::Left));
        assert_eq!((op.from_x, op.to_x), (169, 149));
        assert!((op.amount - 20.0 / 123.0).abs() < 1e-9, "{}", op.amount);
    }

    #[test]
    fn the_bottom_row_is_balanced_after_the_top_row() {
        let mut shape = grid_2x2();
        shape.panes[2].1.width = 42;
        shape.panes[3].1 = rect(129, 28, 81, 26);
        let op = balance_op(&shape).expect("the bottom row is uneven");
        assert_eq!((op.pane.as_str(), op.direction), ("p2", ResizeDir::Right));
        assert_eq!((op.from_x, op.to_x), (129, 149));
        assert!((op.amount - 20.0 / 123.0).abs() < 1e-9, "{}", op.amount);
    }

    #[test]
    fn nothing_balances_without_two_workers_or_width() {
        assert_eq!(balance_op(&orchestrator_tab()), None);
        let mut flat = worker_tab("t2", &["a", "b", "c", "d"]);
        flat.area.width = 0;
        assert_eq!(balance_op(&flat), None);
    }

    #[test]
    fn every_broken_grid_rule_is_not_canonical() {
        type Break = Box<dyn Fn(&mut TabShape)>;
        let broken: Vec<(&str, Break)> = vec![
            (
                "3 panes on top",
                Box::new(|s| s.panes[2].1 = rect(87, 1, 62, 27)),
            ),
            (
                "top row starts late",
                Box::new(|s| s.panes[0].1 = rect(95, 1, 54, 27)),
            ),
            ("gap in the top row", Box::new(|s| s.panes[1].1.x = 160)),
            ("top row ends short", Box::new(|s| s.panes[1].1.width = 50)),
            (
                "gap above the bottom row",
                Box::new(|s| {
                    s.panes[2].1.y = 40;
                    s.panes[3].1.y = 40;
                }),
            ),
            (
                "rows do not fill the height",
                Box::new(|s| {
                    s.panes[2].1.height = 20;
                    s.panes[3].1.height = 20;
                }),
            ),
            (
                "bottom columns off the top columns",
                Box::new(|s| {
                    s.panes[2].1.width = 43;
                    s.panes[3].1 = rect(130, 28, 80, 26);
                }),
            ),
        ];
        for (what, change) in broken {
            let mut shape = grid_2x2();
            change(&mut shape);
            assert!(!tab_is_canonical(&shape, 4), "{what}");
        }
    }

    #[test]
    fn a_single_worker_must_fill_the_tab() {
        let one = |r: Rect| TabShape {
            tab_id: "t2".into(),
            area: rect(0, 0, 200, 52),
            panes: vec![("p5".into(), r)],
            zoomed: false,
        };
        assert!(tab_is_canonical(&one(rect(0, 0, 200, 52)), 1));
        for (what, r) in [
            ("short", rect(0, 0, 200, 26)),
            ("left gap", rect(10, 0, 190, 52)),
            ("right gap", rect(0, 0, 150, 52)),
        ] {
            assert!(!tab_is_canonical(&one(r), 1), "{what}");
        }
    }

    #[test]
    fn a_diagonal_step_closes_the_wider_gap_and_ties_go_across() {
        let from = rect(0, 0, 10, 10);
        assert_eq!(
            step_toward(&from, &rect(20, 100, 10, 10)),
            Some(FocusDir::Down)
        );
        assert_eq!(
            step_toward(&rect(20, 100, 10, 10), &from),
            Some(FocusDir::Up)
        );
        assert_eq!(
            step_toward(&from, &rect(100, 20, 10, 10)),
            Some(FocusDir::Right)
        );
        assert_eq!(
            step_toward(&rect(100, 20, 10, 10), &from),
            Some(FocusDir::Left)
        );
        assert_eq!(
            step_toward(&from, &rect(20, 20, 10, 10)),
            Some(FocusDir::Right)
        );
    }
}
