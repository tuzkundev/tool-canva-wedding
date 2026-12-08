//! Solar -> Vietnamese lunar date conversion (Ho Ngoc Duc's astronomical algorithm).
//! Vietnam uses UTC+7, which occasionally gives different month starts than the Chinese (UTC+8) calendar.
use chrono::{Datelike, NaiveDate};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::sync::LazyLock;

pub const VIETNAM_TIMEZONE: f64 = 7.0;
const CAN: [&str; 10] = ["Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý"];
const CHI: [&str; 12] = ["Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi"];
/// Weekday names indexed from Sunday (0).
pub(crate) const WEEKDAYS: [&str; 7] = ["Chủ nhật", "Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LunarDate {
    pub day: i32,
    pub month: i32,
    pub year: i32,
    pub leap: bool,
    pub year_name: String,
}

fn jd_from_date(dd: f64, mm: f64, yy: f64) -> f64 {
    let a = ((14.0 - mm) / 12.0).floor();
    let y = yy + 4800.0 - a;
    let m = mm + 12.0 * a - 3.0;
    let mut jd = dd + ((153.0 * m + 2.0) / 5.0).floor() + 365.0 * y + (y / 4.0).floor() - (y / 100.0).floor() + (y / 400.0).floor() - 32045.0;
    if jd < 2299161.0 {
        jd = dd + ((153.0 * m + 2.0) / 5.0).floor() + 365.0 * y + (y / 4.0).floor() - 32083.0;
    }
    jd
}

fn new_moon(k: f64) -> f64 {
    let t = k / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = PI / 180.0;
    let mut jd1 = 2415020.75933 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3;
    jd1 += 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t2) * dr).sin();
    let m = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
    let mut c1 = (0.1734 - 0.000393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin();
    c1 = c1 - 0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin();
    c1 -= 0.0004 * (dr * 3.0 * mpr).sin();
    c1 = c1 + 0.0104 * (dr * 2.0 * f).sin() - 0.0051 * (dr * (m + mpr)).sin();
    c1 = c1 - 0.0074 * (dr * (m - mpr)).sin() + 0.0004 * (dr * (2.0 * f + m)).sin();
    c1 = c1 - 0.0004 * (dr * (2.0 * f - m)).sin() - 0.0006 * (dr * (2.0 * f + mpr)).sin();
    c1 = c1 + 0.001 * (dr * (2.0 * f - mpr)).sin() + 0.0005 * (dr * (2.0 * mpr + m)).sin();
    let deltat = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    jd1 + c1 - deltat
}

