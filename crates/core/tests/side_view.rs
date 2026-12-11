use wedding_core::ai::extract_content::CopySide;
use wedding_core::forms::sheet::{parse_csv, sheet_to_text};
use wedding_core::forms::side_view::{column_side, focus_on_side, has_side_columns};

/// Same layout as the customers' Google Sheet form: shared rows written once, per-family rows in both columns.
const FORM_CSV: &str = "STT,Thông tin,Thiệp Nhà trai,Thiệp Nhà gái
1,Tên cô dâu,Thu Hà,
2,Tên chú rể,Minh Quân,
3,Tên bố mẹ,\"Ông: Trần Văn An
Bà: Lê Thị Bình\",\"Ông: Phạm Văn Cường
Bà: Đỗ Thị Dung\"
4,\"Ngày cưới
- Địa điểm\",\"Lễ thành hôn:
20-12-2026
tại tư gia nhà trai\",\"Lễ vu quy:
18-12-2026
tại Nhà hàng Hoa Sen\"
5,Timeline cụ thể,10:30 Khai tiệc,11:00 Khai tiệc
6,Link ảnh cưới,https://drive.google.com/drive/folders/abc,
7,Bài nhạc,,";

fn form() -> String {
    format!("Dữ liệu form Google Sheet của khách:\n{}\n\nGhi chú thêm của khách:\nin 200 thiệp", sheet_to_text(&parse_csv(FORM_CSV)))
}

#[test]
fn recognises_family_columns() {
    assert_eq!(column_side("Thiệp Nhà trai"), Some(CopySide::NhaTrai));
    assert_eq!(column_side("NHÀ GÁI"), Some(CopySide::NhaGai));
    assert_eq!(column_side("Bên nữ"), Some(CopySide::NhaGai));
    assert_eq!(column_side("Thông tin"), None);
    assert_eq!(column_side("Nhà trai và nhà gái"), None);
    assert!(has_side_columns(&form()));
    assert!(!has_side_columns("Cô dâu Thu Hà, chú rể Minh Quân, cưới 20/12/2026"));
}

#[test]
fn bride_family_view_keeps_its_own_rows_and_the_shared_ones() {
    let view = focus_on_side(&form(), CopySide::NhaGai);
    assert!(view.starts_with("Đang làm thiệp Nhà gái."));
    // Own event and timeline only.
    assert!(view.contains("- Thiệp Nhà gái: Lễ vu quy:\n    18-12-2026\n    tại Nhà hàng Hoa Sen"));
    assert!(view.contains("- Thiệp Nhà gái: 11:00 Khai tiệc"));
    for groom_only in ["Lễ thành hôn", "20-12-2026", "tư gia nhà trai", "10:30 Khai tiệc"] {
        assert!(!view.contains(groom_only), "{groom_only} belongs to the groom's family");
    }
    // Both sets of parents, each told apart.
    assert!(view.contains("- Bố mẹ chú rể (Nhà trai): Ông: Trần Văn An\n    Bà: Lê Thị Bình"));
    assert!(view.contains("- Bố mẹ cô dâu (Nhà gái): Ông: Phạm Văn Cường\n    Bà: Đỗ Thị Dung"));
    // Rows written once are shared.
    assert!(view.contains("[Tên cô dâu]\n- Chung hai nhà (khách chỉ ghi ở cột Nhà trai): Thu Hà"));
    assert!(view.contains("https://drive.google.com/drive/folders/abc"));
    assert!(view.ends_with("Ghi chú thêm của khách:\nin 200 thiệp"));
}

#[test]
fn groom_family_view_drops_the_bride_family_event() {
    let view = focus_on_side(&form(), CopySide::NhaTrai);
    assert!(view.contains("- Thiệp Nhà trai: Lễ thành hôn:\n    20-12-2026\n    tại tư gia nhà trai"));
    assert!(view.contains("[Tên cô dâu]\n- Thiệp Nhà trai: Thu Hà"), "own column needs no note");
    for bride_only in ["Lễ vu quy", "18-12-2026", "Hoa Sen", "11:00 Khai tiệc"] {
        assert!(!view.contains(bride_only), "{bride_only} belongs to the bride's family");
    }
    assert!(view.contains("- Bố mẹ cô dâu (Nhà gái): Ông: Phạm Văn Cường"));
}

#[test]
fn shared_copy_and_plain_messages_are_left_untouched() {
    assert_eq!(focus_on_side(&form(), CopySide::Chung), form());
    let message = "Cô dâu Thu Hà\n- nhà trai: 20/12\n[ghi chú]";
    assert_eq!(focus_on_side(message, CopySide::NhaGai), message);
}
