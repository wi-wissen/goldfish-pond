//! The core service, always on: tells devices what this server provides.
//!
//! `GET /.well-known/goldfish-pond` answers with the version, the site, the
//! tenants and the switched-on services; a device decides per service
//! whether to ask this server, the next one, or the origin.

use crate::config::Config;
use crate::{cache, wake};
use axum::{Json, Router, extract::State, routing::get};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const PORT: u16 = 8080;
/// The version of the answer's format; raised only for changes that older
/// devices cannot read.
pub const API: u64 = 1;

pub fn well_known(config: &Config) -> Value {
    let mut services = Map::new();
    for name in &config.services {
        let entry = match name.as_str() {
            "cache" => json!({ "port": cache::PORT }),
            "wake" => json!({ "port": wake::PORT, "path": "/wake" }),
            _ => json!({}),
        };
        services.insert(name.clone(), entry);
    }
    json!({
        "server": "goldfish-pond",
        "version": env!("CARGO_PKG_VERSION"),
        "api": API,
        "site": config.site.name(),
        "tenants": config.tenants,
        "services": services,
    })
}

pub fn router(config: Arc<Config>) -> Router {
    Router::new()
        .route("/.well-known/goldfish-pond", get(|State(c): State<Arc<Config>>| async move { Json(well_known(&c)) }))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn names_exactly_the_switched_on_services() {
        let text = r#"{"version": 1, "site": "local", "tenants": ["lopsgy", "other"],
            "services": {"cache": true, "wake": false}}"#;
        let config = Arc::new(crate::config::parse("pond.json", text.as_bytes()).unwrap());
        let request = Request::get("/.well-known/goldfish-pond").body(Body::empty()).unwrap();
        let response = router(config).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let answer: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(answer["server"], "goldfish-pond");
        assert_eq!(answer["api"], 1);
        assert_eq!(answer["site"], "local");
        assert_eq!(answer["tenants"], json!(["lopsgy", "other"]));
        assert_eq!(answer["services"], json!({"cache": {"port": 5000}}));
    }
}
