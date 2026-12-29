use std::collections::HashMap;
use std::sync::Arc;

use crate::clock::civil::{DateTime, Utc};

use super::Unread;
use crate::execution::legacy::Record;

#[derive(Debug, Default)]
pub(crate) struct RecordChecks {
    records: Arc<Vec<Record>>,
    checks: Vec<Check>,
    unread: Arc<Vec<Unread>>,
    unread_changed: bool,
}

#[derive(Debug, Default)]
struct Check {
    unread: Option<Unread>,
    again: Option<DateTime<Utc>>,
}

impl RecordChecks {
    pub(crate) fn follow(&mut self, records: &Arc<Vec<Record>>) {
        if Arc::ptr_eq(&self.records, records) {
            return;
        }
        let checks = std::mem::take(&mut self.checks);
        let mut known: HashMap<&str, (&Record, Check)> = (self.records.iter().zip(checks))
            .map(|(record, check)| (record.record_id.as_str(), (record, check)))
            .collect();
        self.checks = records
            .iter()
            .map(|record| {
                known
                    .remove(record.record_id.as_str())
                    .filter(|(old, _)| *old == record)
                    .map(|(_, check)| check)
                    .unwrap_or_default()
            })
            .collect();
        self.records = Arc::clone(records);
        self.unread_changed = true;
    }

    pub(crate) fn is_due(&self, at: usize, now: DateTime<Utc>) -> bool {
        self.checks[at].again.is_none_or(|again| now >= again)
    }

    pub(crate) fn set(&mut self, at: usize, unread: Option<Unread>, again: Option<DateTime<Utc>>) {
        let check = &mut self.checks[at];
        self.unread_changed |= check.unread != unread;
        *check = Check { unread, again };
    }

    pub(crate) fn unread(&mut self) -> Arc<Vec<Unread>> {
        if std::mem::take(&mut self.unread_changed) {
            let rows = self.checks.iter().filter_map(|check| check.unread.clone());
            self.unread = Arc::new(rows.collect());
        }
        Arc::clone(&self.unread)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, updated_at: &str) -> Record {
        Record {
            record_id: id.into(),
            updated_at: updated_at.into(),
            ..Record::default()
        }
    }

    fn unread(id: &str) -> Unread {
        Unread {
            record_id: id.into(),
            role: String::new(),
            agent: "claude".into(),
            reason: "no transcript found".into(),
        }
    }

    #[test]
    fn a_changed_record_is_due_and_an_equal_one_keeps_its_check() {
        let now = crate::clock::parse("2026-12-27T10:00:00Z").unwrap();
        let later = now + crate::clock::civil::TimeDelta::seconds(30);
        let mut checks = RecordChecks::default();
        checks.follow(&Arc::new(vec![record("a", "t1"), record("b", "t1")]));
        for (at, id) in ["a", "b"].into_iter().enumerate() {
            assert!(checks.is_due(at, now));
            checks.set(at, Some(unread(id)), Some(later));
            assert!(!checks.is_due(at, now) && checks.is_due(at, later));
        }
        assert_eq!(*checks.unread(), [unread("a"), unread("b")]);

        checks.follow(&Arc::new(vec![
            record("new", "t1"),
            record("b", "t1"),
            record("a", "t2"),
        ]));
        let due: Vec<bool> = (0..3).map(|at| checks.is_due(at, now)).collect();
        assert_eq!(due, [true, false, true]);
        assert_eq!(*checks.unread(), [unread("b")]);
    }

    #[test]
    fn equal_unread_rows_stay_in_the_same_list() {
        let mut checks = RecordChecks::default();
        checks.follow(&Arc::new(vec![record("a", "t1")]));
        checks.set(0, Some(unread("a")), None);
        let first = checks.unread();
        checks.set(0, Some(unread("a")), None);
        assert!(Arc::ptr_eq(&first, &checks.unread()));
        checks.set(0, None, None);
        assert!(checks.unread().is_empty());
    }
}
