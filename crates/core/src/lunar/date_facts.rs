//! Computed facts for every solar date mentioned by the customer, so the AI copies weekday and lunar
//! date from code instead of calculating them (it gets them wrong).
use super::calendar::{format_lunar, solar_to_lunar, valid_date, weekday_name};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

// ASCII digits and word boundaries, as in the JavaScript original.
static SOLAR_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u:\b)([0-9]{1,2})[/.-]([0-9]{1,2})[/.-]([0-9]{4})(?-u:\b)").expect("valid regex"));

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateFact {
    pub solar: String,
    pub iso: String,
    pub weekday: String,
    pub lunar: String,
}

/// One fact per distinct valid solar date (D/M/YYYY, D.M.YYYY or D-M-YYYY), in order of first mention.
pub fn find_date_facts(content: &str) -> Vec<DateFact> {
    let mut facts: Vec<DateFact> = Vec::new();
    for caps in SOLAR_DATE.captures_iter(content) {
        let (Ok(d), Ok(m), Ok(y)) = (caps[1].parse::<u32>(), caps[2].parse::<u32>(), caps[3].parse::<i32>()) else { continue };
        let Some(date) = valid_date(y, m, d) else { continue };
        let iso = format!("{y}-{m:02}-{d:02}");
        if facts.iter().any(|f| f.iso == iso) {
            continue;
        }
        let lunar = solar_to_lunar(d as i32, m as i32, y);
        facts.push(DateFact {
            solar: format!("{d:02}/{m:02}/{y}"),
            iso,
            weekday: weekday_name(date).to_string(),
            lunar: format_lunar(&lunar),
        });
    }
    facts
}
