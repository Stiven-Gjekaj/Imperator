//! Dates of PGN files.

const DAY: i64 = 86_400;

/// The seconds after 1970 for a date such as `2026.12.20` and a time such as
/// `18:30:00`. An unknown month or day is the first one. An unknown year gives
/// `None`.
pub fn read(date: &str, time: Option<&str>) -> Option<i64> {
    let mut parts = date.trim().split(['.', '-', '/']);
    let year: i64 = parts.next()?.parse().ok()?;
    let mut part = |most: i64| {
        let number = parts.next().and_then(|text| text.parse::<i64>().ok());
        number
            .filter(|number| (1..=most).contains(number))
            .unwrap_or(1)
    };
    let (month, day) = (part(12), part(31));
    if !(1..=9999).contains(&year) {
        return None;
    }
    let seconds = time.and_then(clock).unwrap_or(0);
    Some(days(year, month, day) * DAY + seconds)
}

fn clock(time: &str) -> Option<i64> {
    let mut parts = time.trim().split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute) = (parts.next()??, parts.next()??);
    let second = parts.next().flatten().unwrap_or(0);
    let good = (0..24).contains(&hour) && (0..60).contains(&minute) && (0..61).contains(&second);
    good.then_some(hour * 3600 + minute * 60 + second)
}

/// The date and the time in the form of a PGN file.
pub fn write(seconds: i64) -> (String, String) {
    let (year, month, day) = civil(seconds.div_euclid(DAY));
    let rest = seconds.rem_euclid(DAY);
    (
        format!("{year:04}.{month:02}.{day:02}"),
        format!("{:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60),
    )
}

/// The days after 1970. A year starts in March here, so that the day of a leap
/// year is the last one. An era is 400 years.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let day = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + year * 365 + year / 4 - year / 100 + day - 719_468
}

fn civil(days: i64) -> (i64, i64, i64) {
    let days = days.saturating_add(719_468);
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let first = (153 * month + 2) / 5;
    let civil = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(civil <= 2);
    (year, civil, day - first + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_date_and_a_time() {
        assert_eq!(read("1970.01.01", None), Some(0));
        assert_eq!(read("2000.03.01", Some("01:02:03")), Some(951_872_523));
        assert_eq!(read("2000.??.??", None), read("2000.01.01", None));
        assert_eq!(read("2000-01-01", Some("nonsense")), Some(946_684_800));
        assert_eq!(read("????.??.??", None), None);
        assert_eq!(read("", None), None);
    }

    #[test]
    fn writes_each_day_as_it_reads_it() {
        // From the year 1500 to the year 2500.
        for day in (-171_000..194_000).step_by(17) {
            let seconds = day * DAY + 45_296;
            let (date, time) = write(seconds);
            assert_eq!(time, "12:34:56");
            assert_eq!(read(&date, Some(&time)), Some(seconds), "{date}");
        }
        assert_eq!(write(951_782_400).0, "2000.02.29");
    }
}
