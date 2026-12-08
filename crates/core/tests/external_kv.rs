use wedding_core::templates::kv_store::{CLOUDFLARE_API_BASE, KvStore, keys_url, namespace_url, value_url};

const NS: &str = "https://api.cloudflare.com/client/v4/accounts/ACC/storage/kv/namespaces/NS";

#[test]
fn builds_namespace_value_and_key_listing_urls() {
    assert_eq!(namespace_url(CLOUDFLARE_API_BASE, "ACC", "NS"), NS);
    assert_eq!(value_url(NS, "template-maps/DAF123"), format!("{NS}/values/template-maps%2FDAF123"));
    assert_eq!(value_url(NS, "mẫu 1"), format!("{NS}/values/m%E1%BA%ABu%201"));
    assert_eq!(keys_url(NS, "template-maps/", None), format!("{NS}/keys?prefix=template-maps%2F"));
    assert_eq!(keys_url(NS, "", Some("abc=")), format!("{NS}/keys?prefix=&cursor=abc%3D"));
    assert_eq!(keys_url(NS, "p", Some("")), format!("{NS}/keys?prefix=p"));
}

#[tokio::test]
async fn without_a_token_every_call_is_a_local_no_op() {
    // The unroutable base proves no request is made.
    let store = KvStore::new("http://0.0.0.0:9/none", "");
    assert!(!store.is_enabled());
    assert_eq!(store.get("k").await.unwrap(), None);
    store.put("k", "v").await.unwrap();
    assert!(store.list("").await.unwrap().is_empty());
}
