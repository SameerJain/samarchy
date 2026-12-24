//! The daily random theme: when it is due, and how its time is shown and typed.
use chrono::{NaiveDateTime, NaiveTime, TimeDelta, Timelike};
use serde_json::Value;

pub const ON: &str = "changeDaily";
pub const TIME: &str = "dailyMinute";
pub const LAST: &str = "lastDailyDate";

/// Minutes after midnight.
pub fn time(p: &Value) -> u32 {
    let minute = p[TIME].as_u64().unwrap_or_default();
    minute.min(24 * 60 - 1) as u32
}

/// A theme's day starts at the chosen time, not at midnight.
pub fn day(p: &Value, now: NaiveDateTime) -> String {
    let start = TimeDelta::minutes(time(p).into());
    (now - start).date().to_string()
}

pub fn due(p: &Value, now: NaiveDateTime) -> bool {
    p[ON] == true && p[LAST] != day(p, now)
}

pub fn clock(minute: u32) -> String {
    let time = NaiveTime::from_hms_opt(minute / 60, minute % 60, 0).unwrap_or_default();
    time.format("%-I:%M %p").to_string()
}

/// Reads times like 7 pm, 7:30PM and 19:30.
pub fn parse(text: &str) -> Option<u32> {
    let mut text = text.trim().to_uppercase().replace(' ', "");
    if !text.contains(':') {
        let hour = text.trim_end_matches(|c: char| !c.is_ascii_digit()).len();
        text.insert_str(hour, ":00");
    }
    ["%I:%M%p", "%H:%M"]
        .iter()
        .find_map(|format| NaiveTime::parse_from_str(&text, format).ok())
        .map(|time| time.hour() * 60 + time.minute())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(text: &str) -> NaiveDateTime {
        text.parse().unwrap()
    }

    #[test]
    fn changes_once_a_day_at_the_chosen_time() {
        let mut p = json!({"changeDaily": true, "dailyMinute": 18 * 60 + 30});
        p[LAST] = day(&p, at("2026-12-31T10:00:00")).into();
        assert!(!due(&p, at("2026-12-31T18:29:59")));
        assert!(due(&p, at("2026-12-31T18:30:00")));
        p[LAST] = day(&p, at("2026-12-31T18:30:00")).into();
        assert!(!due(&p, at("2027-01-01T18:29:59")));
        assert!(due(&p, at("2027-01-01T18:30:00")));
        // The PC was off for a while.
        assert!(due(&p, at("2027-01-05T09:00:00")));
        p[ON] = false.into();
        assert!(!due(&p, at("2027-01-05T09:00:00")));
    }

    #[test]
    fn settings_from_before_the_time_option_still_change_at_midnight() {
        let p = json!({"changeDaily": true, "lastDailyDate": "2026-12-31"});
        assert!(!due(&p, at("2026-12-31T23:59:59")));
        assert!(due(&p, at("2027-01-01T00:00:00")));
    }

    #[test]
    fn reads_the_times_people_type() {
        for (text, minute) in [
            ("7 pm", 1140),
            ("7:30PM", 1170),
            (" 19:30 ", 1170),
            ("7", 420),
            ("12 am", 0),
            ("12:05 PM", 725),
        ] {
            assert_eq!(parse(text), Some(minute), "{text}");
        }
        for text in ["", "25:00", "7:75", "soon", "13 pm"] {
            assert_eq!(parse(text), None, "{text}");
        }
        for minute in 0..24 * 60 {
            assert_eq!(parse(&clock(minute)), Some(minute));
        }
    }
}
