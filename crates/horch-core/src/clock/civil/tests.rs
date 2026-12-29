use super::*;

const LEAP_DAY: &str = "2028-02-29T07:08:09.012345678Z";

fn utc(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .unwrap()
        .with_timezone(&Utc)
}

fn date(raw: &str) -> NaiveDate {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").unwrap()
}

#[test]
fn every_format_in_use_prints_its_fields() {
    let t = utc(LEAP_DAY);
    for (format, text) in [
        ("%Y-%m-%d", "2028-02-29"),
        ("%Y%m%dT%H%M%SZ", "20280229T070809Z"),
        ("%Y-%m-%dT%H:%MZ", "2028-02-29T07:08Z"),
        ("%a %H:%MZ", "Tue 07:08Z"),
        ("%Y-%m", "2028-02"),
        ("%m-%d %H:%M", "02-29 07:08"),
        ("%Y_%m_%d_%H%M%S", "2028_02_29_070809"),
        ("one-off-%Y-%m-%d", "one-off-2028-02-29"),
    ] {
        assert_eq!(t.format(format), text);
    }
}

#[test]
#[should_panic(expected = "the time format code %j is not supported")]
fn an_unknown_code_does_not_print() {
    utc(LEAP_DAY).format("%Y-%j");
}

#[test]
#[should_panic(expected = "the time format code %j is not supported")]
fn an_unknown_code_does_not_parse() {
    let _ = NaiveDate::parse_from_str("2028-060", "%Y-%j");
}

#[test]
fn rfc_3339_text_has_the_asked_precision_and_offset() {
    let t = utc(LEAP_DAY);
    assert_eq!(
        t.to_rfc3339_opts(SecondsFormat::Secs, true),
        "2028-02-29T07:08:09Z"
    );
    assert_eq!(t.to_rfc3339_opts(SecondsFormat::Nanos, true), LEAP_DAY);
    for (raw, text) in [
        ("2028-02-29T07:08:09Z", "2028-02-29T07:08:09+00:00"),
        ("2028-02-29T07:08:09.5Z", "2028-02-29T07:08:09.500+00:00"),
        (
            "2028-02-29T07:08:09.00012Z",
            "2028-02-29T07:08:09.000120+00:00",
        ),
        (LEAP_DAY, "2028-02-29T07:08:09.012345678+00:00"),
        ("2028-02-29T00:10:00-03:30", "2028-02-29T00:10:00-03:30"),
    ] {
        let parsed = DateTime::parse_from_rfc3339(raw).unwrap();
        assert_eq!(parsed.to_rfc3339(), text);
    }
}

#[test]
fn instants_match_their_epoch_seconds() {
    for (raw, seconds, weekday) in [
        ("1970-01-01T00:00:00Z", 0, 4),
        ("1969-12-31T23:59:59Z", -1, 3),
        ("2000-02-29T12:00:00Z", 951_825_600, 2),
        ("2026-09-28t17:40:02z", 1_790_617_202, 1),
        ("2026-10-02 07:00:00-07:00", 1_790_949_600, 5),
        ("2100-02-28T23:59:59Z", 4_107_542_399, 0),
        ("2100-03-01T00:00:00Z", 4_107_542_400, 1),
        ("2200-12-31T23:59:59Z", 7_289_654_399, 3),
        ("2026-12-31T23:59:60Z", 1_798_761_600, 5),
    ] {
        let t = utc(raw);
        assert_eq!(t.timestamp(), seconds, "{raw}");
        assert_eq!(t.weekday().num_days_from_sunday(), weekday, "{raw}");
        assert_eq!(DateTime::from_timestamp(seconds, 0), Some(t));
        assert_eq!(DateTime::from(SystemTime::from(t)), t);
    }
}

#[test]
fn a_time_before_1970_keeps_its_fraction() {
    let t = DateTime::from_timestamp_millis(-1).unwrap();
    assert_eq!(t.to_rfc3339(), "1969-12-31T23:59:59.999+00:00");
    assert_eq!((t.timestamp(), t.timestamp_millis()), (-1, -1));
    assert_eq!(DateTime::from(SystemTime::from(t)), t);
}

#[test]
fn an_instant_out_of_range_is_none() {
    let last = NaiveDate::MAX.and_hms_opt(23, 59, 59).unwrap().and_utc();
    assert_eq!(DateTime::from_timestamp(last.timestamp(), 0), Some(last));
    assert_eq!(DateTime::from_timestamp(last.timestamp() + 1, 0), None);
    assert_eq!(DateTime::from_timestamp_millis(i64::MIN), None);
    assert_eq!(last.format("%Y-%m-%d"), "+262142-12-31");
}

