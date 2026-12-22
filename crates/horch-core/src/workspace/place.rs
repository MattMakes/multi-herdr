use crate::workspace::model::Direction;
use crate::workspace::tile::{self, CAPACITY};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TabPanes {
    pub label: String,
    pub workers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Placement {
    Split { from: String, direction: Direction },
    NewTab { label: String },
}

pub(crate) fn place(worker_tabs: &[TabPanes]) -> Placement {
    worker_tabs
        .iter()
        .filter(|tab| tab.workers.len() < CAPACITY)
        .find_map(|tab| split_for_next(&tab.workers))
        .unwrap_or_else(|| Placement::NewTab {
            label: first_free_label(worker_tabs),
        })
}

fn split_for_next(workers: &[String]) -> Option<Placement> {
    let (from, direction) = match workers {
        [] => return None,
        [only] => (only, Direction::Down),
        [.., same_row_one_column_left, _] => (same_row_one_column_left, Direction::Right),
    };
    Some(Placement::Split {
        from: from.clone(),
        direction,
    })
}

fn first_free_label(worker_tabs: &[TabPanes]) -> String {
    (1..)
        .map(tile::worker_tab_label)
        .find(|label| worker_tabs.iter().all(|tab| tab.label != *label))
        .expect("a finite list of tabs leaves a number free")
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

    fn tab(label: &str, workers: &[&str]) -> TabPanes {
        TabPanes {
            label: label.to_string(),
            workers: workers.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    fn split(from: &str, direction: Direction) -> Placement {
        Placement::Split {
            from: from.into(),
            direction,
        }
    }

    fn new_tab(label: &str) -> Placement {
        Placement::NewTab {
            label: label.into(),
        }
    }

    const SIX: [&str; 6] = ["t2", "t3", "t4", "t5", "t6", "t7"];

    #[test]
    fn hcb_09_the_first_worker_opens_a_tab_named_workers_1() {
        assert_eq!(place(&[]), new_tab("workers 1"));
    }

    #[test]
    fn hcb_09_a_tab_fills_a_column_before_it_opens_the_next() {
        let expected = [
            split("t2", Direction::Down),
            split("t2", Direction::Right),
            split("t3", Direction::Right),
            split("t4", Direction::Right),
            split("t5", Direction::Right),
        ];
        for (n, expected) in (1..).zip(expected) {
            assert_eq!(place(&[tab("workers 1", &SIX[..n])]), expected, "{n}");
        }
    }

    #[test]
    fn hcb_09_the_seventh_worker_opens_a_tab_named_workers_2() {
        assert_eq!(place(&[tab("workers 1", &SIX)]), new_tab("workers 2"));
    }

    #[test]
    fn hcb_09_a_worker_joins_the_first_tab_with_room() {
        let tabs = [
            tab("workers 1", &SIX),
            tab("workers 2", &["t8"]),
            tab("workers 3", &["t9"]),
        ];
        assert_eq!(place(&tabs), split("t8", Direction::Down));
    }

    #[test]
    fn hcb_09_a_new_tab_takes_the_lowest_free_number() {
        assert_eq!(place(&[tab("workers 2", &SIX)]), new_tab("workers 1"));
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
