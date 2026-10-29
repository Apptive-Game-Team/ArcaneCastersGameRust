//! `java.time.Instant.toString()`, which is how Jackson writes an `Instant` when Spring Boot turns
//! timestamps off: ISO-8601 in UTC, with the fraction in groups of three digits and none at all
//! on a whole second.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn format_instant(time: SystemTime) -> String {
    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    format_epoch_duration(duration)
}

fn format_epoch_duration(duration: std::time::Duration) -> String {
    let seconds = duration.as_secs() as i64;
    let nanos = duration.subsec_nanos();
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let fraction = if nanos == 0 {
        String::new()
    } else if nanos % 1_000_000 == 0 {
        format!(".{:03}", nanos / 1_000_000)
    } else if nanos % 1_000 == 0 {
        format!(".{:06}", nanos / 1_000)
    } else {
        format!(".{nanos:09}")
    };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}{fraction}Z",
        second_of_day / 3600,
        second_of_day % 3600 / 60,
        second_of_day % 60
    )
}

// Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn matches_java_instant_to_string() {
        let at = |seconds: u64, nanos: u32| UNIX_EPOCH + Duration::new(seconds, nanos);
        assert_eq!(format_instant(at(0, 0)), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_instant(at(1_760_867_730, 123_000_000)),
            "2025-10-19T09:55:30.123Z"
        );
        assert_eq!(
            format_instant(at(1_760_867_730, 123_456_000)),
            "2025-10-19T09:55:30.123456Z"
        );
        assert_eq!(
            // SystemTime은 Windows에서 100ns 단위여서 1ns 포맷 계약은 순수 함수로 검사한다.
            format_epoch_duration(Duration::new(951_782_400, 1)),
            "2000-02-29T00:00:00.000000001Z"
        );
        assert_eq!(
            format_instant(at(951_782_400, 100)),
            "2000-02-29T00:00:00.000000100Z"
        );
    }
}
