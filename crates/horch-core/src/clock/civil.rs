use std::fmt;
use std::ops::{Add, AddAssign, Mul, Sub};
use std::time::{SystemTime, UNIX_EPOCH};

use scan::Fields;

mod scan;
#[cfg(test)]
mod tests;

const NANOS_PER_SECOND: i128 = 1_000_000_000;
const SECONDS_PER_DAY: i64 = 86_400;
const FIRST_DAY: i64 = days_from_civil(-262_143, 1, 1);
const LAST_DAY: i64 = days_from_civil(262_142, 12, 31);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime<Tz> {
    nanos: i128,
    zone: Tz,
}

pub trait TimeZone: Copy {
    fn local_minus_utc(&self) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Utc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedOffset {
    seconds: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NaiveDate {
    days: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NaiveDateTime {
    seconds: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeDelta {
    nanos: i128,
}

pub type Duration = TimeDelta;

#[derive(Debug, Clone, Copy)]
pub struct Months(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weekday {
    from_sunday: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondsFormat {
    Secs,
    Millis,
    Nanos,
    AutoSi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    TooShort,
    TooLong,
    Invalid,
    OutOfRange,
}

impl Utc {
    pub fn now() -> DateTime<Utc> {
        SystemTime::now().into()
    }
}

impl TimeZone for Utc {
    fn local_minus_utc(&self) -> i32 {
        0
    }
}

impl FixedOffset {
    pub fn east_opt(seconds: i32) -> Option<FixedOffset> {
        (i64::from(seconds.abs()) < SECONDS_PER_DAY).then_some(FixedOffset { seconds })
    }
}

impl fmt::Display for FixedOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&offset_suffix(self.seconds, false))
    }
}

impl TimeZone for FixedOffset {
    fn local_minus_utc(&self) -> i32 {
        self.seconds
    }
}

impl DateTime<Utc> {
    pub const UNIX_EPOCH: DateTime<Utc> = DateTime {
        nanos: 0,
        zone: Utc,
    };

    pub fn from_timestamp(seconds: i64, nanos: u32) -> Option<DateTime<Utc>> {
        Self::from_nanos(i128::from(seconds) * NANOS_PER_SECOND + i128::from(nanos))
    }

    pub fn from_timestamp_millis(millis: i64) -> Option<DateTime<Utc>> {
        Self::from_nanos(i128::from(millis) * 1_000_000)
    }

    fn from_nanos(nanos: i128) -> Option<DateTime<Utc>> {
        let day = nanos.div_euclid(NANOS_PER_SECOND * i128::from(SECONDS_PER_DAY));
        (i128::from(FIRST_DAY)..=i128::from(LAST_DAY))
            .contains(&day)
            .then_some(DateTime { nanos, zone: Utc })
    }
}

impl DateTime<FixedOffset> {
    pub fn parse_from_rfc3339(raw: &str) -> Result<DateTime<FixedOffset>, ParseError> {
        let (fields, nanos, offset) = scan::rfc3339(raw)?;
        let zone = FixedOffset::east_opt(offset).ok_or(ParseError::OutOfRange)?;
        let seconds = fields.date_time()?.seconds - i64::from(offset);
        Ok(DateTime {
            nanos: i128::from(seconds) * NANOS_PER_SECOND + i128::from(nanos),
            zone,
        })
    }
}

impl<Tz: TimeZone> DateTime<Tz> {
    pub fn with_timezone<T: TimeZone>(&self, zone: &T) -> DateTime<T> {
        DateTime {
            nanos: self.nanos,
            zone: *zone,
        }
    }

    pub fn offset(&self) -> &Tz {
        &self.zone
    }

    pub fn timestamp(&self) -> i64 {
        self.nanos.div_euclid(NANOS_PER_SECOND) as i64
    }

    pub fn timestamp_millis(&self) -> i64 {
        self.nanos.div_euclid(1_000_000) as i64
    }

    pub fn date_naive(&self) -> NaiveDate {
        NaiveDate {
            days: self.local_seconds().div_euclid(SECONDS_PER_DAY),
        }
    }

    pub fn year(&self) -> i32 {
        self.date_naive().civil().0
    }

    pub fn month(&self) -> u32 {
        self.date_naive().civil().1
    }

    pub fn hour(&self) -> u32 {
        self.second_of_day() / 3600
    }

    pub fn weekday(&self) -> Weekday {
        self.date_naive().weekday()
    }

    pub fn format(&self, format: &str) -> String {
        let mut out = String::new();
        let mut codes = format.chars();
        while let Some(c) = codes.next() {
            if c == '%' {
                self.push_code(&mut out, codes.next());
            } else {
                out.push(c);
            }
        }
        out
    }

    pub fn to_rfc3339(&self) -> String {
        self.to_rfc3339_opts(SecondsFormat::AutoSi, false)
    }

    pub fn to_rfc3339_opts(&self, precision: SecondsFormat, use_z: bool) -> String {
        let mut out = self.format("%Y-%m-%dT%H:%M:%S");
        out.push_str(&self.fraction(precision));
        out.push_str(&offset_suffix(self.zone.local_minus_utc(), use_z));
        out
    }

    fn local_seconds(&self) -> i64 {
        self.timestamp() + i64::from(self.zone.local_minus_utc())
    }

    fn second_of_day(&self) -> u32 {
        self.local_seconds().rem_euclid(SECONDS_PER_DAY) as u32
    }

    fn push_code(&self, out: &mut String, code: Option<char>) {
        let (year, month, day) = self.date_naive().civil();
        let second = self.second_of_day();
        let two_digits = match code {
            Some('Y') if (0..=9999).contains(&year) => return out.push_str(&format!("{year:04}")),
            Some('Y') => return out.push_str(&format!("{year:+05}")),
            Some('a') => return out.push_str(self.weekday().short_name()),
            Some('m') => month,
            Some('d') => day,
            Some('H') => second / 3600,
            Some('M') => second / 60 % 60,
            Some('S') => second % 60,
            _ => scan::unsupported(code),
        };
        out.push_str(&format!("{two_digits:02}"));
    }

    fn fraction(&self, precision: SecondsFormat) -> String {
        let nanos = self.nanos.rem_euclid(NANOS_PER_SECOND);
        match precision {
            SecondsFormat::Secs => String::new(),
            SecondsFormat::Millis => format!(".{:03}", nanos / 1_000_000),
            SecondsFormat::Nanos => format!(".{nanos:09}"),
            SecondsFormat::AutoSi if nanos == 0 => String::new(),
            SecondsFormat::AutoSi if nanos % 1_000_000 == 0 => {
                format!(".{:03}", nanos / 1_000_000)
            }
            SecondsFormat::AutoSi if nanos % 1_000 == 0 => format!(".{:06}", nanos / 1_000),
            SecondsFormat::AutoSi => format!(".{nanos:09}"),
        }
    }
}

fn offset_suffix(offset: i32, use_z: bool) -> String {
    if use_z && offset == 0 {
        return "Z".to_string();
    }
    let sign = if offset < 0 { '-' } else { '+' };
    let minutes = ((offset.abs() + 30) / 60).min(24 * 60 - 1);
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

impl<Tz: TimeZone> fmt::Debug for DateTime<Tz> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_rfc3339_opts(SecondsFormat::AutoSi, true))
    }
}

impl From<SystemTime> for DateTime<Utc> {
    fn from(t: SystemTime) -> DateTime<Utc> {
        let nanos = match t.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        };
        Self::from_nanos(nanos).expect("a system time is in the range of DateTime")
    }
}

