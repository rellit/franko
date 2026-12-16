//! Datumsangaben für Liste und Mailkopf, in der Zeitzone des Systems und der Sprache der
//! Oberfläche.
//!
//! Liste: heute die Uhrzeit, gestern „Gestern“, in den letzten sechs Tagen der Wochentag, im
//! laufenden Jahr Tag und Monat, sonst das volle Datum. Mailkopf: „Heute, 09:15“,
//! „Gestern, 16:40“, sonst „Mo, 12.03.2025, 09:15“. Englisch entsprechend „Yesterday“, „Mon“,
//! „12 Mar“, „12 Mar 25“ bzw. „Today, 09:15“, „Mon, 12 Mar 2025, 09:15“ (24-Stunden-Uhr).

use franko_core::i18n::{Lang, current};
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

/// Kurzer Wochentag: „Mo“ bzw. „Mon“.
pub fn weekday(lang: Lang, day: Weekday) -> &'static str {
    match (lang, day) {
        (Lang::De, Weekday::Monday) => "Mo",
        (Lang::De, Weekday::Tuesday) => "Di",
        (Lang::De, Weekday::Wednesday) => "Mi",
        (Lang::De, Weekday::Thursday) => "Do",
        (Lang::De, Weekday::Friday) => "Fr",
        (Lang::De, Weekday::Saturday) => "Sa",
        (Lang::De, Weekday::Sunday) => "So",
        (Lang::En, Weekday::Monday) => "Mon",
        (Lang::En, Weekday::Tuesday) => "Tue",
        (Lang::En, Weekday::Wednesday) => "Wed",
        (Lang::En, Weekday::Thursday) => "Thu",
        (Lang::En, Weekday::Friday) => "Fri",
        (Lang::En, Weekday::Saturday) => "Sat",
        (Lang::En, Weekday::Sunday) => "Sun",
    }
}

/// Kurzer englischer Monatsname („Mar“).
pub fn month_en(month: i8) -> &'static str {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    usize::try_from(month - 1)
        .ok()
        .and_then(|i| MONTHS.get(i))
        .copied()
        .unwrap_or("")
}

/// Tag mit Monat und Jahr: „12.03.2025“ bzw. „12 Mar 2025“.
pub fn day_month_year(lang: Lang, at: &ZonedDateTime) -> String {
    match lang {
        Lang::De => format!("{:02}.{:02}.{}", at.day(), at.month(), at.year()),
        Lang::En => format!("{} {} {}", at.day(), month_en(at.month()), at.year()),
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
    list_date_in(current(), ts, now)
}

/// Wie [`list_date`], in einer bestimmten Sprache.
pub fn list_date_in(lang: Lang, ts: i64, now: &ZonedDateTime) -> String {
    let Some(at) = zoned(ts, now) else {
        return String::new();
    };
    let days = days_between(at.date(), now.date());
    let this_year = at.year() == now.year() && days > 0;
    match (lang, days) {
        (_, 0) => format!("{:02}:{:02}", at.hour(), at.minute()),
        (Lang::De, 1) => "Gestern".to_owned(),
        (Lang::En, 1) => "Yesterday".to_owned(),
        (_, 2..=6) => weekday(lang, at.weekday()).to_owned(),
        (Lang::De, _) if this_year => format!("{:02}.{:02}.", at.day(), at.month()),
        (Lang::En, _) if this_year => format!("{} {}", at.day(), month_en(at.month())),
        (Lang::De, _) => format!(
            "{:02}.{:02}.{:02}",
            at.day(),
            at.month(),
            at.year().rem_euclid(100)
        ),
        (Lang::En, _) => format!(
            "{} {} {:02}",
            at.day(),
            month_en(at.month()),
            at.year().rem_euclid(100)
        ),
    }
}

/// Langform für den Mailkopf.
pub fn full_date(ts: i64, now: &ZonedDateTime) -> String {
    full_date_in(current(), ts, now)
}

/// Wie [`full_date`], in einer bestimmten Sprache.
pub fn full_date_in(lang: Lang, ts: i64, now: &ZonedDateTime) -> String {
    let Some(at) = zoned(ts, now) else {
        return String::new();
    };
    let time = format!("{:02}:{:02}", at.hour(), at.minute());
    match (lang, days_between(at.date(), now.date())) {
        (Lang::De, 0) => format!("Heute, {time}"),
        (Lang::De, 1) => format!("Gestern, {time}"),
        (Lang::En, 0) => format!("Today, {time}"),
        (Lang::En, 1) => format!("Yesterday, {time}"),
        _ => format!(
            "{}, {}, {time}",
            weekday(lang, at.weekday()),
            day_month_year(lang, &at)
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
    fn english_list_dates() {
        let now = fixed(NOW);
        let en = |ts| list_date_in(Lang::En, ts, &now);
        assert_eq!(en(NOW - 45 * 60), "09:15");
        assert_eq!(en(NOW - 86_400), "Yesterday");
        assert_eq!(en(NOW - 2 * 86_400), "Mon");
        assert_eq!(en(NOW - 6 * 86_400), "Thu");
        assert_eq!(en(NOW - 30 * 86_400), "16 Nov");
        assert_eq!(en(NOW - 45 * 86_400), "1 Nov");
        assert_eq!(en(NOW - 400 * 86_400), "11 Nov 25");
        assert_eq!(en(NOW + 2 * 86_400), "18 Dec 26");
        // Nachmittags bleibt es bei der 24-Stunden-Uhr.
        assert_eq!(en(NOW + 6 * 3600), "16:00");
    }

    #[test]
    fn english_full_dates() {
        let now = fixed(NOW);
        let en = |ts| full_date_in(Lang::En, ts, &now);
        assert_eq!(en(NOW - 45 * 60), "Today, 09:15");
        assert_eq!(en(NOW - 86_400 + 3600), "Yesterday, 11:00");
        assert_eq!(en(NOW - 2 * 86_400), "Mon, 14 Dec 2026, 10:00");
        assert_eq!(en(NOW - 400 * 86_400), "Tue, 11 Nov 2025, 10:00");
        assert_eq!(en(NOW + 6 * 3600 + 40 * 60), "Today, 16:40");
    }

    #[test]
    fn month_names() {
        assert_eq!(month_en(1), "Jan");
        assert_eq!(month_en(12), "Dec");
        assert_eq!(month_en(0), "");
        assert_eq!(month_en(13), "");
    }

    #[test]
    fn out_of_range_is_empty() {
        let now = fixed(NOW);
        assert_eq!(list_date(i64::MAX, &now), "");
        assert_eq!(full_date(i64::MIN, &now), "");
        assert_eq!(list_date_in(Lang::En, i64::MAX, &now), "");
        assert_eq!(full_date_in(Lang::En, i64::MIN, &now), "");
    }
}
