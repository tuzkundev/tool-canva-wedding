//! Asks the AI for a first draft of a template's text map: an action per text box and, for boxes that
//! hold the sample couple's facts, a pattern with placeholders. The user corrects and approves it.
use crate::ai::gemini::{GeminiPart, generate_json};
use crate::ai::map_template_text::box_line;
use crate::canva::design_structure::{TemplateText, truthy};
use crate::templates::map::{BoxAction, COMPUTED_FIELDS, FILTERS, MAP_FIELDS, MapBox, is_map_field, reproduces_sample, validate_pattern};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub boxes: Vec<MapBox>,
    pub sample_values: BTreeMap<String, String>,
}

pub fn build_prompt(texts: &[TemplateText]) -> String {
    let mut lines: Vec<String> = vec![
        "Bạn lập \"bản đồ ô chữ\" cho một template thiệp cưới tiếng Việt. Template đang chứa thông tin của một cặp đôi MẪU.".into(),
        "Mỗi dòng là một ô chữ: mã ô | trang | chữ mẫu hiện tại (dạng JSON, \\n là xuống dòng).".into(),
        "Với từng ô, chọn action:".into(),
        "- \"keep\": tiêu đề, trang trí, câu chung không chứa thông tin riêng của cặp mẫu (ví dụ \"Save the date\", \"Trân trọng kính mời\", \"Chạm để mở\").".into(),
        "- \"fill\": ô chứa tên, ngày, thứ, ngày âm, giờ, địa điểm, địa chỉ, tên bố mẹ, tên lễ. Viết pattern = chữ mẫu, thay từng thông tin riêng bằng {trường} hoặc {trường|bộ lọc|bộ lọc}. Giữ nguyên mọi chữ còn lại, xuống dòng (\\n), dấu câu và kiểu viết hoa, nhưng viết lại phần chữ cố định bằng tiếng Việt CÓ DẤU nếu chữ mẫu viết không dấu.".into(),
        "- \"ai\": đoạn văn dài có lồng thông tin riêng mà không tách thành pattern được (lời mời dài, câu chuyện tình yêu, timeline).".into(),
        "- \"manual\": thông tin riêng mà khách thường không gửi (email, số điện thoại, số tài khoản, hashtag riêng).".into(),
        String::new(),
        "Trường dùng được:".into(),
    ];
    lines.extend(MAP_FIELDS.iter().chain(COMPUTED_FIELDS).map(|(f, label)| format!("- {f}: {label}")));
    lines.push("Bộ lọc dùng được (ngày dương mặc định DD.MM.YYYY; định dạng ngày khác viết bằng D, DD, M, MM, YY, YYYY và dấu phân cách, ví dụ {ceremony_solar_date|D/M}):".into());
    lines.extend(FILTERS.iter().map(|(f, label)| format!("- {f}: {label}")));
    lines.extend([
        "Quy tắc pattern:".into(),
        "- Tên cặp đôi: nếu chữ mẫu chỉ là tên gọi thì dùng last1 hoặc last2 theo đúng số chữ của tên mẫu; họ tên đầy đủ thì không lọc. Chữ mẫu viết HOA thì thêm upper.".into(),
        "- Thứ và ngày âm luôn lấy từ trường ngày dương bằng bộ lọc weekday / lunar..., không viết số cố định.".into(),
        "- \"Lễ Vu Quy\" / \"Lễ Thành Hôn\" dùng {ceremony_name} (kèm upper nếu chữ mẫu viết hoa).".into(),
        "- Giữ đúng thứ tự tên như chữ mẫu: xác định tên nào trong chữ mẫu là cô dâu (đã ghi trong sample_values) rồi đặt {bride_name...} đúng vị trí đó.".into(),
        "- Ngày viết tắt giữ đúng dấu phân cách của chữ mẫu: \"16.12\" là {ceremony_solar_date|DD.MM}, \"16/12\" là {ceremony_solar_date|DD/MM}.".into(),
        "- Pattern dựng lại bằng thông tin của cặp mẫu phải ra đúng chữ mẫu (bỏ qua dấu và hoa/thường).".into(),
        "Đồng thời ghi sample_values: thông tin của cặp MẪU đọc được từ template, mỗi trường một giá trị; trường ngày dương ghi dạng YYYY-MM-DD.".into(),
        String::new(),
        "Các ô chữ:".into(),
    ]);
    lines.extend(texts.iter().map(box_line));
    lines.join("\n")
}

