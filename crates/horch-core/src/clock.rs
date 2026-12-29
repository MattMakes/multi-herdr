use std::sync::{Once, OnceLock};

use civil::{DateTime, NaiveDate, SecondsFormat, Utc};

pub mod civil;
pub mod local;

#[derive(Debug)]
enum Pin {
    At(DateTime<Utc>),
    Unparsable(String),
}

static PIN: OnceLock<Pin> = OnceLock::new();

pub fn install(now: Option<DateTime<Utc>>, unparsable: Option<&str>) {
    let pin = match (now, unparsable) {
        (Some(t), _) => Pin::At(t),
        (None, Some(raw)) => Pin::Unparsable(raw.to_string()),
        (None, None) => return,
    };
    let _ = PIN.set(pin);
}

pub fn now() -> DateTime<Utc> {
    pinned().unwrap_or_else(Utc::now)
}

fn pinned() -> Option<DateTime<Utc>> {
    let pin = PIN.get()?;
    static ANNOUNCE: Once = Once::new();
    match pin {
        Pin::At(t) => {
            ANNOUNCE.call_once(|| eprintln!("horch: HORCH_NOW is set"));
            Some(*t)
        }
        Pin::Unparsable(raw) => {
            ANNOUNCE.call_once(|| {
                eprintln!("horch: HORCH_NOW='{raw}' is not an RFC 3339 time; ignoring it")
            });
            None
        }
    }
}

pub fn stamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn now_stamp() -> String {
    stamp(now())
}

pub fn parse(raw: &str) -> Option<DateTime<Utc>> {
    let raw = raw.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(raw) {
        return Some(t.with_timezone(&Utc));
    }
    let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()?;
    Some(date.and_hms_opt(0, 0, 0)?.and_utc())
}

pub(crate) fn from_epoch(secs: i64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp(secs, 0)
}

pub fn from_epoch_ms(ms: i64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_round_trip_and_sort_chronologically() {
        let t = parse("2026-09-28T17:40:02Z").unwrap();
        assert_eq!(stamp(t), "2026-09-28T17:40:02Z");
        let later = parse("2026-09-28T17:40:02.900+00:00").unwrap();
        assert!(later > t);
        assert_eq!(stamp(later), "2026-09-28T17:40:02Z", "sub-seconds drop");
        assert!(stamp(t) < stamp(parse("2026-10-01T00:00:00Z").unwrap()));
    }

    #[test]
    fn dates_and_offsets_normalise_to_utc() {
        assert_eq!(stamp(parse("2026-09-24").unwrap()), "2026-09-24T00:00:00Z");
        assert_eq!(
            stamp(parse("2026-10-02T07:00:00-07:00").unwrap()),
            "2026-10-02T14:00:00Z"
        );
        assert!(parse("next tuesday").is_none());
    }

    #[test]
    fn epoch_seconds_and_millis_convert() {
        assert_eq!(
            stamp(from_epoch(1_791_054_949).unwrap()),
            "2026-10-03T19:15:49Z"
        );
        assert_eq!(
            stamp(from_epoch_ms(1_790_600_005_000).unwrap()),
            stamp(from_epoch(1_790_600_005).unwrap())
        );
    }
}