#[test]
fn invalid_rfc_3339_text_names_its_fault() {
    use ParseError::{Invalid, OutOfRange, TooLong, TooShort};
    for (raw, fault) in [
        ("2026-09-28", TooShort),
        ("2026-09-28T17:40:02", TooShort),
        ("2026-09-28T17:40:02.", TooShort),
        ("2026-09-28T17:40:02+05", TooShort),
        ("2026/09/28T17:40:02Z", Invalid),
        ("2026-09-28T17:40:02.xZ", Invalid),
        ("2026-09-28T17:40:02+0530", Invalid),
        ("2026-02-29T17:40:02Z", OutOfRange),
        ("2026-00-10T17:40:02Z", OutOfRange),
        ("2026-09-28T24:00:00Z", OutOfRange),
        ("2026-09-28T17:40:61Z", OutOfRange),
        ("2026-09-28T17:40:02+05:60", OutOfRange),
        ("2026-09-28T17:40:02+24:00", OutOfRange),
        ("2026-09-28T17:40:02Z ", TooLong),
    ] {
        assert_eq!(
            DateTime::parse_from_rfc3339(raw).err(),
            Some(fault),
            "{raw}"
        );
    }
}

#[test]
fn formatted_text_parses_with_short_and_signed_fields() {
    assert_eq!(date(" 2026- 9-4"), date("2026-09-04"));
    assert_eq!(date("-0001-01-01").format("%Y-%m-%d"), "-0001-01-01");
    let stamp = |raw| NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%SZ");
    assert_eq!(
        stamp("20260928T174002Z").map(NaiveDateTime::and_utc),
        Ok(utc("2026-09-28T17:40:02Z"))
    );
    assert_eq!(stamp("20260928T174002"), Err(ParseError::TooShort));
    assert_eq!(stamp("20260928T174002Z-2"), Err(ParseError::TooLong));
    assert_eq!(stamp("20260931T174002Z"), Err(ParseError::OutOfRange));
    assert_eq!(stamp("20261328T174002Z"), Err(ParseError::OutOfRange));
}

#[test]
fn a_month_addition_stops_at_the_end_of_the_month() {
    for (from, months, to) in [
        ("2026-01-31", 1, "2026-02-28"),
        ("2028-01-31", 1, "2028-02-29"),
        ("2028-02-29", 12, "2029-02-28"),
        ("2026-12-31", 2, "2027-02-28"),
        ("2026-08-31", 1, "2026-09-30"),
        ("2026-12-01", 1, "2027-01-01"),
        ("2099-12-29", 2, "2100-02-28"),
    ] {
        assert_eq!(
            date(from).checked_add_months(Months::new(months)),
            Some(date(to))
        );
    }
    assert_eq!(NaiveDate::MAX.checked_add_months(Months::new(1)), None);
    assert_eq!(date("2028-03-01").pred_opt(), Some(date("2028-02-29")));
    assert_eq!(date("2100-03-01").pred_opt(), Some(date("2100-02-28")));
    assert_eq!(date("2026-02-10").with_day(29), None);
}

#[test]
fn durations_count_whole_units_toward_zero() {
    let almost_2_days = TimeDelta::days(2) - TimeDelta::nanoseconds(1);
    assert_eq!(almost_2_days.num_days(), 1);
    assert_eq!(almost_2_days.num_hours(), 47);
    assert_eq!(almost_2_days.num_minutes(), 2_879);
    assert_eq!(almost_2_days.num_seconds(), 172_799);
    let back = TimeDelta::zero() - TimeDelta::nanoseconds(1_500_000_000);
    assert_eq!(back.num_seconds(), -1);
    assert_eq!(back.to_std(), None);
    let std = std::time::Duration::from_millis(1_500);
    assert_eq!(TimeDelta::from(std).to_std(), Some(std));
}

#[test]
fn a_duration_moves_an_instant_over_a_leap_day() {
    let start = utc("2028-02-28T23:00:00Z");
    let end = start + TimeDelta::hours(25) * 2;
    assert_eq!(end, utc("2028-03-02T01:00:00Z"));
    assert_eq!(end - TimeDelta::hours(50), start);
    assert_eq!((end - start).num_days(), 2);
    assert_eq!((end.date_naive() - start.date_naive()).num_days(), 3);
}