fn sun_longitude(jdn: f64) -> f64 {
    let t = (jdn - 2451545.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.5291 + 35999.0503 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
    let mut dl = (1.9146 - 0.004817 * t - 0.000014 * t2) * (dr * m).sin();
    dl += (0.019993 - 0.000101 * t) * (dr * 2.0 * m).sin() + 0.00029 * (dr * 3.0 * m).sin();
    let mut l = (l0 + dl) * dr;
    l -= PI * 2.0 * (l / (PI * 2.0)).floor();
    l
}

fn get_new_moon_day(k: f64, tz: f64) -> f64 {
    (new_moon(k) + 0.5 + tz / 24.0).floor()
}

fn get_sun_longitude(day_number: f64, tz: f64) -> f64 {
    (sun_longitude(day_number - 0.5 - tz / 24.0) / PI * 6.0).floor()
}

fn get_lunar_month11(yy: f64, tz: f64) -> f64 {
    let off = jd_from_date(31.0, 12.0, yy) - 2415021.0;
    let k = (off / 29.530588853).floor();
    let mut nm = get_new_moon_day(k, tz);
    if get_sun_longitude(nm, tz) >= 9.0 {
        nm = get_new_moon_day(k - 1.0, tz);
    }
    nm
}

fn get_leap_month_offset(a11: f64, tz: f64) -> f64 {
    let k = ((a11 - 2415021.076998695) / 29.530588853 + 0.5).floor();
    let mut i = 1.0;
    let mut arc = get_sun_longitude(get_new_moon_day(k + i, tz), tz);
    loop {
        let last = arc;
        i += 1.0;
        arc = get_sun_longitude(get_new_moon_day(k + i, tz), tz);
        if !(arc != last && i < 14.0) {
            break;
        }
    }
    i - 1.0
}

/// Can-Chi name of a lunar year, e.g. 2026 -> "Bính Ngọ".
pub fn lunar_year_name(year: i32) -> String {
    let can = CAN[(year + 6).rem_euclid(10) as usize];
    let chi = CHI[(year + 8).rem_euclid(12) as usize];
    format!("{can} {chi}")
}

/// Converts a solar date to the Vietnamese lunar calendar (UTC+7).
pub fn solar_to_lunar(dd: i32, mm: i32, yy: i32) -> LunarDate {
    solar_to_lunar_tz(dd, mm, yy, VIETNAM_TIMEZONE)
}

pub fn solar_to_lunar_tz(dd: i32, mm: i32, yy: i32, tz: f64) -> LunarDate {
    let yy_f = f64::from(yy);
    let day_number = jd_from_date(f64::from(dd), f64::from(mm), yy_f);
    let k = ((day_number - 2415021.076998695) / 29.530588853).floor();
    let mut month_start = get_new_moon_day(k + 1.0, tz);
    if month_start > day_number {
        month_start = get_new_moon_day(k, tz);
    }
    let mut a11 = get_lunar_month11(yy_f, tz);
    let mut b11 = a11;
    let mut lunar_year;
    if a11 >= month_start {
        lunar_year = yy_f;
        a11 = get_lunar_month11(yy_f - 1.0, tz);
    } else {
        lunar_year = yy_f + 1.0;
        b11 = get_lunar_month11(yy_f + 1.0, tz);
    }
    let lunar_day = day_number - month_start + 1.0;
    let diff = ((month_start - a11) / 29.0).floor();
    let mut leap = false;
    let mut lunar_month = diff + 11.0;
    if b11 - a11 > 365.0 {
        let leap_month_diff = get_leap_month_offset(a11, tz);
        if diff >= leap_month_diff {
            lunar_month = diff + 10.0;
            if diff == leap_month_diff {
                leap = true;
            }
        }
    }
    if lunar_month > 12.0 {
        lunar_month -= 12.0;
    }
    if lunar_month >= 11.0 && diff < 4.0 {
        lunar_year -= 1.0;
    }
    let year = lunar_year as i32;
    LunarDate { day: lunar_day as i32, month: lunar_month as i32, year, leap, year_name: lunar_year_name(year) }
}

/// The calendar date for (year, month, day), or None when it does not exist (e.g. 30 February).
pub(crate) fn valid_date(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d)
}

/// Vietnamese weekday name of a valid date.
pub(crate) fn weekday_name(date: NaiveDate) -> &'static str {
    WEEKDAYS[date.weekday().num_days_from_sunday() as usize]
}

/// "ngày DD tháng MM[ nhuận] năm <Can Chi>".
pub(crate) fn format_lunar(lunar: &LunarDate) -> String {
    format!(
        "ngày {:02} tháng {:02}{} năm {}",
        lunar.day,
        lunar.month,
        if lunar.leap { " nhuận" } else { "" },
        lunar.year_name
    )
}

static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]{4})-([0-9]{2})-([0-9]{2})$").expect("valid regex"));

/// Parses a strict ISO date (YYYY-MM-DD, surrounding spaces allowed) into an existing calendar date.
pub(crate) fn parse_iso_date(iso: &str) -> Option<NaiveDate> {
    let caps = ISO_DATE.captures(iso.trim())?;
    let y: i32 = caps[1].parse().ok()?;
    let m: u32 = caps[2].parse().ok()?;
    let d: u32 = caps[3].parse().ok()?;
    valid_date(y, m, d)
}

/// Converts an ISO date (YYYY-MM-DD) to text like "ngày 01 tháng 11 năm Bính Ngọ". Returns None for invalid input.
pub fn format_lunar_from_iso(iso: &str) -> Option<String> {
    let date = parse_iso_date(iso)?;
    let lunar = solar_to_lunar(date.day() as i32, date.month() as i32, date.year());
    Some(format_lunar(&lunar))
}
