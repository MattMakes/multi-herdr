use super::{NaiveDate, NaiveDateTime, ParseError};

pub(super) fn rfc3339(raw: &str) -> Result<(Fields, u32, i32), ParseError> {
    if raw.len() < "2026-01-01T00:00:00".len() {
        return Err(ParseError::TooShort);
    }
    let mut scanner = Scanner { rest: raw };
    let year = scanner.number(4, 4)? as i32;
    scanner.literal('-')?;
    let month = scanner.number(2, 2)? as u32;
    scanner.literal('-')?;
    let day = scanner.number(2, 2)? as u32;
    let midnight = Fields {
        year,
        month,
        day,
        ..Fields::default()
    };
    midnight.date()?;
    scanner.one_of(&['T', 't', ' '])?;
    let hour = scanner.number(2, 2)? as u32;
    scanner.literal(':')?;
    let minute = scanner.number(2, 2)? as u32;
    scanner.literal(':')?;
    let second = scanner.number(2, 2)? as u32;
    let fields = Fields {
        hour,
        minute,
        second,
        ..midnight
    };
    let nanos = scanner.fraction()?;
    fields.date_time()?;
    let offset = scanner.offset()?;
    scanner.end()?;
    Ok((fields, nanos, offset))
}

pub(super) fn unsupported(code: Option<char>) -> ! {
    panic!(
        "the time format code %{} is not supported",
        code.map(String::from).unwrap_or_default()
    )
}

pub(super) struct Fields {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

impl Default for Fields {
    fn default() -> Fields {
        Fields {
            year: 1970,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
        }
    }
}

impl Fields {
    pub(super) fn parse(raw: &str, format: &str) -> Result<Fields, ParseError> {
        let mut scanner = Scanner { rest: raw };
        let mut fields = Fields::default();
        let mut codes = format.chars();
        while let Some(c) = codes.next() {
            if c != '%' {
                scanner.literal(c)?;
                continue;
            }
            match codes.next() {
                Some('Y') => fields.year = scanner.year()?,
                Some('m') => fields.month = scanner.up_to_two_digits(1, 12)?,
                Some('d') => fields.day = scanner.up_to_two_digits(1, 31)?,
                Some('H') => fields.hour = scanner.up_to_two_digits(0, 23)?,
                Some('M') => fields.minute = scanner.up_to_two_digits(0, 59)?,
                Some('S') => fields.second = scanner.up_to_two_digits(0, 60)?,
                code => unsupported(code),
            }
        }
        scanner.end()?;
        Ok(fields)
    }

    pub(super) fn date(&self) -> Result<NaiveDate, ParseError> {
        NaiveDate::from_ymd_opt(self.year, self.month, self.day).ok_or(ParseError::OutOfRange)
    }

    pub(super) fn date_time(&self) -> Result<NaiveDateTime, ParseError> {
        let leap_second = self.second == 60;
        let mut time = self
            .date()?
            .and_hms_opt(self.hour, self.minute, self.second - u32::from(leap_second))
            .ok_or(ParseError::OutOfRange)?;
        time.seconds += i64::from(leap_second);
        Ok(time)
    }
}

struct Scanner<'a> {
    rest: &'a str,
}

impl Scanner<'_> {
    fn year(&mut self) -> Result<i32, ParseError> {
        self.rest = self.rest.trim_start();
        let sign = self.rest.chars().next().filter(|c| "+-".contains(*c));
        let year = match sign {
            Some(sign) => {
                self.literal(sign)?;
                let year = self.number(1, usize::MAX)?;
                if sign == '-' {
                    -year
                } else {
                    year
                }
            }
            None => self.number(1, 4)?,
        };
        i32::try_from(year).map_err(|_| ParseError::OutOfRange)
    }

    fn up_to_two_digits(&mut self, low: u32, high: u32) -> Result<u32, ParseError> {
        self.rest = self.rest.trim_start();
        let n = self.number(1, 2)? as u32;
        if (low..=high).contains(&n) {
            Ok(n)
        } else {
            Err(ParseError::OutOfRange)
        }
    }

    fn number(&mut self, min: usize, max: usize) -> Result<i64, ParseError> {
        if self.rest.len() < min {
            return Err(ParseError::TooShort);
        }
        let digits = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits < min {
            return Err(ParseError::Invalid);
        }
        let (number, rest) = self.rest.split_at(digits.min(max));
        self.rest = rest;
        number.parse().map_err(|_| ParseError::OutOfRange)
    }

    fn literal(&mut self, expected: char) -> Result<(), ParseError> {
        self.one_of(&[expected]).map(|_| ())
    }

    fn one_of(&mut self, expected: &[char]) -> Result<char, ParseError> {
        let found = self.rest.chars().next().ok_or(ParseError::TooShort)?;
        self.rest = self
            .rest
            .strip_prefix(expected)
            .ok_or(ParseError::Invalid)?;
        Ok(found)
    }

    fn fraction(&mut self) -> Result<u32, ParseError> {
        let Some(rest) = self.rest.strip_prefix('.') else {
            return Ok(0);
        };
        self.rest = rest;
        let value = self.number(1, 9)?;
        let missing_digits = 9 - (rest.len() - self.rest.len());
        self.rest = self.rest.trim_start_matches(|c: char| c.is_ascii_digit());
        Ok(value as u32 * 10_u32.pow(missing_digits as u32))
    }

    fn offset(&mut self) -> Result<i32, ParseError> {
        let sign = self.one_of(&['Z', 'z', '+', '-', '\u{2212}'])?;
        if "Zz".contains(sign) {
            return Ok(0);
        }
        let hours = self.number(2, 2)? as i32;
        self.literal(':')?;
        let minutes = self.number(2, 2)? as i32;
        if minutes > 59 {
            return Err(ParseError::OutOfRange);
        }
        let seconds = hours * 3600 + minutes * 60;
        Ok(if sign == '+' { seconds } else { -seconds })
    }

    fn end(&self) -> Result<(), ParseError> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(ParseError::TooLong)
        }
    }
}
