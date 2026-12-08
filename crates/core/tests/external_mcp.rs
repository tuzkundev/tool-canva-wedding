use serde_json::json;
use wedding_core::canva::mcp::{parse_concatenated_json, parse_rpc_body};

#[test]
fn parses_back_to_back_json_objects() {
    let values = parse_concatenated_json(r#"{"id":"a","name":"x"}{"id":"b","tags":[1,2]}"#).unwrap();
    assert_eq!(values, vec![json!({ "id": "a", "name": "x" }), json!({ "id": "b", "tags": [1, 2] })]);
}

#[test]
fn ignores_brackets_and_escaped_quotes_inside_strings() {
    let values = parse_concatenated_json(r#"{"t":"a } [ \" { b"} [1,{"c":"]"}]"#).unwrap();
    assert_eq!(values, vec![json!({ "t": "a } [ \" { b" }), json!([1, { "c": "]" }])]);
}

#[test]
fn keeps_unicode_text_intact() {
    let values = parse_concatenated_json(r#"{"name":"Ảnh cưới – Áo dài"}"#).unwrap();
    assert_eq!(values, vec![json!({ "name": "Ảnh cưới – Áo dài" })]);
}

#[test]
fn returns_nothing_for_text_without_json() {
    assert!(parse_concatenated_json("no json here").unwrap().is_empty());
    assert!(parse_concatenated_json("").unwrap().is_empty());
}

#[test]
fn parses_sse_and_plain_rpc_replies() {
    let sse = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\r\n\r\n";
    assert_eq!(parse_rpc_body(sse).unwrap(), json!({ "jsonrpc": "2.0", "id": 1, "result": {} }));
    assert_eq!(parse_rpc_body("{\"id\":2}").unwrap(), json!({ "id": 2 }));
    assert_eq!(parse_rpc_body("").unwrap(), json!({}));
    assert!(parse_rpc_body("<html>").is_err());
}
