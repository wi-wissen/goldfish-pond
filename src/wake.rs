//! The wake service: Wake-on-LAN for the devices of a room, for example
//! before an update is handed out.
//!
//! `POST /wake` with `Authorization: Bearer <POND_WAKE_TOKEN>` and
//! `{"tenant": "lopsgy", "devices": ["aa:bb:cc:dd:ee:ff", ...]}` sends one
//! magic packet per device to the broadcast address of pond.json. The
//! container runs in the host network, because a broadcast from a bridge
//! network does not reach the school network.
//!
//! Until the sign-in service exists, callers prove themselves with one shared
//! token from the environment; the list of devices comes with the request
//! (later from the control service).

use crate::config::Config;
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::Arc;

pub const PORT: u16 = 8081;
pub const MAX_DEVICES: usize = 500;
pub const MIN_TOKEN_LENGTH: usize = 32;

/// Parses a MAC address written with colons or hyphens.
pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let parts: Vec<&str> = text.split([':', '-']).collect();
    if parts.len() != 6 || text.contains(':') && text.contains('-') {
        return None;
    }
    let mut mac = [0u8; 6];
    for (byte, part) in mac.iter_mut().zip(parts) {
        if part.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    Some(mac)
}

/// The magic packet: six bytes 0xFF, then the MAC address sixteen times.
pub fn magic_packet(mac: &[u8; 6]) -> [u8; 102] {
    let mut packet = [0xFFu8; 102];
    for chunk in packet[6..].chunks_mut(6) {
        chunk.copy_from_slice(mac);
    }
    packet
}

pub fn send(macs: &[[u8; 6]], broadcast: Ipv4Addr, port: u16) -> std::io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    let target = SocketAddrV4::new(broadcast, port);
    for mac in macs {
        socket.send_to(&magic_packet(mac), target)?;
    }
    Ok(())
}

/// Compares in constant time, so that the answer time tells nothing about
/// the token.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub struct WakeState {
    pub config: Config,
    pub token: String,
}

fn error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
}

async fn wake(
    State(state): State<Arc<WakeState>>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> (StatusCode, Json<Value>) {
    let given = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    if !same(given.as_bytes(), state.token.as_bytes()) {
        return error(StatusCode::UNAUTHORIZED, "missing or wrong token");
    }
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "the body must be JSON: {\"tenant\": ..., \"devices\": [...]}");
    };
    let tenant = body.get("tenant").and_then(Value::as_str).unwrap_or("");
    if !state.config.tenants.iter().any(|t| t == tenant) {
        return error(StatusCode::BAD_REQUEST, "unknown tenant");
    }
    let Some(devices) = body.get("devices").and_then(Value::as_array) else {
        return error(StatusCode::BAD_REQUEST, "\"devices\" must be a list of MAC addresses");
    };
    if devices.is_empty() || devices.len() > MAX_DEVICES {
        return error(StatusCode::BAD_REQUEST, "\"devices\" must hold 1 to 500 MAC addresses");
    }
    let mut macs = Vec::with_capacity(devices.len());
    for device in devices {
        match device.as_str().and_then(parse_mac) {
            Some(mac) => macs.push(mac),
            None => return error(StatusCode::BAD_REQUEST, &format!("not a MAC address: {device}")),
        }
    }
    let (broadcast, port) = (state.config.wake_broadcast, state.config.wake_port);
    match tokio::task::spawn_blocking(move || send(&macs, broadcast, port)).await {
        Ok(Ok(())) => (StatusCode::OK, Json(json!({ "sent": devices.len() }))),
        Ok(Err(e)) => error(StatusCode::INTERNAL_SERVER_ERROR, &format!("sending failed: {e}")),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "sending failed"),
    }
}

pub fn router(state: Arc<WakeState>) -> Router {
    Router::new().route("/wake", post(wake)).route("/healthz", get(|| async { "ok" })).with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[test]
    fn mac_addresses() {
        assert_eq!(parse_mac("aa:BB:0c:dd:ee:ff"), Some([0xaa, 0xbb, 0x0c, 0xdd, 0xee, 0xff]));
        assert_eq!(parse_mac("aa-bb-0c-dd-ee-ff"), Some([0xaa, 0xbb, 0x0c, 0xdd, 0xee, 0xff]));
        for bad in ["aa:bb:cc:dd:ee", "aa:bb:cc:dd:ee:fg", "aa:bb-cc:dd:ee:ff", "aabb.ccdd.eeff", "a:bb:cc:dd:ee:fff"] {
            assert_eq!(parse_mac(bad), None, "{bad}");
        }
    }

    #[test]
    fn packet_layout() {
        let mac = [1, 2, 3, 4, 5, 6];
        let packet = magic_packet(&mac);
        assert_eq!(&packet[..6], &[0xFF; 6]);
        for i in 0..16 {
            assert_eq!(&packet[6 + i * 6..12 + i * 6], &mac);
        }
    }

    fn state(port: u16) -> Arc<WakeState> {
        let text = format!(
            r#"{{"version": 1, "site": "local", "tenants": ["lopsgy"], "services": {{"wake": true}},
               "wake": {{"broadcast": "127.0.0.1", "port": {port}}}}}"#
        );
        let config = crate::config::parse("pond.json", text.as_bytes()).unwrap();
        Arc::new(WakeState { config, token: "t".repeat(40) })
    }

    async fn call(state: Arc<WakeState>, token: &str, body: &str) -> (StatusCode, Value) {
        let request = Request::post("/wake")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = router(state).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn sends_one_packet_per_device() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = r#"{"tenant": "lopsgy", "devices": ["aa:bb:cc:dd:ee:01", "aa:bb:cc:dd:ee:02"]}"#;
        let (status, answer) = call(state(port), &"t".repeat(40), body).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer["sent"], 2);
        let mut buffer = [0u8; 200];
        for last in [1u8, 2] {
            let (n, _) = listener.recv_from(&mut buffer).unwrap();
            assert_eq!(&buffer[..n], &magic_packet(&[0xaa, 0xbb, 0xcc, 0xdd, 0xee, last])[..]);
        }
    }

    #[tokio::test]
    async fn refuses_bad_requests() {
        let token = "t".repeat(40);
        let good = r#"{"tenant": "lopsgy", "devices": ["aa:bb:cc:dd:ee:01"]}"#;
        assert_eq!(call(state(9), "wrong", good).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(call(state(9), "", good).await.0, StatusCode::UNAUTHORIZED);
        let cases = [
            r#"{"tenant": "other", "devices": ["aa:bb:cc:dd:ee:01"]}"#,
            r#"{"tenant": "lopsgy", "devices": []}"#,
            r#"{"tenant": "lopsgy", "devices": ["nonsense"]}"#,
            r#"{"tenant": "lopsgy"}"#,
        ];
        for body in cases {
            assert_eq!(call(state(9), &token, body).await.0, StatusCode::BAD_REQUEST, "{body}");
        }
    }

    #[test]
    fn constant_time_compare() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd"));
        assert!(!same(b"abc", b"abcd"));
    }
}
