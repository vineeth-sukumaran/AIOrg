//! What a tool says about itself: whether it is signed in, the plan, the
//! models it offers and how much of the plan is left.
//!
//! Nothing here is typed in by the customer or fixed in the app. Each
//! connector asks its own tool, and what a tool does not report is listed
//! as such rather than guessed.

use serde::{Deserialize, Serialize};

use super::ToolId;
use crate::ids;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// The name the tool accepts for its model option.
    pub id: String,
    /// The name the tool shows to people.
    pub name: String,
    pub description: Option<String>,
    /// The model the tool uses when none is chosen.
    pub is_default: bool,
}

/// One usage limit of a plan, as the tool reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub name: String,
    /// How much is left, 0 to 100.
    pub remaining_percent: Option<f64>,
    /// When the limit starts again, in seconds since 1970.
    pub resets_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Discovery {
    pub tool: ToolId,
    /// When the tool was asked, in seconds since 1970.
    pub at: u64,
    /// `None` when the tool does not say without running a session.
    pub signed_in: Option<bool>,
    /// The plan's name in the tool's own words.
    pub plan: Option<String>,
    /// Prepaid credits left, when the tool reports them.
    pub credits: Option<f64>,
    pub models: Vec<ModelInfo>,
    pub limits: Vec<Limit>,
    /// What this tool does not report, in words for the customer.
    pub not_reported: Vec<String>,
    /// Why the tool could not be asked, if it could not.
    pub problem: Option<String>,
}

impl Discovery {
    pub fn new(tool: ToolId) -> Discovery {
        Discovery {
            tool,
            at: ids::now(),
            signed_in: None,
            plan: None,
            credits: None,
            models: Vec::new(),
            limits: Vec::new(),
            not_reported: Vec::new(),
            problem: None,
        }
    }

    pub fn failed(tool: ToolId, problem: String) -> Discovery {
        Discovery {
            problem: Some(problem),
            ..Discovery::new(tool)
        }
    }
}

/// Reads a UTC time such as `2026-12-12T18:59:01Z` into seconds since
/// 1970. Returns `None` for anything else, and for the year 1970 itself,
/// which tools print when there is no time to report.
pub(crate) fn parse_utc(text: &str) -> Option<u64> {
    let text = text.trim().strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (year, month, day) = (d.next()??, d.next()??, d.next()??);
    let time = time.split('.').next()?;
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    let (hour, minute, second) = (t.next()??, t.next()??, t.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year <= 1970 {
        return None;
    }
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }

    // Days since 1970-01-01 for a date in the Gregorian calendar.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;

    u64::try_from(days * 86_400 + hour * 3_600 + minute * 60 + second).ok()
}

/// A name for a limit from the length of its window.
pub(crate) fn window_name(minutes: u64) -> String {
    match minutes {
        10_080 => "Weekly".to_string(),
        1_440 => "Daily".to_string(),
        300 => "Five hours".to_string(),
        m if m % 1_440 == 0 => format!("{} days", m / 1_440),
        m if m % 60 == 0 => format!("{} hours", m / 60),
        m => format!("{m} minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_utc_times() {
        assert_eq!(
            parse_utc("1970-01-02T00:00:00Z"),
            None,
            "1970 means no time"
        );
        assert_eq!(parse_utc("2000-01-01T00:00:00Z"), Some(946_684_800));
        assert_eq!(parse_utc("2024-02-29T12:30:15Z"), Some(1_709_209_815));
        assert_eq!(parse_utc("2026-12-12T18:59:01Z"), Some(1_797_101_941));
        assert_eq!(parse_utc("2026-12-12T18:59:01.250Z"), Some(1_797_101_941));
    }

    #[test]
    fn rejects_what_is_not_a_utc_time() {
        for text in [
            "",
            "tomorrow",
            "2026-12-12",
            "2026-13-01T00:00:00Z",
            "2026-12-12T18:59:01",
        ] {
            assert_eq!(parse_utc(text), None, "{text}");
        }
    }

    #[test]
    fn names_limits_by_their_window() {
        assert_eq!(window_name(10_080), "Weekly");
        assert_eq!(window_name(300), "Five hours");
        assert_eq!(window_name(2_880), "2 days");
        assert_eq!(window_name(180), "3 hours");
        assert_eq!(window_name(45), "45 minutes");
    }
}
