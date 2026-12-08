use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use wedding_core::forms::drive::{DriveClient, DriveFileRef, DriveLink, DriveLinkKind, parse_drive_link};

fn link(kind: DriveLinkKind, id: &str, resource_key: Option<&str>) -> Option<DriveLink> {
    Some(DriveLink { kind, id: id.to_string(), resource_key: resource_key.map(str::to_string) })
}

#[test]
fn parses_drive_folder_and_file_links_including_resource_keys() {
    use DriveLinkKind::*;
    assert_eq!(parse_drive_link("https://drive.google.com/drive/folders/1TTabc_-9?usp=drive_link"), link(Folder, "1TTabc_-9", None));
    assert_eq!(parse_drive_link("https://drive.google.com/drive/u/0/folders/FOLD1?resourcekey=0-abc"), link(Folder, "FOLD1", Some("0-abc")));
    assert_eq!(parse_drive_link("https://drive.google.com/file/d/FILE9/view?usp=sharing"), link(File, "FILE9", None));
    assert_eq!(parse_drive_link("https://drive.google.com/open?id=FILE7"), link(File, "FILE7", None));
    assert_eq!(parse_drive_link("https://photos.app.goo.gl/xyz"), None);
}

#[derive(Debug, Clone)]
struct Recorded {
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
}

struct Reply {
    status: u16,
    content_type: &'static str,
    body: String,
}

fn reply(content_type: &'static str, body: impl Into<String>) -> Reply {
    Reply { status: 200, content_type, body: body.into() }
}

/// Tiny HTTP server answering every request with `route`; returns its base URL and the request log.
async fn serve(route: fn(&Recorded, &str) -> Reply) -> (String, Arc<Mutex<Vec<Recorded>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let (task_log, task_base) = (log.clone(), base.clone());
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let (log, base) = (task_log.clone(), task_base.clone());
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 4096];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let mut lines = head.lines();
                let target = lines.next().unwrap().split_whitespace().nth(1).unwrap().to_string();
                let url = url::Url::parse(&format!("http://local{target}")).unwrap();
                let headers = lines
                    .filter_map(|l| l.split_once(':'))
                    .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
                    .collect();
                let recorded = Recorded { path: url.path().to_string(), query: url.query_pairs().into_owned().collect(), headers };
                log.lock().unwrap().push(recorded.clone());
                let r = route(&recorded, &base);
                let response = format!(
                    "HTTP/1.1 {} X\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    r.status,
                    r.content_type,
                    r.body.len(),
                    r.body
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (base, log)
}

