use std::time::Duration;

use tokio::sync::watch;
use ts_localapi::{LocalApiClient, PingType, auto_select_pipe, notify_opt};

/// Strictly read-only integration test against the local running `tailscaled` daemon.
/// Never performs any mutating calls (no start/stop/logout/prefs/profile edits).
#[tokio::test]
async fn live_daemon_readonly_smoke() {
    let Ok(pipe) = auto_select_pipe(None) else {
        eprintln!("Skipping live_daemon_readonly_smoke: no tailscaled named pipe found");
        return;
    };
    eprintln!("Connected to live pipe: {} ({:?})", pipe.path, pipe.kind);

    let client = LocalApiClient::new(&pipe.path);

    let status = client.status(true).await.expect("status");
    assert!(!status.version.is_empty());
    assert!(!status.backend_state.is_empty());
    eprintln!(
        "Live status: state={} version={} tun={} tailnet={:?} self_ips={:?} peers={}",
        status.backend_state,
        status.version,
        status.tun,
        status.current_tailnet.as_ref().map(|t| &t.name),
        status.tailscale_ips,
        status.peer.len()
    );

    let prefs = client.prefs().await.expect("prefs");
    eprintln!(
        "Live prefs: control_url={} want_running={} corp_dns={} route_all={}",
        prefs.control_url, prefs.want_running, prefs.corp_dns, prefs.route_all
    );

    let profiles = client.profiles().await.expect("profiles");
    let current = client.current_profile().await.expect("current_profile");
    eprintln!(
        "Live profiles: count={} current_id={} account={}",
        profiles.len(),
        current.id,
        current.display_account()
    );

    let derp = client.derp_map().await.expect("derp_map");
    eprintln!("Live DERP regions: {}", derp.regions.len());

    let _dns = client.dns_config().await;
    let _fwd = client.check_ip_forwarding().await.expect("check_ip_forwarding");
    let _targets = client.file_targets().await.expect("file_targets");
    let _waiting = client.waiting_files(None).await.expect("waiting_files");
    let _sug = client.suggest_exit_node().await;

    // Extended read-only endpoints
    let _pins = client.pins().await.expect("pins");
    let _sc = client.serve_config().await.expect("serve_config");
    let _services = client.services().await.expect("services");
    let _appc = client.appc_route_info().await.expect("appc_route_info");
    let _certs = client.cert_domains().await.expect("cert_domains");
    let _tka = client.tka_status().await.expect("tka_status");
    let _pol = client.syspolicy(None).await.expect("syspolicy");
    let _upd = client.update_check().await.expect("update_check");
    let metrics = client.user_metrics().await.expect("user_metrics");
    assert!(!metrics.is_empty());
    // drive/shares may return 403 when ACL lacks drive:share — must not panic
    let _drive = client.drive_shares().await;

    if let Some(ip) = status.tailscale_ips.first() {
        let who = client.whois(ip).await.expect("whois self");
        assert!(who.user_profile.is_some());
        if let Some(self_n) = &status.self_node {
            let dns_name = self_n.dns_name.trim_end_matches('.');
            if !dns_name.is_empty() {
                let dq = client.dns_query(dns_name, "A").await.expect("dns_query");
                let decoded = ts_localapi::decode_dns_query_bytes(&dq.bytes).expect("decode dns");
                eprintln!("Live DNS query {} => {:?}", dns_name, decoded.answers);
                assert!(!decoded.answers.is_empty());
            }
        }
        let ping = client
            .ping(ip, PingType::Disco, None)
            .await
            .expect("self ping");
        assert!(ping.is_local_ip);
    }

    // Receive initial watch-ipn-bus frame and cancel cleanly
    let (stop_tx, stop_rx) = watch::channel(false);
    let stop_tx_cb = stop_tx.clone();
    let got_initial = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let got_initial_cb = got_initial.clone();

    let watch_task = tokio::spawn(async move {
        let _ = client
            .watch_ipn_bus(notify_opt::DEFAULT_GUI_MASK, stop_rx, move |n| {
                if n.state.is_some() || n.initial_status.is_some() {
                    got_initial_cb.store(true, std::sync::atomic::Ordering::SeqCst);
                    let _ = stop_tx_cb.send(true);
                }
            })
            .await;
    });

    tokio::time::sleep(Duration::from_secs(3)).await;
    let _ = stop_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(2), watch_task).await;

    assert!(
        got_initial.load(std::sync::atomic::Ordering::SeqCst),
        "expected initial watch-ipn-bus notification"
    );
}