impl From<DateTime<Utc>> for SystemTime {
    fn from(t: DateTime<Utc>) -> SystemTime {
        let distance = |nanos| TimeDelta { nanos }.to_std();
        match distance(t.nanos) {
            Some(after) => UNIX_EPOCH + after,
            None => {
                UNIX_EPOCH - distance(-t.nanos).expect("a DateTime is in the range of Duration")
            }
        }
    }
}

impl Add<TimeDelta> for DateTime<Utc> {
    type Output = DateTime<Utc>;

    fn add(self, delta: TimeDelta) -> DateTime<Utc> {
        Self::from_nanos(self.nanos + delta.nanos).expect("the sum is in the range of DateTime")
    }
}

impl Add<std::time::Duration> for DateTime<Utc> {
    type Output = DateTime<Utc>;

    fn add(self, duration: std::time::Duration) -> DateTime<Utc> {
        self + TimeDelta::from(duration)
    }
}

impl AddAssign<TimeDelta> for DateTime<Utc> {
    fn add_assign(&mut self, delta: TimeDelta) {
        *self = *self + delta;
    }
}

impl Sub<TimeDelta> for DateTime<Utc> {
    type Output = DateTime<Utc>;

    fn sub(self, delta: TimeDelta) -> DateTime<Utc> {
        Self::from_nanos(self.nanos - delta.nanos)
            .expect("the difference is in the range of DateTime")
    }
}

