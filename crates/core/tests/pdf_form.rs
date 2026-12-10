use serde_json::json;
use wedding_core::forms::pdf_form::{RawPdfTable, normalize_pdf_rows, pdf_form_text};

fn table(value: serde_json::Value) -> RawPdfTable {
    serde_json::from_value(value).unwrap()
}

#[test]
fn rows_are_trimmed_and_empty_rows_dropped() {
    let rows = normalize_pdf_rows(table(json!({ "rows": [
        { "cells": [" STT", "Thông tin ", "Nhà trai", "Nhà gái"] },
        { "cells": ["1", "Tên bố", " Ông Trần Văn Thường ", "Ông Vũ Văn Hùng"] },
        { "cells": ["", " ", "", ""] },
        { "cells": ["2", "Tên mẹ", 7, "Bà Lý Thị Tuyết Mai"] },
    ] })));
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1], vec!["1", "Tên bố", "Ông Trần Văn Thường", "Ông Vũ Văn Hùng"]);
    assert_eq!(rows[2][2], "", "non-string cell becomes empty");
}

#[test]
fn pdf_form_reads_like_a_google_sheet_form() {
    let rows: Vec<Vec<String>> = [
        vec!["STT", "Thông tin", "Nhà trai", "Nhà gái"],
        vec!["1", "Tên bố", "Ông Trần Văn Thường", "Ông Vũ Văn Hùng"],
        vec!["2", "Câu chuyện tình yêu", "", ""],
    ]
    .iter()
    .map(|r| r.iter().map(|c| c.to_string()).collect())
    .collect();
    assert_eq!(
        pdf_form_text("Form cưới.pdf", &rows),
        "Dữ liệu form của khách từ file PDF \"Form cưới.pdf\" (mỗi khối là một dòng của form, mỗi gạch đầu dòng là một cột):\n[Tên bố]\n- Nhà trai: Ông Trần Văn Thường\n- Nhà gái: Ông Vũ Văn Hùng"
    );
}

#[test]
fn missing_rows_mean_nothing_read() {
    assert!(normalize_pdf_rows(table(json!({}))).is_empty());
}