/// Simulates the documented Drive v3 endpoints: files.list (paged), files.get?alt=media, the public
/// download endpoint and thumbnail previews.
fn fake_drive(req: &Recorded, base: &str) -> Reply {
    if req.path.starts_with("/drive-thumb") {
        return reply("image/jpeg", format!("preview-{}", req.path));
    }
    if req.path == "/download" {
        // f1 simulates the public endpoint returning an HTML page, forcing the alt=media fallback.
        let id = req.query.get("id").cloned().unwrap_or_default();
        if id == "f1" {
            return reply("text/html", "<html>Sorry...</html>");
        }
        return reply("image/jpeg", format!("bytes-of-{id}"));
    }
    if req.path == "/drive/v3/files" {
        let q = req.query.get("q").cloned().unwrap_or_default();
        let folder = "application/vnd.google-apps.folder";
        if q.starts_with("'SUB1'") {
            return reply("application/json", json!({ "files": [{ "id": "s1", "name": "A.jpg", "mimeType": "image/jpeg" }, { "id": "LOOP", "name": "Vòng lặp", "mimeType": folder }] }).to_string());
        }
        if q.starts_with("'LOOP'") {
            // A folder pointing back to its parent must not cause an infinite crawl.
            return reply("application/json", json!({ "files": [{ "id": "SUB1", "name": "Áo dài", "mimeType": folder }] }).to_string());
        }
        if req.query.get("pageToken").map(String::as_str) == Some("p2") {
            return reply("application/json", json!({ "files": [{ "id": "f3", "name": "IMG_10.JPG", "mimeType": "image/jpeg" }] }).to_string());
        }
        let files = json!([
            { "id": "f1", "name": "IMG_2.jpg", "mimeType": "image/jpeg" },
            { "id": "f2", "name": "IMG_1.heic", "mimeType": "image/heif", "thumbnailLink": format!("{base}/drive-thumb-f2=s220") },
            { "id": "SUB1", "name": "Áo dài", "mimeType": folder, "resourceKey": "0-sub" },
        ]);
        return reply("application/json", json!({ "files": files, "nextPageToken": "p2" }).to_string());
    }
    if req.query.get("alt").map(String::as_str) == Some("media") {
        return reply("application/octet-stream", format!("bytes-of-{}", req.path.rsplit('/').next().unwrap_or_default()));
    }
    Reply { status: 404, content_type: "application/json", body: "{}".to_string() }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn downloads_every_image_of_a_public_folder_and_its_sub_folders_across_pages_in_name_order() {
    let (base, log) = serve(fake_drive).await;
    let client = DriveClient::new(format!("{base}/drive/v3/files"), format!("{base}/download"), "test-drive-key");
    let dir = temp_dir("drive-test");
    let photos = client.download_photos(&["https://drive.google.com/drive/folders/FOLD1?resourcekey=0-abc".to_string()], &dir).await.unwrap();

    let names: Vec<&str> = photos.iter().map(|p| p.original_name.as_str()).collect();
    assert_eq!(names, ["Áo dài/A.jpg", "IMG_1.heic", "IMG_2.jpg", "IMG_10.JPG"]);
    assert_eq!(photos[1].path.extension().unwrap(), "jpg", "Drive preview is a JPEG even for HEIC originals");
    assert_eq!(std::fs::read_to_string(&photos[1].path).unwrap(), "preview-/drive-thumb-f2=s3000", "preview requested at 3000px");
    assert_eq!(photos[1].drive_ref, Some(DriveFileRef { id: "f2".into(), resource_key: None, name: "IMG_1.heic".into() }));
    let original = client.download_original(photos[1].drive_ref.as_ref().unwrap(), &dir).await.unwrap();
    assert_eq!(original.extension().unwrap(), "heic");
    assert_eq!(std::fs::read_to_string(&original).unwrap(), "bytes-of-f2", "original fetched from the public download endpoint");
    assert_eq!(std::fs::read_to_string(&photos[3].path).unwrap(), "bytes-of-f3");
    assert_eq!(std::fs::read_to_string(&photos[2].path).unwrap(), "bytes-of-f1", "falls back to alt=media when the public endpoint returns HTML");

    let requests = log.lock().unwrap().clone();
    assert!(requests.iter().any(|r| r.query.get("alt").map(String::as_str) == Some("media") && r.path.ends_with("/f1")));
    let sub_lists: Vec<&Recorded> = requests.iter().filter(|r| r.query.get("q").is_some_and(|q| q.starts_with("'SUB1'"))).collect();
    assert_eq!(sub_lists[0].headers["x-goog-drive-resource-keys"], "SUB1/0-sub", "sub-folder resource key is forwarded");
    assert_eq!(sub_lists.len(), 1, "loop is visited once");
    let list = requests.iter().find(|r| r.path == "/drive/v3/files").unwrap();
    assert!(list.query["q"].contains(
        "'FOLD1' in parents and trashed = false and (mimeType contains 'image/' or mimeType = 'application/vnd.google-apps.folder')"
    ));
    assert_eq!(list.query["key"], "test-drive-key");
    assert_eq!(list.headers["x-goog-drive-resource-keys"], "FOLD1/0-abc");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test]
async fn explains_a_403_from_drive_in_vietnamese() {
    fn forbidden(_: &Recorded, _: &str) -> Reply {
        Reply { status: 403, content_type: "application/json", body: json!({ "error": { "message": "Drive API has not been used" } }).to_string() }
    }
    let (base, _) = serve(forbidden).await;
    let client = DriveClient::new(format!("{base}/drive/v3/files"), format!("{base}/download"), "test-drive-key");
    let error = client.download_photos(&["https://drive.google.com/drive/folders/X1".to_string()], &std::env::temp_dir()).await.unwrap_err();
    assert!(error.to_string().contains("Drive API đã bật"), "{error}");
}

#[tokio::test]
async fn links_without_drive_photos_download_nothing() {
    let client = DriveClient::new("http://0.0.0.0:9/files", "http://0.0.0.0:9/download", "");
    assert!(client.download_photos(&["https://photos.app.goo.gl/xyz".to_string()], &std::env::temp_dir()).await.unwrap().is_empty());
}