pub fn build_schema(ids: &[String]) -> Value {
    let actions: Vec<&str> = BoxAction::ALL.iter().map(|a| a.as_str()).collect();
    let fields: Vec<&str> = MAP_FIELDS.iter().map(|(f, _)| *f).collect();
    json!({
        "type": "object",
        "properties": {
            "boxes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "id": { "type": "string", "enum": ids }, "action": { "type": "string", "enum": actions }, "pattern": { "type": "string" } },
                    "required": ["id", "action"],
                },
            },
            "sample_values": {
                "type": "array",
                "items": { "type": "object", "properties": { "field": { "type": "string", "enum": fields }, "value": { "type": "string" } }, "required": ["field", "value"] },
            },
        },
        "required": ["boxes", "sample_values"],
    })
}

static NAME_PLACEHOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{(bride_name|groom_name)((?:\|[^|{}]+)*)\}").expect("valid regex"));
static LAST_FILTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|last[12](?-u:\b)").expect("valid regex"));
const PERSON_FIELDS: [&str; 6] = ["bride_name", "groom_name", "bride_father", "bride_mother", "groom_father", "groom_mother"];
/// Person placeholder (groups 1-2) or date placeholder (groups 3-4).
static REPAIRABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{(bride_name|groom_name|bride_father|bride_mother|groom_father|groom_mother)((?:\|[^|{}]+)*)\}|\{([a-z]+_solar_date)((?:\|[^|{}]+)*)\}")
        .expect("valid regex")
});
static FORMAT_FILTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:DD|D|MM|M|YYYY|YY|[\s./,-])+$").expect("valid regex"));

/// Short numeric date formats seen on invitations: day/month order with optional year, any separator.
static DATE_FORMATS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let parts: [&[&str]; 6] = [&["DD", "MM", "YYYY"], &["DD", "MM", "YY"], &["DD", "MM"], &["D", "M", "YYYY"], &["D", "M", "YY"], &["D", "M"]];
    [".", "/", "-", " "].iter().flat_map(|s| parts.iter().map(move |p| p.join(s))).collect()
});

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// A sample couple shown with 1-2 word names ("Anh Thư") means the box holds a given name, not a full
/// name (Vietnamese full names have 3+ words). Without a filter, the customer's full name would land
/// there, so the matching last1/last2 filter is added; the sample still renders identically.
fn short_name_filters(pattern: &str, sample_values: &BTreeMap<String, String>) -> String {
    NAME_PLACEHOLDER
        .replace_all(pattern, |c: &Captures| {
            let (field, chain) = (&c[1], &c[2]);
            if LAST_FILTER.is_match(chain) {
                return c[0].to_string();
            }
            let words = sample_values.get(field).map_or(0, |v| v.split_whitespace().count());
            if words == 1 || words == 2 { format!("{{{field}|last{words}{chain}}}") } else { c[0].to_string() }
        })
        .into_owned()
}

/// Variants of a date placeholder that uses a numeric format: the same date in every common format.
fn date_variants(field: &str, chain: &str) -> Vec<String> {
    let filters: Vec<&str> = chain.split('|').filter(|f| !f.is_empty()).collect();
    if !filters.iter().any(|f| FORMAT_FILTER.is_match(f)) {
        return vec![format!("{{{field}{chain}}}")];
    }
    let others: String = filters.iter().filter(|f| !FORMAT_FILTER.is_match(f)).map(|f| format!("|{f}")).collect();
    let mut variants = vec![format!("{{{field}{chain}}}")];
    for format in DATE_FORMATS.iter() {
        push_unique(&mut variants, format!("{{{field}|{format}{others}}}"));
    }
    variants
}

/// Variants of one person placeholder: any person field, with its own chain or a last1/last2 given name.
fn placeholder_variants(field: &str, chain: &str) -> Vec<String> {
    let rest = LAST_FILTER.replace_all(chain, "");
    let chains = [chain.to_string(), format!("|last1{rest}"), format!("|last2{rest}")];
    let ordered = std::iter::once(field).chain(PERSON_FIELDS.iter().copied().filter(|f| *f != field));
    let mut variants = Vec::new();
    for f in ordered {
        for c in &chains {
            push_unique(&mut variants, format!("{{{f}{c}}}"));
        }
    }
    variants
}

struct Slot {
    start: usize,
    end: usize,
    text: String,
    options: Vec<String>,
}

struct Search<'a> {
    pattern: &'a str,
    slots: &'a [Slot],
    sample: &'a str,
    sample_values: &'a BTreeMap<String, String>,
    best: Option<(String, usize)>,
}

