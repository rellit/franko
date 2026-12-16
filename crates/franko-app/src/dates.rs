//! Datumsangaben für Liste und Mailkopf, in der Zeitzone des Systems.
//!
//! Liste: heute die Uhrzeit, gestern „Gestern“, in den letzten sechs Tagen der Wochentag, im
//! laufenden Jahr Tag und Monat, sonst das volle Datum. Mailkopf: „Heute, 09:15“,
//! „Gestern, 16:40“, sonst „Mo, 12.03.2025, 09:15“.

use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// Jetzt in der Zeitzone des Systems.
pub fn now() -> ZonedDateTime {
    ZonedDateTime::now()
}

fn zoned(ts: i64, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    Timestamp::from_second(ts)
        .ok()
        .map(|t| t.to_zoned_datetime(now.time_zone().clone()))
}

fn weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "Mo",
        Weekday::Tuesday => "Di",
        Weekday::Wednesday => "Mi",
        Weekday::Thursday => "Do",
        Weekday::Friday => "Fr",
        Weekday::Saturday => "Sa",
        Weekday::Sunday => "So",
    }
}

/// Tage zwischen zwei Kalendertagen (`later` − `earlier`).
fn days_between(earlier: Date, later: Date) -> i64 {
    earlier
        .until(later)
        .map(|span| i64::from(span.get_days()))
        .unwrap_or(i64::MAX)
}

/// Kurzform für die Liste.
pub fn list_date(ts: i64, now: &ZonedDateTime) -> String {
    let Some(at) = zoned(ts, now) else {
        return String::new();
    };
    let days = days_between(at.date(), now.date());
    match days {
        0 => format!("{:02}:{:02}", at.hour(), at.minute()),
        1 => "Gestern".to_owned(),
        2..=6 => weekday(at.weekday()).to_owned(),
        _ if at.year() == now.year() && days > 0 => {
            format!("{:02}.{:02}.", at.day(), at.month())
        }
        _ => format!(
            "{:02}.{:02}.{:02}",
            at.day(),
            at.month(),
            at.year().rem_euclid(100)
        ),
    }
}

/// Langform für den Mailkopf.
pub fn full_date(ts: i64, now: &ZonedDateTime) -> String {
    let Some(at) = zoned(ts, now) else {
        return String::new();
    };
    let time = format!("{:02}:{:02}", at.hour(), at.minute());
    match days_between(at.date(), now.date()) {
        0 => format!("Heute, {time}"),
        1 => format!("Gestern, {time}"),
        _ => format!(
            "{}, {:02}.{:02}.{}, {time}",
            weekday(at.weekday()),
            at.day(),
            at.month(),
            at.year()
        ),
    }
}

/// Fester Zeitpunkt in Europa/Berlin – für Tests und Screenshots.
pub fn fixed(ts: i64) -> ZonedDateTime {
    let tz = TimeZone::get("Europe/Berlin").unwrap_or(TimeZone::UTC);
    Timestamp::from_second(ts)
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(tz)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mittwoch, 16.12.2026, 10:00 MEZ.
    const NOW: i64 = 1_797_411_600;

    #[test]
    fn list_dates_get_shorter_when_recent() {
        let now = fixed(NOW);
        assert_eq!(now.weekday(), Weekday::Wednesday);
        assert_eq!(list_date(NOW - 45 * 60, &now), "09:15");
        assert_eq!(list_date(NOW - 86_400, &now), "Gestern");
        assert_eq!(list_date(NOW - 2 * 86_400, &now), "Mo");
        assert_eq!(list_date(NOW - 6 * 86_400, &now), "Do");
        assert_eq!(list_date(NOW - 30 * 86_400, &now), "16.11.");
        assert_eq!(list_date(NOW - 400 * 86_400, &now), "11.11.25");
        // Zukunft (falsch gehende Uhr beim Absender): volles Datum.
        assert_eq!(list_date(NOW + 2 * 86_400, &now), "18.12.26");
    }

    #[test]
    fn full_dates_name_the_day() {
        let now = fixed(NOW);
        assert_eq!(full_date(NOW - 45 * 60, &now), "Heute, 09:15");
        assert_eq!(full_date(NOW - 86_400 + 3600, &now), "Gestern, 11:00");
        assert_eq!(full_date(NOW - 2 * 86_400, &now), "Mo, 14.12.2026, 10:00");
    }

    #[test]
    fn out_of_range_is_empty() {
        let now = fixed(NOW);
        assert_eq!(list_date(i64::MAX, &now), "");
        assert_eq!(full_date(i64::MIN, &now), "");
    }
}
