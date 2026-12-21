#![cfg(windows)]

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::sync::watch;
use ts_localapi::{
    DriveShare, LocalApiClient, MaskedPrefs, PinSet, PinSetRequest, PingType, PinnedDevice, Prefs,
    ServeConfig, StartOptions, TcpPortHandler, decode_dns_query_bytes, notify_opt,
};

#[derive(Debug, Clone)]
struct CapturedReq {
    method: String,
    path: String,
    host: String,
    body: String,
}

fn unique_pipe_name(tag: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!(r"\\.\pipe\ts-localapi-test-{tag}-{}-{nanos}", std::process::id())
}

async fn read_http_request<S: AsyncReadExt + Unpin>(stream: &mut S) -> Option<CapturedReq> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = header_str.split("\r\n");
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();

    let mut host = String::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("host") {
                host = v.trim().to_string();
            } else if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body_bytes = buf[header_end..].to_vec();
    while body_bytes.len() < content_length {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        body_bytes.extend_from_slice(&tmp[..n]);
    }
    body_bytes.truncate(content_length);

    Some(CapturedReq {
        method,
        path,
        host,
        body: String::from_utf8_lossy(&body_bytes).to_string(),
    })
}

fn spawn_mock_server(
    pipe_name: String,
) -> (
    Arc<Mutex<Vec<CapturedReq>>>,
    tokio::sync::oneshot::Sender<()>,
) {
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_bg = captured.clone();
    let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel();

    tokio::spawn(async move {
        let mut first = true;
        loop {
            let server = ServerOptions::new()
                .first_pipe_instance(first)
                .create(&pipe_name)
                .expect("create mock named pipe");
            first = false;

            let accepted = tokio::select! {
                _ = &mut stop_rx => break,
                res = server.connect() => res,
            };
            if accepted.is_err() {
                continue;
            }

            let captured_conn = captured_bg.clone();
            tokio::spawn(async move {
                let mut stream = server;
                let Some(req) = read_http_request(&mut stream).await else {
                    return;
                };
                assert_eq!(req.host, "local-tailscaled.sock");
                captured_conn.lock().unwrap().push(req.clone());

                let (status, content_type, body) = match (req.method.as_str(), req.path.as_str()) {
                    ("GET", "/localapi/v0/status") => (
                        "200 OK",
                        "application/json",
                        r#"{"Version":"1.106.7","TUN":false,"BackendState":"Running","HaveNodeKey":true,"AuthURL":"","TailscaleIPs":["100.64.0.6"],"Health":null,"MagicDNSSuffix":"tail.local13.top","CertDomains":null,"Peer":null,"Self":{"ID":"7","NodeID":7,"HostName":"GIS-AMDTOP","DNSName":"gis-amdtop.tail.local13.top.","OS":"windows","TailscaleIPs":["100.64.0.6"],"Addrs":null,"Tags":null,"Online":true,"ExitNodeOption":true}}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/status?peers=false") => (
                        "200 OK",
                        "application/json",
                        r#"{"Version":"1.106.7","TUN":false,"BackendState":"Running","Peer":null}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/prefs") => (
                        "200 OK",
                        "application/json",
                        r#"{"ControlURL":"https://hs.local13.top:32123","RouteAll":true,"CorpDNS":true,"WantRunning":true,"AdvertiseRoutes":["0.0.0.0/0","::/0"],"AdvertiseTags":null}"#.to_string(),
                    ),
                    ("PATCH", "/localapi/v0/prefs") => {
                        let v: serde_json::Value = serde_json::from_str(&req.body).unwrap();
                        assert!(v.get("Prefs").is_none(), "MaskedPrefs must be flat, not nested under Prefs");
                        (
                            "200 OK",
                            "application/json",
                            r#"{"ControlURL":"https://hs.local13.top:32123","RouteAll":false,"CorpDNS":true,"WantRunning":true,"ShieldsUp":true,"AdvertiseRoutes":null}"#.to_string(),
                        )
                    }
                    ("POST", "/localapi/v0/start") => ("204 No Content", "text/plain", String::new()),
                    ("POST", "/localapi/v0/login-interactive") => ("204 No Content", "text/plain", String::new()),
                    ("POST", "/localapi/v0/logout") => ("204 No Content", "text/plain", String::new()),
                    ("GET", "/localapi/v0/profiles/") => (
                        "200 OK",
                        "application/json",
                        r#"[{"ID":"c14a","Name":"gis","NetworkProfile":{"MagicDNSName":"tail.local13.top","DomainName":"hs.local13.top"},"ControlURL":"https://hs.local13.top:32123"}]"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/profiles/current") => (
                        "200 OK",
                        "application/json",
                        r#"{"ID":"c14a","Name":"gis","ControlURL":"https://hs.local13.top:32123"}"#.to_string(),
                    ),
                    ("PUT", "/localapi/v0/profiles/") => ("204 No Content", "text/plain", String::new()),
                    ("POST", "/localapi/v0/profiles/c14a") => ("204 No Content", "text/plain", String::new()),
                    ("DELETE", "/localapi/v0/profiles/c14a") => ("204 No Content", "text/plain", String::new()),
                    ("POST", p) if p.starts_with("/localapi/v0/set-use-exit-node-enabled") => {
                        ("204 No Content", "text/plain", String::new())
                    }
                    ("GET", "/localapi/v0/suggest-exit-node") => (
                        "200 OK",
                        "application/json",
                        r#"{"ID":"n123","Name":"exit-jp"}"#.to_string(),
                    ),
                    ("POST", p) if p.starts_with("/localapi/v0/ping?") => (
                        "200 OK",
                        "application/json",
                        r#"{"IP":"100.64.0.2","NodeName":"hw-x7","LatencySeconds":0.0125,"DERPRegionCode":"local13"}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/derpmap") => (
                        "200 OK",
                        "application/json",
                        r#"{"Regions":{"999":{"RegionID":999,"RegionCode":"local13","RegionName":"local13 Embedded DERP","Nodes":[{"Name":"999","RegionID":999,"HostName":"hs.local13.top","STUNPort":3478,"DERPPort":32123}]}}}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/dns-config") => (
                        "200 OK",
                        "application/json",
                        r#"{"Nameservers":["100.100.100.100"]}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/check-ip-forwarding") => (
                        "200 OK",
                        "application/json",
                        r#"{"Warning":""}"#.to_string(),
                    ),
                    ("POST", p) if p.starts_with("/localapi/v0/bugreport") => (
                        "200 OK",
                        "text/plain",
                        "BUG-12345-TEST\n".to_string(),
                    ),
                    ("GET", "/localapi/v0/pins") => (
                        "200 OK",
                        "application/json",
                        r#"{"Devices":[{"ID":"n2"}]}"#.to_string(),
                    ),
                    ("POST", "/localapi/v0/pins") => (
                        "200 OK",
                        "application/json",
                        r#"{"Devices":[{"ID":"n2"}],"ExitNodes":[{"ID":"n9"}]}"#.to_string(),
                    ),
                    ("POST", "/localapi/v0/suggest-exit-node?probe=true") => (
                        "200 OK",
                        "application/json",
                        r#"{"ID":"n123","Name":"exit-jp"}"#.to_string(),
                    ),
                    ("POST", "/localapi/v0/routecheck") => (
                        "200 OK",
                        "application/json",
                        r#"{"Reports":{}}"#.to_string(),
                    ),
                    ("POST", "/localapi/v0/reset-auth") => ("204 No Content", "text/plain", String::new()),
                    ("POST", p) if p.starts_with("/localapi/v0/set-expiry-sooner?expiry=") => ("200 OK", "text/plain", "done\n".to_string()),
                    ("POST", "/localapi/v0/disconnect-control") => ("200 OK", "text/plain", String::new()),
                    ("POST", "/localapi/v0/reload-config") => (
                        "200 OK",
                        "application/json",
                        r#"{"Reloaded":true,"Err":""}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/serve-config") => {
                        let body = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{}}"#;
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nEtag: \"etag-1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.flush().await;
                        return;
                    }
                    ("POST", "/localapi/v0/serve-config") => ("200 OK", "text/plain", String::new()),
                    ("POST", "/localapi/v0/query-feature?feature=funnel") => (
                        "200 OK",
                        "application/json",
                        r#"{"Complete":true}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/services") => ("200 OK", "application/json", "{}".to_string()),
                    ("GET", "/localapi/v0/appc-route-info") => ("200 OK", "application/json", "{}".to_string()),
                    ("GET", "/localapi/v0/drive/shares") => (
                        "200 OK",
                        "application/json",
                        r#"[{"Name":"docs","Path":"C:/docs","As":"gis"}]"#.to_string(),
                    ),
                    ("PUT", "/localapi/v0/drive/shares") => ("201 Created", "text/plain", String::new()),
                    ("POST", "/localapi/v0/drive/shares") => ("204 No Content", "text/plain", String::new()),
                    ("DELETE", "/localapi/v0/drive/shares") => ("204 No Content", "text/plain", String::new()),
                    ("GET", p) if p.starts_with("/localapi/v0/whois?addr=") => (
                        "200 OK",
                        "application/json",
                        r#"{"Node":{"ID":7},"UserProfile":{"ID":1,"LoginName":"gis"}}"#.to_string(),
                    ),
                    ("GET", p) if p.starts_with("/localapi/v0/dns-query?") => (
                        "200 OK",
                        "application/json",
                        r#"{"Bytes":"PvGFgAABAAEAAAAACmdpcy1hbWR0b3AEdGFpbAdsb2NhbDEzA3RvcAAAAQABCmdpcy1hbWR0b3AEdGFpbAdsb2NhbDEzA3RvcAAAAQABAAAABQAEZEAABg==","Resolvers":[{"Addr":"1.1.1.1"}]}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/dns-osconfig") => (
                        "200 OK",
                        "application/json",
                        r#"{"Nameservers":["1.1.1.1"],"SearchDomains":["tail.local13.top"],"MatchDomains":[]}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/cert-domains") => (
                        "200 OK",
                        "application/json",
                        r#"["host.ts.net"]"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/cert-status/host.ts.net") => (
                        "200 OK",
                        "application/json",
                        r#"{"Domain":"host.ts.net","Missing":false,"Expired":false}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/cert/host.ts.net?type=cert") => (
                        "200 OK",
                        "text/plain",
                        "-----BEGIN CERTIFICATE-----\nTEST\n-----END CERTIFICATE-----\n".to_string(),
                    ),
                    ("GET", "/localapi/v0/update/check") => (
                        "200 OK",
                        "application/json",
                        r#"{"RunningLatest":true}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/tka/status") => (
                        "200 OK",
                        "application/json",
                        r#"{"Enabled":false,"PublicKey":"nlpub:abc","NodeKeySigned":false}"#.to_string(),
                    ),
                    ("GET", p) if p.starts_with("/localapi/v0/tka/log") => (
                        "200 OK",
                        "application/json",
                        "[]".to_string(),
                    ),
                    ("POST", "/localapi/v0/tka/sign") => ("200 OK", "text/plain", String::new()),
                    ("GET", "/localapi/v0/policy/") => (
                        "200 OK",
                        "application/json",
                        r#"{"Summary":{"Scope":"User"}}"#.to_string(),
                    ),
                    ("POST", "/localapi/v0/policy/") => (
                        "200 OK",
                        "application/json",
                        r#"{"Summary":{"Scope":"User"}}"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/usermetrics") => (
                        "200 OK",
                        "text/plain",
                        "tailscaled_advertised_routes 0\n".to_string(),
                    ),
                    ("GET", "/localapi/v0/metrics") => (
                        "200 OK",
                        "text/plain",
                        "localapi_invalid_requests 0\n".to_string(),
                    ),
                    ("GET", "/localapi/v0/debug-portmap") => ("200 OK", "text/plain", "ok".to_string()),
                    ("GET", "/localapi/v0/debug-packet-filter-rules") => ("200 OK", "application/json", "[]".to_string()),
                    ("GET", p) if p.starts_with("/localapi/v0/debug-peer-endpoint-changes") => ("200 OK", "application/json", "[]".to_string()),
                    ("POST", p) if p.starts_with("/localapi/v0/component-debug-logging") => ("200 OK", "application/json", r#"{"Error":""}"#.to_string()),
                    ("GET", "/localapi/v0/logtap") => {
                        let chunk = "{\"text\":\"[logtap connected]\"}\n{\"text\":\"hello log\"}\n";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{chunk}\r\n0\r\n\r\n",
                            chunk.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.flush().await;
                        return;
                    }
                    ("GET", "/localapi/v0/file-targets") => (
                        "200 OK",
                        "application/json",
                        r#"[{"Node":{"ID":2,"StableID":"n2","Name":"phone.tail.local13.top.","ComputedName":"phone","Addresses":["100.64.0.2/32"],"Online":true},"PeerAPIURL":"http://100.64.0.2:12345"}]"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/files/") => (
                        "200 OK",
                        "application/json",
                        r#"[{"Name":"hello.txt","Size":11}]"#.to_string(),
                    ),
                    ("GET", "/localapi/v0/files/hello.txt") => (
                        "200 OK",
                        "application/octet-stream",
                        "hello world".to_string(),
                    ),
                    ("DELETE", "/localapi/v0/files/hello.txt") => (
                        "204 No Content",
                        "text/plain",
                        String::new(),
                    ),
                    ("PUT", p) if p.starts_with("/localapi/v0/file-put/n2/") => {
                        assert_eq!(req.body, "upload payload 123");
                        ("200 OK", "text/plain", String::new())
                    }
                    ("POST", p) if p.starts_with("/localapi/v0/resume-ipn-bus") => {
                        ("204 No Content", "text/plain", String::new())
                    }
                    ("GET", p) if p == format!("/localapi/v0/watch-ipn-bus?mask={}", notify_opt::DEFAULT_GUI_MASK) => {
                        ("400 Bad Request", "text/plain", "unsupported mask".to_string())
                    }
                    ("GET", p) if p == format!("/localapi/v0/watch-ipn-bus?mask={}", notify_opt::MINIMAL_MASK) => {
                        let chunk = "{\"Version\":\"1.106.7\",\"SessionID\":\"sess-1\",\"State\":6,\"BrowseToURL\":\"https://hs.local13.top:32123/register/abc\"}\n{\"Version\":\"1.106.7\",\"SessionID\":\"sess-1\",\"Suspended\":true}\n";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{chunk}\r\n0\r\n\r\n",
                            chunk.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.flush().await;
                        return;
                    }
                    _ => ("404 Not Found", "text/plain", format!("unexpected {} {}", req.method, req.path)),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.flush().await;
            });
        }
    });

    (captured, stop_tx)
}

#[tokio::test]
async fn mock_pipe_full_api_contract() {
    let pipe = unique_pipe_name("all");
    let (captured, stop_tx) = spawn_mock_server(pipe.clone());
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let client = LocalApiClient::new(&pipe);

    // Status (handles null Peer/Health/CertDomains/Addrs/Tags)
    let st = client.status(true).await.unwrap();
    assert_eq!(st.backend_state, "Running");
    assert_eq!(st.self_node.as_ref().unwrap().display_name(), "gis-amdtop");
    assert!(!st.tun);
    assert!(client.status(false).await.is_ok());

    // Prefs & flat MaskedPrefs verification
    let prefs = client.prefs().await.unwrap();
    assert!(prefs.is_custom_control_url());
    assert!(prefs.is_advertising_exit_node());

    let mut mp = MaskedPrefs::shields_up(true);
    mp.route_all = Some(false);
    mp.route_all_set = true;
    let updated = client.edit_prefs(&mp).await.unwrap();
    assert!(updated.shields_up);

    // Start (Headscale), login-interactive, logout
    let start_opts = StartOptions {
        update_prefs: Some(Prefs {
            control_url: "https://hs.example.com".into(),
            want_running: true,
            ..Default::default()
        }),
        auth_key: "hskey-test-123".into(),
        ..Default::default()
    };
    client.start(&start_opts).await.unwrap();
    client.login_interactive().await.unwrap();
    client.logout().await.unwrap();

    // Profiles CRUD
    let profs = client.profiles().await.unwrap();
    assert_eq!(profs.len(), 1);
    assert_eq!(profs[0].id, "c14a");
    let cur = client.current_profile().await.unwrap();
    assert_eq!(cur.display_account(), "gis");
    client.add_profile().await.unwrap();
    client.switch_profile("c14a").await.unwrap();
    client.delete_profile("c14a").await.unwrap();

    // Exit nodes & diagnostics
    client.set_use_exit_node_enabled(true).await.unwrap();
    let sug = client.suggest_exit_node().await.unwrap();
    assert_eq!(sug.id, "n123");
    let ping = client.ping("100.64.0.2", PingType::Disco, Some(64)).await.unwrap();
    assert!((ping.latency_ms() - 12.5).abs() < 0.01);
    let derp = client.derp_map().await.unwrap();
    assert_eq!(derp.regions["999"].region_code, "local13");
    let dns = client.dns_config().await.unwrap();
    assert!(dns.get("Nameservers").is_some());
    let fwd = client.check_ip_forwarding().await.unwrap();
    assert!(fwd.warning.is_empty());
    let bug = client.bugreport(Some("test")).await.unwrap();
    assert_eq!(bug, "BUG-12345-TEST");

    // Pins / Favorites
    let pins = client.pins().await.unwrap();
    assert!(pins.has_device("n2"));
    let updated_pins = client
        .set_pins(&PinSetRequest {
            pins: PinSet {
                devices: vec![PinnedDevice { id: "n2".into() }],
                ..Default::default()
            },
            devices_set: true,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(updated_pins.has_exit_node("n9"));

    // Extended exit node, lifecycle, serve, drive
    assert_eq!(client.suggest_exit_node_probe(true).await.unwrap().id, "n123");
    assert!(client.routecheck().await.is_ok());
    client.reset_auth().await.unwrap();
    client.set_expiry_sooner(123456789).await.unwrap();
    client.disconnect_control().await.unwrap();
    assert!(client.reload_config().await.unwrap().reloaded);

    let sc = client.serve_config().await.unwrap();
    assert_eq!(sc.etag.as_deref(), Some("\"etag-1\""));
    let mut new_sc = ServeConfig::default();
    new_sc.tcp.insert(
        "443".into(),
        TcpPortHandler {
            https: true,
            ..Default::default()
        },
    );
    client
        .set_serve_config(&new_sc, sc.etag.as_deref())
        .await
        .unwrap();
    assert!(client.query_feature("funnel").await.is_ok());
    assert!(client.services().await.is_ok());
    assert!(client.appc_route_info().await.is_ok());

    let shares = client.drive_shares().await.unwrap();
    assert_eq!(shares[0].name, "docs");
    assert_eq!(shares[0].as_user, "gis");
    client
        .drive_set_share(&DriveShare {
            name: "docs".into(),
            path: "C:/docs".into(),
            as_user: String::new(),
        })
        .await
        .unwrap();
    client.drive_rename_share("docs", "docs2").await.unwrap();
    client.drive_remove_share("docs2").await.unwrap();

    // WhoIs, DNS, Certs, Update, TKA, SysPolicy, Metrics, Debug, LogTap
    let who = client.whois("100.64.0.6").await.unwrap();
    assert_eq!(who.user_profile.unwrap().login_name, "gis");
    let dq = client.dns_query("gis-amdtop.tail.local13.top", "A").await.unwrap();
    let decoded = decode_dns_query_bytes(&dq.bytes).unwrap();
    assert_eq!(decoded.answers[0].data, "100.64.0.6");
    assert_eq!(client.dns_osconfig().await.unwrap().nameservers, vec!["1.1.1.1"]);
    assert_eq!(client.cert_domains().await.unwrap(), vec!["host.ts.net"]);
    assert!(!client.cert_status("host.ts.net").await.unwrap().missing);
    let cert_pem = client.cert_pem("host.ts.net", "cert").await.unwrap();
    assert!(String::from_utf8_lossy(&cert_pem).contains("BEGIN CERTIFICATE"));
    assert!(client.update_check().await.unwrap().running_latest);
    assert!(!client.tka_status().await.unwrap().enabled);
    assert!(client.tka_log(20).await.is_ok());
    client.tka_sign("nodekey:abc").await.unwrap();
    assert!(client.syspolicy(None).await.is_ok());
    assert!(client.reload_syspolicy(None).await.is_ok());
    assert!(client.user_metrics().await.unwrap().contains("tailscaled_advertised_routes"));
    assert!(client.debug_metrics().await.unwrap().contains("localapi_invalid_requests"));
    assert_eq!(client.debug_portmap().await.unwrap(), "ok");
    assert!(client.debug_packet_filter_rules().await.is_ok());
    assert!(client.debug_peer_endpoint_changes("100.64.0.2").await.is_ok());
    assert!(client.set_component_debug_logging("magicsock", 30).await.unwrap().error.is_empty());

    let (_lt_tx, lt_rx) = watch::channel(false);
    let mut log_lines = Vec::new();
    client
        .logtap(lt_rx, |l| log_lines.push(l))
        .await
        .unwrap();
    assert_eq!(log_lines.len(), 2);

    // New MaskedPrefs fields wire check
    let mp_ext = MaskedPrefs::auto_exit_node("any");
    let mp_json = serde_json::to_value(&mp_ext).unwrap();
    assert_eq!(mp_json["AutoExitNode"], "any");
    assert_eq!(mp_json["AutoExitNodeSet"], true);
    let mp_relay = MaskedPrefs::relay_server(Some(40000), vec!["1.2.3.4:40000".into()]);
    let relay_json = serde_json::to_value(&mp_relay).unwrap();
    assert_eq!(relay_json["RelayServerPort"], 40000);
    assert_eq!(relay_json["RelayServerPortSet"], true);

    // Taildrop
    let targets = client.file_targets().await.unwrap();
    assert_eq!(targets[0].node.stable_id, "n2");
    let waiting = client.waiting_files(None).await.unwrap();
    assert_eq!(waiting[0].name, "hello.txt");

    let tmp_dir = std::env::temp_dir().join(format!("ts-localapi-test-{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let dl_path = tmp_dir.join("hello.txt");
    let written = client.download_waiting_file("hello.txt", &dl_path).await.unwrap();
    assert_eq!(written, 11);
    assert_eq!(std::fs::read_to_string(&dl_path).unwrap(), "hello world");
    client.delete_waiting_file("hello.txt").await.unwrap();

    let upload_path = tmp_dir.join("upload.txt");
    std::fs::write(&upload_path, "upload payload 123").unwrap();
    let progress = Arc::new(Mutex::new(Vec::<(u64, u64)>::new()));
    let progress_cb = {
        let p = progress.clone();
        Arc::new(move |sent, total| {
            p.lock().unwrap().push((sent, total));
        })
    };
    client
        .put_file("n2", &upload_path, Some(progress_cb))
        .await
        .unwrap();
    assert!(progress.lock().unwrap().last().copied() == Some((18, 18)));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    // Watch IPN bus with 400 fallback and auto-resume on Suspended
    let (_stop_watch_tx, stop_watch_rx) = watch::channel(false);
    let mut events = Vec::new();
    client
        .watch_ipn_bus(notify_opt::DEFAULT_GUI_MASK, stop_watch_rx, |n| {
            events.push(n);
        })
        .await
        .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0].browse_to_url.as_deref(),
        Some("https://hs.local13.top:32123/register/abc")
    );
    assert!(events[1].suspended);

    // Wait briefly for async resume-ipn-bus spawn
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let seen_resume = captured
        .lock()
        .unwrap()
        .iter()
        .any(|r| r.method == "POST" && r.path.starts_with("/localapi/v0/resume-ipn-bus?session=sess-1"));
    assert!(seen_resume, "expected automatic resume-ipn-bus POST");

    // Verify MaskedPrefs wire serialization directly
    let raw_patch = captured
        .lock()
        .unwrap()
        .iter()
        .find(|r| r.method == "PATCH" && r.path == "/localapi/v0/prefs")
        .unwrap()
        .body
        .clone();
    let json_val: serde_json::Value = serde_json::from_str(&raw_patch).unwrap();
    assert_eq!(json_val["ShieldsUp"], true);
    assert_eq!(json_val["ShieldsUpSet"], true);
    assert_eq!(json_val["RouteAll"], false);
    assert_eq!(json_val["RouteAllSet"], true);
    assert!(json_val.get("ControlURL").is_none());

    let _ = stop_tx.send(());
}