impl Sub for DateTime<Utc> {
    type Output = TimeDelta;

    fn sub(self, earlier: DateTime<Utc>) -> TimeDelta {
        TimeDelta {
            nanos: self.nanos - earlier.nanos,
        }
    }
}

impl NaiveDate {
    pub const MAX: NaiveDate = NaiveDate { days: LAST_DAY };

    pub fn from_ymd_opt(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
        let days = days_from_civil(i64::from(year), i64::from(month), i64::from(day));
        let date = NaiveDate::in_range(days)?;
        (date.civil() == (year, month, day)).then_some(date)
    }

    pub fn parse_from_str(raw: &str, format: &str) -> Result<NaiveDate, ParseError> {
        Fields::parse(raw, format)?.date()
    }

    pub fn and_hms_opt(self, hour: u32, minute: u32, second: u32) -> Option<NaiveDateTime> {
        (hour < 24 && minute < 60 && second < 60).then(|| NaiveDateTime {
            seconds: self.days * SECONDS_PER_DAY + i64::from(hour * 3600 + minute * 60 + second),
        })
    }

    pub fn with_day(self, day: u32) -> Option<NaiveDate> {
        let (year, month, _) = self.civil();
        NaiveDate::from_ymd_opt(year, month, day)
    }

    pub fn pred_opt(self) -> Option<NaiveDate> {
        NaiveDate::in_range(self.days - 1)
    }

    pub fn checked_add_months(self, months: Months) -> Option<NaiveDate> {
        let (year, month, day) = self.civil();
        let month_index = i64::from(year) * 12 + i64::from(month - 1) + i64::from(months.0);
        let year = i32::try_from(month_index.div_euclid(12)).ok()?;
        let month = month_index.rem_euclid(12) as u32 + 1;
        (28..=day)
            .rev()
            .chain([day])
            .find_map(|day| NaiveDate::from_ymd_opt(year, month, day))
    }

    pub fn weekday(self) -> Weekday {
        Weekday {
            from_sunday: (self.days + 4).rem_euclid(7) as u32,
        }
    }

    pub fn format(self, format: &str) -> String {
        NaiveDateTime {
            seconds: self.days * SECONDS_PER_DAY,
        }
        .and_utc()
        .format(format)
    }

    fn in_range(days: i64) -> Option<NaiveDate> {
        (FIRST_DAY..=LAST_DAY)
            .contains(&days)
            .then_some(NaiveDate { days })
    }

    pub(super) fn civil(self) -> (i32, u32, u32) {
        let shifted = self.days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
        let month = (month_from_march + 2) % 12 + 1;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        (year as i32, month as u32, day as u32)
    }
}

const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year_from_march = if month <= 2 { year - 1 } else { year };
    let era = year_from_march.div_euclid(400);
    let year_of_era = year_from_march.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

impl Sub for NaiveDate {
    type Output = TimeDelta;

