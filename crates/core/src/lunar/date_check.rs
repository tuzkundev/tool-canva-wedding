//! Customers often write "19/12/2026 ( 11/11 Bính Ngọ )". This finds such pairs and warns when the
//! lunar date they wrote does not match the Vietnamese calendar, so a wrong date is not printed.
use super::calendar::solar_to_lunar;
use regex::Regex;
use std::sync::LazyLock;

static SOLAR_WITH_LUNAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)([0-9]{1,2})[/.-]([0-9]{1,2})[/.-]([0-9]{4})\s*\(\s*(?:ngày\s*)?(?:âm\s*(?:lịch)?\s*:?\s*)?([0-9]{1,2})[/.-]([0-9]{1,2})")
        .expect("valid regex")
});

/// One Vietnamese warning per distinct wrong "solar (lunar)" pair, in order of first mention.
pub fn find_lunar_mismatches(content: &str) -> Vec<String> {
    let mut warnings: Vec<String> = Vec::new();
    for caps in SOLAR_WITH_LUNAR.captures_iter(content) {
        let num = |i: usize| caps[i].parse::<i32>().unwrap_or(0);
        let (d, m, y, ld, lm) = (num(1), num(2), num(3), num(4), num(5));
        if d == 0 || m == 0 || m > 12 || d > 31 {
            continue;
        }
        let lunar = solar_to_lunar(d, m, y);
        if lunar.day != ld || lunar.month != lm {
            let warning = format!(
                "Khách ghi {d}/{m}/{y} là {ld}/{lm} âm lịch, nhưng theo lịch âm Việt Nam ngày đó là {}/{}{} năm {}. Hãy hỏi lại khách.",
                lunar.day,
                lunar.month,
                if lunar.leap { " nhuận" } else { "" },
                lunar.year_name
            );
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
    }
    warnings
}
