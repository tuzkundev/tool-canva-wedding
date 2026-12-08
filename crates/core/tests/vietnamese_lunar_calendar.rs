use wedding_core::lunar::calendar::{LunarDate, format_lunar_from_iso, solar_to_lunar};

fn lunar(iso: &str) -> LunarDate {
    let parts: Vec<i32> = iso.split('-').map(|p| p.parse().expect("test date")).collect();
    solar_to_lunar(parts[2], parts[1], parts[0])
}

fn date(day: i32, month: i32, year: i32, leap: bool, year_name: &str) -> LunarDate {
    LunarDate { day, month, year, leap, year_name: year_name.to_string() }
}

#[test]
fn tet_dates_match_the_vietnamese_calendar() {
    assert_eq!(lunar("2024-02-10"), date(1, 1, 2024, false, "Giáp Thìn"));
    assert_eq!(lunar("2025-01-29"), date(1, 1, 2025, false, "Ất Tỵ"));
    assert_eq!(lunar("2026-02-17"), date(1, 1, 2026, false, "Bính Ngọ"));
    assert_eq!(lunar("2027-02-06"), date(1, 1, 2027, false, "Đinh Mùi"));
}

#[test]
fn tet_1985_follows_utc7_unlike_the_chinese_calendar() {
    assert_eq!(lunar("1985-01-21"), date(1, 1, 1985, false, "Ất Sửu"));
}

#[test]
fn leap_month_is_detected_2023_has_leap_month_2() {
    assert_eq!(lunar("2023-03-22"), date(1, 2, 2023, true, "Quý Mão"));
    assert_eq!(lunar("2023-02-20"), date(1, 2, 2023, false, "Quý Mão"));
}

#[test]
fn dates_late_in_the_solar_year_can_belong_to_the_previous_lunar_year() {
    // 2026-01-10 is still in lunar year Ất Tỵ (Tết 2026 is 17 Feb).
    let result = lunar("2026-01-10");
    assert_eq!(result.year, 2025);
    assert_eq!(result.month, 11);
}

#[test]
fn formats_iso_dates_as_vietnamese_lunar_text() {
    assert_eq!(format_lunar_from_iso("2026-02-17").as_deref(), Some("ngày 01 tháng 01 năm Bính Ngọ"));
    assert_eq!(format_lunar_from_iso("2023-03-22").as_deref(), Some("ngày 01 tháng 02 nhuận năm Quý Mão"));
    assert_eq!(format_lunar_from_iso("2026-02-30"), None);
    assert_eq!(format_lunar_from_iso("20/12/2026"), None);
}
