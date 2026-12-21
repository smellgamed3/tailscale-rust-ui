//! Cross-platform loopback TCP test verifying `Endpoint::TcpLoopback` + HTTP Basic Auth
//! (used by macOS official Tailscale `sameuserproof`).

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use ts_localapi::{Endpoint, LocalApiClient, encode_base64};

#[tokio::test]
async fn tcp_loopback_basic_auth_contract() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let expected_auth = format!("Basic {}", encode_base64(b":secret-token-123"));

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 4096];
        let n = socket.read(&mut buf).await.unwrap();
        let req = String::from_utf8_lossy(&buf[..n]);
        assert!(
            req.contains(&format!("authorization: {expected_auth}"))
                || req.contains(&format!("Authorization: {expected_auth}")),
            "missing Basic auth header in:\n{req}"
        );
        let body = r#"{"Version":"1.106.7","TUN":true,"BackendState":"Running","TailscaleIPs":["100.64.0.9"]}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
    });

    let client = LocalApiClient::from_endpoint(Endpoint::TcpLoopback {
        port,
        token: "secret-token-123".into(),
    });
    let st = client.status(true).await.unwrap();
    assert_eq!(st.backend_state, "Running");
    assert_eq!(st.tailscale_ips, vec!["100.64.0.9"]);
    server.await.unwrap();
}
