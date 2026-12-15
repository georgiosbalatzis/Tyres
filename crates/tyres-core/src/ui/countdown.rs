use chrono::DateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarEntry {
    pub name: &'static str,
    pub start: &'static str,
}

pub const CALENDAR: &[CalendarEntry] = &[
    CalendarEntry {
        name: "Australian GP",
        start: "2026-03-08T04:00:00Z",
    },
    CalendarEntry {
        name: "Chinese GP",
        start: "2026-03-15T07:00:00Z",
    },
    CalendarEntry {
        name: "Japanese GP",
        start: "2026-03-29T05:00:00Z",
    },
    CalendarEntry {
        name: "Miami GP",
        start: "2026-05-03T20:00:00Z",
    },
    CalendarEntry {
        name: "Canadian GP",
        start: "2026-05-24T20:00:00Z",
    },
    CalendarEntry {
        name: "Monaco GP",
        start: "2026-06-07T13:00:00Z",
    },
    CalendarEntry {
        name: "Catalunya GP",
        start: "2026-06-14T13:00:00Z",
    },
    CalendarEntry {
        name: "Austrian GP",
        start: "2026-06-28T13:00:00Z",
    },
    CalendarEntry {
        name: "British GP",
        start: "2026-07-05T14:00:00Z",
    },
    CalendarEntry {
        name: "Belgian GP",
        start: "2026-07-19T13:00:00Z",
    },
    CalendarEntry {
        name: "Hungarian GP",
        start: "2026-07-26T13:00:00Z",
    },
    CalendarEntry {
        name: "Dutch GP",
        start: "2026-08-23T13:00:00Z",
    },
    CalendarEntry {
        name: "Italian GP",
        start: "2026-09-06T13:00:00Z",
    },
    CalendarEntry {
        name: "Spanish GP",
        start: "2026-09-13T13:00:00Z",
    },
    CalendarEntry {
        name: "Azerbaijan GP",
        start: "2026-09-26T11:00:00Z",
    },
    CalendarEntry {
        name: "Bahrain GP in Malaysia",
        start: "2026-10-04T07:00:00Z",
    },
    CalendarEntry {
        name: "Singapore GP",
        start: "2026-10-11T12:00:00Z",
    },
    CalendarEntry {
        name: "US GP",
        start: "2026-10-25T20:00:00Z",
    },
    CalendarEntry {
        name: "Mexico City GP",
        start: "2026-11-01T20:00:00Z",
    },
    CalendarEntry {
        name: "São Paulo GP",
        start: "2026-11-08T17:00:00Z",
    },
    CalendarEntry {
        name: "Las Vegas GP",
        start: "2026-11-22T04:00:00Z",
    },
    CalendarEntry {
        name: "Qatar GP",
        start: "2026-11-29T16:00:00Z",
    },
    CalendarEntry {
        name: "Abu Dhabi GP",
        start: "2026-12-06T13:00:00Z",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpcomingRace {
    pub name: &'static str,
    pub start_ms: i64,
}

/// The earliest race that has not started yet, or None once the calendar has run out.
pub fn next_race(now_ms: i64, calendar: &[CalendarEntry]) -> Option<UpcomingRace> {
    let mut upcoming: Vec<UpcomingRace> = calendar
        .iter()
        .filter_map(|e| {
            let start_ms = DateTime::parse_from_rfc3339(e.start)
                .ok()?
                .timestamp_millis();
            if start_ms > now_ms {
                Some(UpcomingRace {
                    name: e.name,
                    start_ms,
                })
            } else {
                None
            }
        })
        .collect();
    upcoming.sort_by_key(|r| r.start_ms);
    upcoming.into_iter().next()
}

/// "6d 0h 36m", as the site's masthead shows it.
pub fn format_countdown(ms: i64) -> String {
    let total_minutes = (ms / 60_000).max(0);
    let days = total_minutes / 1440;
    let hours = (total_minutes % 1440) / 60;
    let mins = total_minutes % 60;
    format!("{days}d {hours}h {mins}m")
}
