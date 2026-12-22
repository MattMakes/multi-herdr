use crate::workspace::model::Direction;
use crate::workspace::tile::{self, CAPACITY, COLUMNS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkerTab {
    pub label: String,
    pub next: Option<Split>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Split {
    pub from: String,
    pub direction: Direction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Placement {
    Split(Split),
    NewTab { label: String },
}

pub(crate) fn place(worker_tabs: &[WorkerTab]) -> Placement {
    worker_tabs
        .iter()
        .find_map(|tab| tab.next.clone())
        .map_or_else(
            || Placement::NewTab {
                label: first_free_label(worker_tabs),
            },
            Placement::Split,
        )
}

fn first_free_label(worker_tabs: &[WorkerTab]) -> String {
    (1..)
        .map(tile::worker_tab_label)
        .find(|label| worker_tabs.iter().all(|tab| tab.label != *label))
        .expect("a finite list of tabs leaves a number free")
}

pub(crate) fn split_columns_first(workers: &[String]) -> Option<Split> {
    if workers.len() >= CAPACITY {
        return None;
    }
    let (from, direction) = match workers {
        [] => return None,
        [only] => (only, Direction::Down),
        [.., same_row_one_column_left, _] => (same_row_one_column_left, Direction::Right),
    };
    Some(Split {
        from: from.clone(),
        direction,
    })
}

pub(crate) fn split_rows_first(workers: &[String]) -> Option<Split> {
    let (from, direction) = match workers.len() {
        n if n >= CAPACITY => return None,
        n if n >= COLUMNS => (&workers[n - COLUMNS], Direction::Down),
        _ => (workers.last()?, Direction::Right),
    };
    Some(Split {
        from: from.clone(),
        direction,
    })
}

pub(crate) fn creation_order(address: &str) -> u64 {
    address
        .strip_prefix('t')
        .and_then(|s| u64::from_str_radix(s, 36).ok())
        .unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(from: &str, direction: Direction) -> Split {
        Split {
            from: from.into(),
            direction,
        }
    }

    fn tab(label: &str, next: Option<Split>) -> WorkerTab {
        WorkerTab {
            label: label.to_string(),
            next,
        }
    }

    fn new_tab(label: &str) -> Placement {
        Placement::NewTab {
            label: label.into(),
        }
    }

    fn six() -> Vec<String> {
        ["t2", "t3", "t4", "t5", "t6", "t7"]
            .map(String::from)
            .into()
    }

    #[test]
    fn hcb_09_the_first_worker_opens_a_tab_named_workers_1() {
        assert_eq!(place(&[]), new_tab("workers 1"));
    }

    #[test]
    fn hcb_09_on_herdr_a_tab_fills_a_column_before_it_opens_the_next() {
        let expected = [
            None,
            Some(split("t2", Direction::Down)),
            Some(split("t2", Direction::Right)),
            Some(split("t3", Direction::Right)),
            Some(split("t4", Direction::Right)),
            Some(split("t5", Direction::Right)),
            None,
        ];
        for (n, expected) in expected.into_iter().enumerate() {
            assert_eq!(split_columns_first(&six()[..n]), expected, "{n}");
        }
    }

    #[test]
    fn hcb_16_without_the_layout_document_a_tab_opens_3_columns_and_then_a_second_row() {
        let expected = [
            None,
            Some(split("t2", Direction::Right)),
            Some(split("t3", Direction::Right)),
            Some(split("t2", Direction::Down)),
            Some(split("t3", Direction::Down)),
            Some(split("t4", Direction::Down)),
            None,
        ];
        for (n, expected) in expected.into_iter().enumerate() {
            assert_eq!(split_rows_first(&six()[..n]), expected, "{n}");
        }
    }

    #[test]
    fn hcb_09_a_worker_joins_the_first_tab_with_room() {
        let tabs = [
            tab("workers 1", None),
            tab("workers 2", Some(split("t8", Direction::Down))),
            tab("workers 3", Some(split("t9", Direction::Down))),
        ];
        assert_eq!(place(&tabs), Placement::Split(split("t8", Direction::Down)));
    }

    #[test]
    fn hcb_09_a_new_tab_takes_the_lowest_free_number() {
        assert_eq!(place(&[tab("workers 1", None)]), new_tab("workers 2"));
        assert_eq!(place(&[tab("workers 2", None)]), new_tab("workers 1"));
    }

    #[test]
    fn hcb_09_hex_terminal_addresses_sort_in_creation_order() {
        let mut addrs = [
            "t20", "t1p", "t1n", "t1m", "t1k", "t1j", "t1c", "t19", "t9", "ta",
        ];
        addrs.sort_by_key(|a| creation_order(a));
        assert_eq!(
            addrs,
            ["t9", "ta", "t19", "t1c", "t1j", "t1k", "t1m", "t1n", "t1p", "t20"]
        );
    }
}
