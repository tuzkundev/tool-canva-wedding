use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use wedding_core::ai::extract_content::CopySide;
use wedding_core::config;
use wedding_core::orders::store::{
    Order, OrderAssignment, OrderMode, OrderPhoto, PhotoKind, PhotoSource, cleanup_older_than, create_order_dir, load_order, order_dir,
    photo_path, save_order,
};
use wedding_core::photos::Orientation;
use wedding_core::photos::tone::Tone;
use wedding_core::templates::fill_from_map::SideValues;
use wedding_core::templates::kv_store::KvStore;
use wedding_core::templates::map::{BoxAction, MapBox, TemplateMap, TemplateMapStatus};
use wedding_core::templates::store::{SharingStatus, TemplateStore};

/// Points the data dir at a fresh temp folder before anything reads it.
fn data_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("wedding-store-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: runs once, inside OnceLock initialisation, before any test of this binary reads the
        // environment through config::data_dir (which every test reaches only through this function).
        unsafe { std::env::set_var("WEDDING_DATA_DIR", &dir) };
        assert_eq!(config::data_dir(), &dir);
        dir
    })
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("wedding-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_order(id: &str) -> Order {
    Order {
        id: id.to_string(),
        created_at: "2026-12-08T16:00:00.000Z".to_string(),
        design_id: "DAHcv7K-fdc".to_string(),
        mode: OrderMode::Edit,
        field_labels: Some(BTreeMap::from([("E1".to_string(), "Trang 1: Lan & Minh".to_string())])),
        slot_elements: Some(BTreeMap::from([("s01_photo_1".to_string(), vec!["I1".to_string()])])),
        slot_tones: Some(BTreeMap::from([("s01_photo_1".to_string(), None)])),
        template_title: Some("Mẫu".to_string()),
        template_map: None,
        text_fields: vec!["E1".to_string()],
        image_slots: vec![],
        warnings: vec![],
        photos: vec![OrderPhoto {
            id: "p1".to_string(),
            original_name: "IMG_1.HEIC".to_string(),
            orientation: Orientation::Portrait,
            tone: Some(Tone { mono: false, saturation: 0.3, brightness: 0.5, warmth: 0.1, colorfulness: 0.4 }),
            theme: "studio".to_string(),
            quality: 8,
            order: 1,
            canva_asset_id: None,
            drive_ref: None,
        }],
        copies: vec![SideValues { side: CopySide::Chung, values: BTreeMap::from([("E1".to_string(), "Nga & Dương".to_string())]) }],
        unmatched: vec![],
        content_checks: vec![],
        photo_links: vec![],
        photo_source: PhotoSource::Upload,
        assignment: OrderAssignment::default(),
    }
}

#[tokio::test]
async fn order_round_trips_through_the_data_dir() {
    let root = data_dir();
    let id = create_order_dir().await.unwrap();
    assert!(order_dir(&id).starts_with(root.join("orders")));
    let order = sample_order(&id);
    save_order(&order).await.unwrap();
    assert_eq!(load_order(&id).await.unwrap(), order);
    let json = std::fs::read_to_string(order_dir(&id).join("order.json")).unwrap();
    assert!(json.contains("\"createdAt\"") && json.contains("\"originalName\"") && json.contains("\"photoSource\": \"upload\""));
    assert!(!json.contains("canvaAssetId"), "absent options are omitted like undefined in the former JSON");
    assert_eq!(photo_path(&id, "p1", PhotoKind::Thumb).unwrap(), order_dir(&id).join("p1-thumb.jpg"));
}

#[tokio::test]
async fn rejects_bad_ids_and_reports_missing_orders_in_vietnamese() {
    data_dir();
    assert_eq!(load_order("../etc").await.unwrap_err().to_string(), "Mã đơn không hợp lệ.");
    let missing = "00000000-0000-4000-8000-000000000000";
    assert_eq!(load_order(missing).await.unwrap_err().to_string(), "Không tìm thấy đơn này (có thể đã bị dọn sau 7 ngày). Hãy tạo lại.");
    assert_eq!(photo_path(missing, "../x", PhotoKind::Full).unwrap_err().to_string(), "Đường dẫn ảnh không hợp lệ.");
}

