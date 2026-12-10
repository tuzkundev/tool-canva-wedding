use serde_json::{Value, json};
use wedding_core::ai::gemini::{GeminiPart, build_request_body, output_text, parse_output};

#[test]
fn request_body_matches_the_interactions_wire_format() {
    let schema = json!({ "type": "object", "properties": { "ok": { "type": "boolean" } } });
    let input = vec![
        GeminiPart::Text("Xin chào".to_string()),
        GeminiPart::Image { data: vec![0xff, 0xd8, 0xff], mime_type: "image/jpeg".to_string() },
    ];
    let body = build_request_body("gemini-test", &input, &schema);
    assert_eq!(
        body,
        json!({
            "model": "gemini-test",
            "input": [
                { "type": "text", "text": "Xin chào" },
                { "type": "image", "data": "/9j/", "mime_type": "image/jpeg" },
            ],
            "response_format": { "type": "text", "mime_type": "application/json", "schema": schema },
        })
    );
}

#[test]
fn pdf_is_sent_as_an_inline_document() {
    let body = build_request_body("gemini-test", &[GeminiPart::Pdf(b"%PDF".to_vec())], &json!({}));
    assert_eq!(body["input"][0], json!({ "type": "document", "data": "JVBERg==", "mime_type": "application/pdf" }));
}

#[test]
fn output_text_concatenates_model_output_text_parts() {
    let interaction = json!({
        "steps": [
            { "type": "user_input", "content": [{ "type": "text", "text": "ignored" }] },
            { "type": "model_output", "content": [{ "type": "text", "text": "{\"a\":" }, { "type": "image", "data": "x" }] },
            { "type": "thought" },
            { "type": "model_output", "content": [{ "type": "text", "text": "1}" }] },
        ]
    });
    assert_eq!(output_text(&interaction), "{\"a\":1}");
}

#[test]
fn output_text_prefers_the_top_level_output_text() {
    let interaction = json!({ "output_text": "{\"b\":2}", "steps": [{ "type": "model_output", "content": [{ "type": "text", "text": "x" }] }] });
    assert_eq!(output_text(&interaction), "{\"b\":2}");
    assert_eq!(output_text(&json!({})), "");
}

#[test]
fn parse_output_treats_empty_text_as_an_empty_object_and_rejects_garbage() {
    assert_eq!(parse_output::<Value>("").unwrap(), json!({}));
    assert_eq!(parse_output::<Value>("{\"x\":[1]}").unwrap(), json!({ "x": [1] }));
    let error = parse_output::<Value>("not json").unwrap_err();
    assert_eq!(error.to_string(), "Gemini trả về dữ liệu không đọc được. Hãy thử lại.");
}