impl Search<'_> {
    fn walk(&mut self, picked: &mut Vec<usize>) {
        let i = picked.len();
        if i == self.slots.len() {
            let mut candidate = String::with_capacity(self.pattern.len());
            let mut last = 0;
            let mut changes = 0;
            for (slot, &choice) in self.slots.iter().zip(picked.iter()) {
                let option = &slot.options[choice];
                candidate.push_str(&self.pattern[last..slot.start]);
                candidate.push_str(option);
                last = slot.end;
                if *option != slot.text {
                    changes += 1;
                }
            }
            candidate.push_str(&self.pattern[last..]);
            let better = self.best.as_ref().is_none_or(|(_, best)| changes < *best);
            if better && reproduces_sample(&candidate, self.sample_values, self.sample) {
                self.best = Some((candidate, changes));
            }
            return;
        }
        for choice in 0..self.slots[i].options.len() {
            picked.push(choice);
            self.walk(picked);
            picked.pop();
        }
    }
}

/// The AI often picks the wrong person (bride/groom swapped, a parent instead of the bride) or the wrong
/// given-name length. When its pattern does not rebuild the sample, the person placeholders are varied;
/// a variant that rebuilds the sample is provably right. Fewest changes win; unknown cases stay as they are.
fn repair_pattern(pattern: &str, sample: &str, sample_values: &BTreeMap<String, String>) -> String {
    let pattern = short_name_filters(pattern, sample_values);
    if reproduces_sample(&pattern, sample_values, sample) {
        return pattern;
    }
    let slots: Vec<Slot> = REPAIRABLE
        .captures_iter(&pattern)
        .map(|c| {
            let whole = c.get(0).expect("group 0 always exists");
            let options = match c.get(1) {
                Some(person) => placeholder_variants(person.as_str(), c.get(2).map_or("", |m| m.as_str())),
                None => date_variants(c.get(3).map_or("", |m| m.as_str()), c.get(4).map_or("", |m| m.as_str())),
            };
            Slot { start: whole.start(), end: whole.end(), text: whole.as_str().to_string(), options }
        })
        .collect();
    if slots.is_empty() || slots.len() > 3 {
        return pattern;
    }
    let mut search = Search { pattern: &pattern, slots: &slots, sample, sample_values, best: None };
    search.walk(&mut Vec::with_capacity(slots.len()));
    match search.best {
        Some((best, _)) => short_name_filters(&best, sample_values),
        None => pattern,
    }
}

/// One box per template text in template order; invalid or missing patterns fall back to "ai".
pub fn normalize_proposal(raw: &Value, texts: &[TemplateText]) -> Proposal {
    let list = |key: &str| raw.get(key).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut sample_values = BTreeMap::new();
    for item in list("sample_values") {
        let (Some(field), Some(value)) = (item.get("field").and_then(Value::as_str), item.get("value").and_then(Value::as_str)) else { continue };
        if is_map_field(field) && !value.trim().is_empty() {
            sample_values.insert(field.to_string(), value.trim().to_string());
        }
    }
    let mut by_id: HashMap<&str, &Value> = HashMap::new();
    for b in list("boxes") {
        if truthy(b.get("id")) {
            if let Some(id) = b.get("id").and_then(Value::as_str) {
                by_id.insert(id, b);
            }
        }
    }
    let boxes = texts
        .iter()
        .map(|t| {
            let b = by_id.get(t.element_id.as_str());
            let mut action = b.and_then(|b| b.get("action")).and_then(Value::as_str).and_then(BoxAction::parse).unwrap_or(BoxAction::Ai);
            let mut pattern = b.and_then(|b| b.get("pattern")).and_then(Value::as_str).map(str::to_string);
            let usable = pattern.as_deref().is_some_and(|p| !p.is_empty() && validate_pattern(p).is_empty());
            if action == BoxAction::Fill && !usable {
                action = BoxAction::Ai;
            }
            if action == BoxAction::Fill {
                pattern = pattern.map(|p| repair_pattern(&p, &t.text, &sample_values));
            }
            MapBox {
                element_id: t.element_id.clone(),
                page: t.page,
                sample: t.text.clone(),
                action,
                pattern: if action == BoxAction::Fill { pattern } else { None },
            }
        })
        .collect();
    Proposal { boxes, sample_values }
}

/// Asks Gemini for a draft map of the template's text boxes.
pub async fn propose_template_map(texts: &[TemplateText]) -> anyhow::Result<Proposal> {
    if texts.is_empty() {
        return Ok(Proposal { boxes: Vec::new(), sample_values: BTreeMap::new() });
    }
    let ids: Vec<String> = texts.iter().map(|t| t.element_id.clone()).collect();
    let raw: Value = generate_json(vec![GeminiPart::Text(build_prompt(texts))], build_schema(&ids)).await?;
    Ok(normalize_proposal(&raw, texts))
}
