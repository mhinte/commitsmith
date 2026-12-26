//! Today's date, as `YYYY-MM-DD`, for the changelog heading.
//!
//! No date crate for one line: days since the Unix epoch are turned into a civil
//! date with the algorithm Howard Hinnant published, which is exact for every
//! date this program will ever see. UTC, like V1.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn today() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    civil_from_days((seconds / 86_400) as i64)
}

/// `days` after 1970-01-01 as `YYYY-MM-DD`.
pub fn civil_from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::civil_from_days;

    fn round_trip(date: &str) -> String {
        let (year, month, day) = (
            date[0..4].parse::<i64>().unwrap(),
            date[5..7].parse::<i64>().unwrap(),
            date[8..10].parse::<i64>().unwrap(),
        );
        let y = if month <= 2 { year - 1 } else { year };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = if month > 2 { month - 3 } else { month + 9 };
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        civil_from_days(days)
    }

    #[test]
    fn the_epoch_and_a_known_day_come_out_right() {
        assert_eq!(civil_from_days(0), "1970-01-01");
        assert_eq!(civil_from_days(1), "1970-01-02");
        assert_eq!(civil_from_days(19_668), "2023-11-07");
        assert_eq!(civil_from_days(20_813), "2026-12-26");
    }

    #[test]
    fn leap_days_and_centuries_round_trip() {
        for date in ["2000-02-29", "2024-02-29", "2026-12-26", "1999-12-31"] {
            assert_eq!(round_trip(date), date);
        }
    }
}
