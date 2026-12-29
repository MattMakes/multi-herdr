use super::civil::{DateTime, FixedOffset, Utc};

pub fn in_local_zone(t: DateTime<Utc>) -> DateTime<FixedOffset> {
    let zone = FixedOffset::east_opt(offset_seconds(t))
        .expect("a system time zone is less than 24 hours from UTC");
    t.with_timezone(&zone)
}

#[cfg(unix)]
fn offset_seconds(t: DateTime<Utc>) -> i32 {
    let seconds = t.timestamp() as libc::time_t;
    // SAFETY: `tm` is plain data, and an all-zero value is valid.
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `seconds` is live to read and `local` is live to fill.
    let filled = unsafe { libc::localtime_r(&seconds, &mut local) };
    if filled.is_null() {
        0
    } else {
        local.tm_gmtoff as i32
    }
}

#[cfg(windows)]
fn offset_seconds(t: DateTime<Utc>) -> i32 {
    use super::civil::NaiveDate;
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

    let (year, month, day) = t.date_naive().civil();
    let second = t.timestamp().rem_euclid(86_400);
    let utc = SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDay: day as u16,
        wHour: (second / 3600) as u16,
        wMinute: (second / 60 % 60) as u16,
        wSecond: (second % 60) as u16,
        ..Default::default()
    };
    let mut local = SYSTEMTIME::default();
    // SAFETY: a null zone is allowed; `utc` is live to read and `local` is live to fill.
    let converted = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) };
    let read = || {
        NaiveDate::from_ymd_opt(local.wYear.into(), local.wMonth.into(), local.wDay.into())?
            .and_hms_opt(
                local.wHour.into(),
                local.wMinute.into(),
                local.wSecond.into(),
            )
    };
    match read().filter(|_| converted != 0) {
        Some(local) => (local.and_utc().timestamp() - t.timestamp()) as i32,
        None => 0,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_time_takes_the_offset_of_the_zone_on_its_own_day() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact"])
            .arg("clock::local::tests::in_new_york")
            .env("TZ", "EST5EDT,M3.2.0,M11.1.0")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
    }

    #[test]
    #[ignore = "a_time_takes_the_offset_of_the_zone_on_its_own_day runs it with TZ set"]
    fn in_new_york() {
        for (utc, local) in [
            ("2026-07-01T02:30:00Z", "2026-06-30T22:30:00-04:00"),
            ("2026-12-01T02:30:00Z", "2026-11-30T21:30:00-05:00"),
        ] {
            let t = in_local_zone(crate::clock::parse(utc).unwrap());
            assert_eq!(t.to_rfc3339(), local);
        }
    }
}