    fn sub(self, earlier: NaiveDate) -> TimeDelta {
        TimeDelta::days(self.days - earlier.days)
    }
}

impl NaiveDateTime {
    pub fn parse_from_str(raw: &str, format: &str) -> Result<NaiveDateTime, ParseError> {
        Fields::parse(raw, format)?.date_time()
    }

    pub fn and_utc(self) -> DateTime<Utc> {
        DateTime {
            nanos: i128::from(self.seconds) * NANOS_PER_SECOND,
            zone: Utc,
        }
    }
}

impl Months {
    pub fn new(months: u32) -> Months {
        Months(months)
    }
}

impl Weekday {
    pub fn num_days_from_sunday(self) -> u32 {
        self.from_sunday
    }

    fn short_name(self) -> &'static str {
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][self.from_sunday as usize]
    }
}

impl TimeDelta {
    pub const fn zero() -> TimeDelta {
        TimeDelta { nanos: 0 }
    }

    pub const fn nanoseconds(nanos: i64) -> TimeDelta {
        TimeDelta {
            nanos: nanos as i128,
        }
    }

    pub const fn milliseconds(millis: i64) -> TimeDelta {
        TimeDelta {
            nanos: millis as i128 * 1_000_000,
        }
    }

    pub const fn seconds(seconds: i64) -> TimeDelta {
        TimeDelta {
            nanos: seconds as i128 * NANOS_PER_SECOND,
        }
    }

    pub const fn minutes(minutes: i64) -> TimeDelta {
        TimeDelta {
            nanos: minutes as i128 * 60 * NANOS_PER_SECOND,
        }
    }

    pub const fn hours(hours: i64) -> TimeDelta {
        TimeDelta {
            nanos: hours as i128 * 3_600 * NANOS_PER_SECOND,
        }
    }

    pub const fn days(days: i64) -> TimeDelta {
        TimeDelta {
            nanos: days as i128 * SECONDS_PER_DAY as i128 * NANOS_PER_SECOND,
        }
    }

    pub fn abs(self) -> TimeDelta {
        TimeDelta {
            nanos: self.nanos.abs(),
        }
    }

    pub fn num_seconds(self) -> i64 {
        (self.nanos / NANOS_PER_SECOND) as i64
    }

    pub fn num_minutes(self) -> i64 {
        self.num_seconds() / 60
    }

    pub fn num_hours(self) -> i64 {
        self.num_seconds() / 3_600
    }

    pub fn num_days(self) -> i64 {
        self.num_seconds() / SECONDS_PER_DAY
    }

    pub fn to_std(self) -> Option<std::time::Duration> {
        let seconds = u64::try_from(self.nanos.div_euclid(NANOS_PER_SECOND)).ok()?;
        let nanos = self.nanos.rem_euclid(NANOS_PER_SECOND) as u32;
        Some(std::time::Duration::new(seconds, nanos))
    }
}

impl From<std::time::Duration> for TimeDelta {
    fn from(d: std::time::Duration) -> TimeDelta {
        TimeDelta {
            nanos: d.as_nanos() as i128,
        }
    }
}

impl Add for TimeDelta {
    type Output = TimeDelta;

    fn add(self, other: TimeDelta) -> TimeDelta {
        TimeDelta {
            nanos: self.nanos + other.nanos,
        }
    }
}

impl Sub for TimeDelta {
    type Output = TimeDelta;

    fn sub(self, other: TimeDelta) -> TimeDelta {
        TimeDelta {
            nanos: self.nanos - other.nanos,
        }
    }
}

impl Mul<i32> for TimeDelta {
    type Output = TimeDelta;

    fn mul(self, times: i32) -> TimeDelta {
        TimeDelta {
            nanos: self.nanos * i128::from(times),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ParseError::TooShort => "premature end of input",
            ParseError::TooLong => "trailing input",
            ParseError::Invalid => "input contains invalid characters",
            ParseError::OutOfRange => "input is out of range",
        })
    }
}

impl std::error::Error for ParseError {}