#[test]
fn reads_an_order_written_by_the_former_web_app() {
    let json = r#"{"id":"0b6a8c2e-1111-4222-8333-444455556666","createdAt":"2026-12-01T03:00:00.000Z","designId":"DAF1","mode":"autofill",
      "textFields":["bride_name"],"imageSlots":[{"name":"s01_photo_1_doc","slide":1,"index":1,"orientation":"portrait","conforming":true}],
      "warnings":[],"photos":[{"id":"p1","originalName":"a.jpg","orientation":"landscape","theme":"studio","quality":7,"order":1,
      "driveRef":{"id":"F1","resourceKey":"rk","name":"a.jpg"}}],"copies":[{"side":"nha_gai","values":{"bride_name":"Lan"}}],
      "unmatched":["x"],"contentChecks":[],"photoLinks":[],"photoSource":"drive",
      "assignment":{"assignments":{"s01_photo_1_doc":"p1"},"unused":[],"emptySlots":[],"toneMismatch":{}}}"#;
    let order: Order = serde_json::from_str(json).unwrap();
    assert_eq!(order.mode, OrderMode::Autofill);
    assert_eq!(order.photos[0].drive_ref.as_ref().unwrap().resource_key.as_deref(), Some("rk"));
    assert_eq!(order.assignment.tone_mismatch, Some(BTreeMap::new()));
    // Orders saved before the no-label mode existed have no "mode".
    let legacy: Order = serde_json::from_str(&json.replace(r#""mode":"autofill","#, "")).unwrap();
    assert_eq!(legacy.mode, OrderMode::Autofill);
}

#[tokio::test]
async fn cleanup_removes_only_folders_older_than_the_window() {
    let root = temp_dir("cleanup");
    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::write(root.join("file.txt"), "x").unwrap();
    assert_eq!(cleanup_older_than(&root, Duration::from_secs(3600)).await.unwrap(), 0);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(cleanup_older_than(&root, Duration::from_millis(1)).await.unwrap(), 1);
    assert!(!root.join("a").exists() && root.join("file.txt").exists());
    std::fs::remove_dir_all(root).unwrap();
}

fn sample_map(id: &str, title: &str) -> TemplateMap {
    TemplateMap {
        design_id: id.to_string(),
        title: title.to_string(),
        status: TemplateMapStatus::Approved,
        fingerprint: "0123456789abcdef".to_string(),
        boxes: vec![MapBox { element_id: "E1".to_string(), page: 1, sample: "Lan & Minh".to_string(), action: BoxAction::Fill, pattern: Some("{bride_name|last1} & {groom_name|last1}".to_string()) }],
        sample_values: BTreeMap::new(),
        updated_at: "2026-11-30T00:00:00.000Z".to_string(),
    }
}

#[tokio::test]
async fn local_template_store_imports_legacy_maps_and_round_trips() {
    let local = temp_dir("maps");
    let legacy = temp_dir("legacy");
    std::fs::write(legacy.join("DAHlegacy1.json"), serde_json::to_string(&sample_map("DAHlegacy1", "Ánh trăng")).unwrap()).unwrap();
    std::fs::write(legacy.join("broken.json"), "{").unwrap();
    let store = TemplateStore::new(KvStore::new("http://0.0.0.0:9/none", ""), local.clone(), vec![legacy.clone()]);
    assert_eq!(store.sharing_status(), SharingStatus::LocalOnly);

    let imported = store.load("DAHlegacy1").await.unwrap().unwrap();
    assert_eq!(imported.title, "Ánh trăng");
    assert!(local.join("DAHlegacy1.json").exists() && legacy.join("DAHlegacy1.json").exists(), "legacy files are copied, never moved");

    let mut map = sample_map("DAHnew0001", "bông hồng");
    store.save(&mut map).await.unwrap();
    assert_ne!(map.updated_at, "2026-11-30T00:00:00.000Z");
    assert_eq!(store.load("DAHnew0001").await.unwrap(), Some(map));
    assert_eq!(store.load("DAHmissing").await.unwrap(), None);
    assert_eq!(store.load("../../x").await.unwrap_err().to_string(), "Mã template không hợp lệ.");

    let titles: Vec<String> = store.list().await.unwrap().into_iter().map(|m| m.title).collect();
    assert_eq!(titles, ["Ánh trăng", "bông hồng"]);
    std::fs::remove_dir_all(local).unwrap();
    std::fs::remove_dir_all(legacy).unwrap();
}

#[tokio::test]
async fn unreachable_kv_falls_back_to_the_local_cache_and_reports_the_error() {
    let local = temp_dir("maps-kv");
    // Port 9 on localhost refuses connections: every KV call fails fast.
    let store = TemplateStore::new(KvStore::new("http://127.0.0.1:9/ns", "token"), local.clone(), vec![]);
    assert_eq!(store.sharing_status(), SharingStatus::Shared);
    let mut map = sample_map("DAHkvdown1", "Mẫu");
    store.save(&mut map).await.unwrap();
    assert!(matches!(store.sharing_status(), SharingStatus::Error(_)));
    assert_eq!(store.load("DAHkvdown1").await.unwrap(), Some(map));
    assert_eq!(store.list().await.unwrap().len(), 1);
    match store.sharing_status() {
        SharingStatus::Error(message) => assert!(message.contains("Cloudflare KV"), "{message}"),
        other => panic!("expected an error status, got {other:?}"),
    }
    std::fs::remove_dir_all(local).unwrap();
}
