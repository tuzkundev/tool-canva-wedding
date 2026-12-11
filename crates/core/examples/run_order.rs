//! Runs one real order end to end from the terminal:
//! `cargo run -p wedding_core --example run_order -- <design link> <content-file> [photo paths...] [--trai] [--gai] [--both] [--fill]`
//! Prints progress lines as they arrive, then a compact review summary; `--fill` also creates the
//! Canva design(s) with the proposed values and placement.
use std::path::PathBuf;

use tokio::sync::mpsc;
use wedding_core::ai::extract_content::CopySide;
use wedding_core::canva::mcp::McpSession;
use wedding_core::orders::progress::{Progress, StepState};
use wedding_core::orders::workflow::{AnalyzeInput, FillEdits, OrderReview, analyze_order, fill_order};
use wedding_core::templates::fill_from_map::SideValues;
use wedding_core::templates::store::sharing_status;

fn print_progress(p: &Progress) {
    let state = match &p.state {
        StepState::Pending => "chờ".to_string(),
        StepState::Running => "đang chạy".to_string(),
        StepState::Waiting { seconds: 0 } => "đợi lượt Gemini".to_string(),
        StepState::Waiting { seconds } => format!("đợi Gemini {seconds}s"),
        StepState::Done { millis } => format!("xong ({:.1}s)", *millis as f64 / 1000.0),
        StepState::Skipped => "bỏ qua".to_string(),
        StepState::Failed(message) => format!("LỖI: {message}"),
    };
    let detail = p.detail.as_deref().map(|d| format!(" [{d}]")).unwrap_or_default();
    eprintln!("  · {:<22} {state}{detail}", p.label);
}

/// Drains progress events on a background task until every sender is dropped.
fn spawn_printer() -> (mpsc::UnboundedSender<Progress>, tokio::task::JoinHandle<()>) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Progress>();
    let printer = tokio::spawn(async move {
        while let Some(p) = rx.recv().await {
            if p.state != StepState::Pending {
                print_progress(&p);
            }
        }
    });
    (tx, printer)
}

fn print_review(review: &OrderReview) {
    println!("\n=== Kết quả phân tích ===");
    println!("Đơn: {}  mode: {:?}  template: {}", review.order_id, review.mode, review.design_id);
    println!("Bản đồ mẫu: {:?}  chia sẻ bản đồ: {:?}  nguồn ảnh: {:?}", review.template_map, sharing_status(), review.photo_source);
    for copy in &review.copies {
        println!("\n-- {} ({} ô trống) --", copy.label, copy.missing.len());
        for field in &review.text_fields {
            let label = review.field_labels.get(field).cloned().unwrap_or_else(|| field.clone());
            let value = copy.values.get(field).map(String::as_str).unwrap_or("");
            println!("  {label}\n      => {:?}", value);
        }
    }
    println!("\nÔ ảnh ({}):", review.image_slots.len());
    for slot in &review.image_slots {
        let photo = review.assignment.assignments.get(&slot.name).map(String::as_str).unwrap_or("(trống)");
        let tone = review.tone.as_ref().and_then(|t| t.slots.get(&slot.name)).map(|t| format!(" mẫu: {t}")).unwrap_or_default();
        println!("  {} <- {photo}{tone}", slot.name);
    }
    if !review.photos.is_empty() {
        println!("Ảnh: {}", review.photos.iter().map(|p| format!("{}={} ({}, {})", p.photo.id, p.photo.original_name, p.photo.theme, p.photo.quality)).collect::<Vec<_>>().join("; "));
    }
    for (title, list) in [("Chưa khớp", &review.unmatched), ("Kiểm tra nội dung", &review.content_checks), ("Cảnh báo", &review.warnings), ("Link ảnh", &review.photo_links)] {
        if !list.is_empty() {
            println!("{title}:");
            for line in list {
                println!("  - {line}");
            }
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // --trai / --gai tick one family, --both ticks the two; none means the single shared copy.
    let flag = |name: &str| args.iter().any(|a| a == name);
    let mut sides = Vec::new();
    if flag("--trai") || flag("--both") {
        sides.push(CopySide::NhaTrai);
    }
    if flag("--gai") || flag("--both") {
        sides.push(CopySide::NhaGai);
    }
    let fill = args.iter().any(|a| a == "--fill");
    let positional: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [link, content_file, photos @ ..] = positional.as_slice() else {
        anyhow::bail!("usage: run_order <design link> <content-file> [photo paths...] [--trai] [--gai] [--both] [--fill]");
    };
    let content = std::fs::read_to_string(content_file).map_err(|e| anyhow::anyhow!("Không đọc được {content_file}: {e}"))?;
    let input = AnalyzeInput {
        design_link: link.to_string(),
        content,
        sides,
        photo_paths: photos.iter().map(PathBuf::from).collect(),
    };

    let mcp = McpSession::new();
    eprintln!("Phân tích đơn…");
    let (tx, printer) = spawn_printer();
    let review = analyze_order(input, &mcp, &tx).await;
    drop(tx);
    printer.await?;
    let review = review?;
    print_review(&review);

    if fill {
        eprintln!("\nĐiền vào Canva…");
        let edits = FillEdits {
            copies: review.copies.iter().map(|c| SideValues { side: c.side, values: c.values.clone() }).collect(),
            assignments: review.assignment.assignments.clone(),
        };
        let (tx, printer) = spawn_printer();
        let result = fill_order(&review.order_id, edits, &mcp, &tx).await;
        drop(tx);
        printer.await?;
        let result = result?;
        println!("\n=== Thiệp đã tạo ===");
        for design in &result.designs {
            println!("  {}: {}", design.label, design.edit_url.as_deref().unwrap_or("(không có link)"));
        }
        for (title, list) in [("Chữ cần xem", &result.text_issues), ("Lệch tone", &result.tone_mismatch), ("Ô ảnh trống", &result.empty_slots), ("Cảnh báo", &result.warnings)] {
            if !list.is_empty() {
                println!("{title}:");
                for line in list {
                    println!("  - {line}");
                }
            }
        }
    }
    Ok(())
}
