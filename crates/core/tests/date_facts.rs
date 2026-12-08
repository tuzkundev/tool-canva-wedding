use wedding_core::lunar::date_facts::{DateFact, find_date_facts};

fn fact(solar: &str, iso: &str, weekday: &str, lunar: &str) -> DateFact {
    DateFact { solar: solar.into(), iso: iso.into(), weekday: weekday.into(), lunar: lunar.into() }
}

#[test]
fn computes_weekday_and_lunar_date_for_each_distinct_solar_date() {
    let facts = find_date_facts("Lễ 19/12/2026 (11/11), tiệc 18.12.2026, nhắc lại 19/12/2026, sai 31/02/2026");
    assert_eq!(
        facts,
        vec![
            fact("19/12/2026", "2026-12-19", "Thứ Bảy", "ngày 11 tháng 11 năm Bính Ngọ"),
            fact("18/12/2026", "2026-12-18", "Thứ Sáu", "ngày 10 tháng 11 năm Bính Ngọ"),
        ]
    );
}
