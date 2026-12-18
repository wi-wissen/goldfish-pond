//! The cache service: a pull-through cache for the system image, run by zot
//! (https://zotregistry.dev) in its own container. This module writes zot's
//! configuration from pond.json.
//!
//! zot fetches an image from its origin registry the first time a device
//! asks for it ("onDemand") and serves it from its own storage afterwards.
//! Only the images listed in pond.json are fetched; anonymous clients may
//! read but never push.

use crate::config::Config;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const PORT: u16 = 5000;
/// Where the cache keeps the image layers inside its container.
pub const STORAGE: &str = "/var/lib/registry";

pub fn zot_config(config: &Config) -> Value {
    // One upstream entry per registry host, with the repositories to keep.
    let mut hosts: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for image in &config.cache_images {
        hosts.entry(&image.host).or_default().push(json!({ "prefix": image.repository }));
    }
    let registries: Vec<Value> = hosts
        .into_iter()
        .map(|(host, content)| {
            json!({
                "urls": [format!("https://{host}")],
                "onDemand": true,
                "tlsVerify": true,
                "maxRetries": 3,
                "retryDelay": "30s",
                "content": content,
            })
        })
        .collect();
    json!({
        "distSpecVersion": "1.1.1",
        "storage": { "rootDirectory": STORAGE, "dedupe": true, "gc": true },
        "http": {
            "address": "0.0.0.0",
            "port": PORT.to_string(),
            // Keep Docker-format images as they are, so that their digests
            // stay those of the origin (zot would convert them to OCI).
            "compat": ["docker2s2"],
            "accessControl": {
                "repositories": { "**": { "anonymousPolicy": ["read"] } }
            }
        },
        "log": { "level": "info" },
        "extensions": {
            "sync": { "enable": true, "registries": registries }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    #[test]
    fn one_upstream_per_host_read_only() {
        let text = r#"{"version": 1, "site": "local", "tenants": ["ab"], "services": {"cache": true},
            "cache": {"images": ["ghcr.io/a/os", "quay.io/b/os2", "ghcr.io/c/os3"]}}"#;
        let zot = zot_config(&parse("pond.json", text.as_bytes()).unwrap());
        let registries = zot["extensions"]["sync"]["registries"].as_array().unwrap();
        assert_eq!(registries.len(), 2);
        assert_eq!(registries[0]["urls"][0], "https://ghcr.io");
        assert_eq!(registries[0]["content"], json!([{"prefix": "a/os"}, {"prefix": "c/os3"}]));
        assert_eq!(registries[1]["urls"][0], "https://quay.io");
        assert_eq!(registries[0]["tlsVerify"], true);
        assert_eq!(zot["http"]["accessControl"]["repositories"]["**"]["anonymousPolicy"], json!(["read"]));
        assert_eq!(zot["http"]["port"], "5000");
        assert_eq!(zot["http"]["compat"], json!(["docker2s2"]));
    }
}
