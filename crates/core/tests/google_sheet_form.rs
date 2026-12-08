use regex::Regex;
use wedding_core::forms::sheet::{SheetLink, find_photo_links, find_sheet_link, parse_csv, sheet_to_text};
use wedding_core::lunar::date_check::find_lunar_mismatches;

// Same layout as the real customer form, with made-up data.
const SAMPLE_CSV: &str = concat!(
    "STT,Thông tin,Nhà trai,Nhà gái\n",
    "1,Tên cô dâu,Trần Thị Mai,\n",
    "2,Tên chú rể,Lê Văn Hùng ,\n",
    ",Tên bố ,,Trần Văn Bình \n",
    ",Tên mẹ,Phạm Thị Hoa,Đỗ Thị Lan \n",
    "3,Ngày cưới/tiệc thân mật,- Lễ Thành hôn : Ngày 19/12/2026 ( 11/11 Bính Ngọ ) ,\"- Lễ Vu quy : Ngày 19/12/2026 ( 11/11 Bính Ngọ ) lúc 8h00   \n",
    "- Tiệc nhà gái: 18/12/2026 ( 11/11 Bính Ngọ ) \"\n",
    "\"4\",\"Thời gian\n",
    "Nếu có timeline cụ thể dâu rể ghi rõ\",\"Đón khách 10h00, vào tiệc \"\"10h30\"\"\",\n",
    "5,Địa chỉ tổ chức + Link map,,\n",
    "7,Link ảnh cưới,https://drive.google.com/drive/folders/abcDEF123?usp=drive_link,",
);

fn matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern).expect("test regex").is_match(text)
}

#[test]
fn parses_quoted_csv_with_newlines_and_escaped_quotes() {
    let rows = parse_csv(SAMPLE_CSV);
    assert_eq!(rows[0].len(), 4);
    assert_eq!(rows.len(), 9);
    assert!(matches(r"Lễ Vu quy[\s\S]*Tiệc nhà gái", &rows[5][3]));
    assert_eq!(rows[6][2], "Đón khách 10h00, vào tiệc \"10h30\"");
}

#[test]
fn renders_the_form_as_labelled_blocks_per_row_and_side_skipping_empty_rows() {
    let text = sheet_to_text(&parse_csv(SAMPLE_CSV));
    assert!(matches(r"\[Tên cô dâu\]\n- Nhà trai: Trần Thị Mai", &text));
    assert!(matches(r"\[Tên bố\]\n- Nhà gái: Trần Văn Bình", &text));
    assert!(matches(r"\[Tên mẹ\]\n- Nhà trai: Phạm Thị Hoa\n- Nhà gái: Đỗ Thị Lan", &text));
    assert!(matches(r"\[Thời gian - Nếu có timeline cụ thể dâu rể ghi rõ\]", &text));
    assert!(!matches("Địa chỉ tổ chức", &text), "empty form question is skipped");
    assert!(!matches(r"(?m)STT|^1$", &text));
}

#[test]
fn finds_sheet_links_with_gid_and_photo_links() {
    assert_eq!(
        find_sheet_link("xem form https://docs.google.com/spreadsheets/d/1abc_DEF-9/edit?gid=42#gid=42 nhé"),
        Some(SheetLink {
            url: "https://docs.google.com/spreadsheets/d/1abc_DEF-9/edit?gid=42#gid=42".into(),
            id: "1abc_DEF-9".into(),
            gid: "42".into(),
        })
    );
    assert_eq!(find_sheet_link("không có link"), None);
    assert_eq!(find_photo_links(SAMPLE_CSV), vec!["https://drive.google.com/drive/folders/abcDEF123?usp=drive_link"]);
}

#[test]
fn warns_when_the_customer_written_lunar_date_is_wrong() {
    let warnings = find_lunar_mismatches(SAMPLE_CSV);
    assert_eq!(warnings.len(), 1, "19/12/2026 = 11/11 is correct, 18/12/2026 is 10/11");
    assert!(matches(r"18/12/2026 là 11/11 .* là 10/11 năm Bính Ngọ", &warnings[0]));
    assert!(find_lunar_mismatches("Ngày 20.12.2026 (âm lịch 12/11)").is_empty());
}
