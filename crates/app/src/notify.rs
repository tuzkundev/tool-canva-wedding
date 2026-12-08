//! macOS notifications at the three milestones of an order (analysis done, fill done, error).
//! Sending runs on a short-lived thread; a failure is only logged and never reaches the UI.

/// Bundle identifier of the enclosing `.app`, when the binary runs from one.
fn bundle_identifier() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let contents = exe.parent()?.parent()?;
    if contents.file_name()? != "Contents" {
        return None;
    }
    let output = std::process::Command::new("/usr/bin/defaults")
        .arg("read")
        .arg(contents.join("Info"))
        .arg("CFBundleIdentifier")
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !id.is_empty()).then_some(id)
}

/// Must run once at start-up. Without an explicit sender application, mac-notification-sys looks
/// one up through AppleScript, which on an unbundled binary opens a modal "Choose Application"
/// dialog on the first notification and freezes the window.
pub fn init() {
    let id = bundle_identifier().unwrap_or_else(|| "com.apple.Finder".to_string());
    match notify_rust::set_application(&id) {
        Ok(()) => eprintln!("[notify] Gửi thông báo dưới tên ứng dụng {id}"),
        Err(error) => eprintln!("[notify] Không đặt được ứng dụng gửi thông báo ({id}): {error}"),
    }
}

pub fn send(summary: &str, body: &str) {
    let (summary, body) = (summary.to_string(), body.to_string());
    eprintln!("[notify] {summary} | {body}");
    let spawned = std::thread::Builder::new()
        .name("notify".into())
        .spawn(move || {
            if let Err(error) = notify_rust::Notification::new()
                .summary(&summary)
                .body(&body)
                .show()
            {
                eprintln!("[notify] Không gửi được thông báo: {error}");
            }
        });
    if let Err(error) = spawned {
        eprintln!("[notify] Không tạo được luồng thông báo: {error}");
    }
}

pub fn analysis_done(tab: &str) {
    send(
        &format!("{tab}: đã đọc xong, mời xem lại"),
        "Mở tab đơn để xem lại chữ và ảnh trước khi điền vào Canva.",
    );
}

pub fn fill_done(tab: &str, first_link: Option<&str>) {
    send(
        &format!("{tab}: đã điền xong vào Canva"),
        first_link.unwrap_or("Mở tab đơn để xem link thiệp."),
    );
}

pub fn failed(tab: &str, message: &str) {
    send(&format!("{tab}: lỗi"), message);
}
