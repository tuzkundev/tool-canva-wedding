use std::collections::HashMap;

use wedding_core::canva::oauth::{authorize_url, code_challenge, parse_request_target};
use wedding_core::config;

#[test]
fn pkce_challenge_is_unpadded_base64url_of_the_sha256_of_the_verifier() {
    // Expected value computed independently: base64.urlsafe_b64encode(sha256(verifier)).rstrip("=").
    assert_eq!(code_challenge("dBjftJeZ4CVP-mJ92K27uhbUJU1p1r_wW1gFWFOEjXk"), "ngF5GsXcbwljx6u133FFr3Xht9xooA_DuaX_3QwODtc");
}

#[test]
fn authorize_url_carries_pkce_scopes_and_redirect() {
    let url = url::Url::parse(&authorize_url("CHALLENGE", "STATE")).unwrap();
    assert_eq!(format!("{}://{}{}", url.scheme(), url.host_str().unwrap(), url.path()), config::CANVA_AUTHORIZE_URL);
    let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(params["code_challenge"], "CHALLENGE");
    assert_eq!(params["code_challenge_method"], "s256");
    assert_eq!(params["scope"], config::CANVA_SCOPES.join(" "));
    assert_eq!(params["response_type"], "code");
    assert_eq!(params["client_id"], config::CANVA_CLIENT_ID);
    assert_eq!(params["state"], "STATE");
    assert_eq!(params["redirect_uri"], config::REDIRECT_URI);
}

#[test]
fn reads_the_target_of_a_get_request() {
    let head = "GET /oauth/redirect?code=abc&state=xyz HTTP/1.1\r\nHost: 127.0.0.1:3210\r\n\r\n";
    assert_eq!(parse_request_target(head).as_deref(), Some("/oauth/redirect?code=abc&state=xyz"));
    assert_eq!(parse_request_target("POST /oauth/redirect HTTP/1.1\r\n\r\n"), None);
    assert_eq!(parse_request_target("garbage"), None);
}
