//! Cross-platform `tailscaled` process inspector, CLI locator, netcheck runner,
//! SSH/RDP launchers, and portable dev-daemon launcher builder.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::time::Duration;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::AppConfig;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DaemonProcessInfo {
    pub pid: u32,
    pub exe_path: String,
    pub command_line: String,
    pub tun_mode: String,
    pub statedir: String,
    pub socks5_server: String,
    pub http_proxy: String,
    pub wg_port: String,
    pub windows_mode: String,
    pub socket: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonLauncherConfig {
    pub tailscaled_path: String,
    pub statedir: String,
    pub tun_mode: String,
    pub socks5_addr: String,
    pub http_proxy_addr: String,
    pub wg_port: String,
    #[serde(default)]
    pub socket_path: String,
    pub windows_dev_mode: bool,
    pub no_logs_no_support: bool,
}

impl Default for DaemonLauncherConfig {
    fn default() -> Self {
        Self {
            tailscaled_path: String::new(),
            statedir: String::new(),
            tun_mode: "userspace-networking".to_string(),
            socks5_addr: String::new(),
            http_proxy_addr: String::new(),
            wg_port: String::new(),
            socket_path: String::new(),
            windows_dev_mode: cfg!(windows),
            no_logs_no_support: false,
        }
    }
}

impl DaemonLauncherConfig {
    pub fn build_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if !self.tun_mode.trim().is_empty() {
            args.push(format!("--tun={}", self.tun_mode.trim()));
        }
        if !self.statedir.trim().is_empty() {
            args.push(format!("--statedir={}", self.statedir.trim()));
        }
        if !self.socks5_addr.trim().is_empty() {
            args.push(format!("--socks5-server={}", self.socks5_addr.trim()));
        }
        if !self.http_proxy_addr.trim().is_empty() {
            args.push(format!(
                "--outbound-http-proxy-listen={}",
                self.http_proxy_addr.trim()
            ));
        }
        if !self.wg_port.trim().is_empty() {
            args.push(format!("--port={}", self.wg_port.trim()));
        }
        if !self.socket_path.trim().is_empty() {
            args.push(format!("--socket={}", self.socket_path.trim()));
        }
        #[cfg(windows)]
        if self.windows_dev_mode {
            args.push("--windows-mode=dev".to_string());
        }
        if self.no_logs_no_support {
            args.push("--no-logs-no-support".to_string());
        }
        args
    }

    pub fn spawn_daemon(&self) -> anyhow::Result<u32> {
        let exe = self.tailscaled_path.trim();
        if exe.is_empty() {
            anyhow::bail!("tailscaled path is empty");
        }
        let mut cmd = Command::new(exe);
        cmd.args(self.build_args());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let child = cmd.spawn()?;
        Ok(child.id())
    }
}

fn find_next_flag_boundary(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b' ' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            let next = bytes.get(i + 2).copied();
            if let Some(b) = next {
                if b.is_ascii_alphabetic() {
                    return Some(i);
                }
                if b == b'-'
                    && bytes
                        .get(i + 3)
                        .is_some_and(|c| c.is_ascii_alphabetic())
                {
                    return Some(i);
                }
            }
        }
    }
    None
}

#[cfg(any(not(windows), test))]
fn extract_exe_from_cmdline(cmdline: &str) -> &str {
    let trimmed = cmdline.trim();
    if let Some(end) = find_next_flag_boundary(trimmed) {
        trimmed[..end].trim()
    } else {
        trimmed
    }
}

#[cfg(any(not(windows), test))]
fn is_daemon_cmdline(cmdline: &str) -> bool {
    let exe = extract_exe_from_cmdline(cmdline);
    let base = Path::new(exe).file_name().and_then(|n| n.to_str());
    base == Some("tailscaled") || exe.contains("IPNExtension")
}

fn extract_flag_value(cmdline: &str, flag: &str) -> String {
    let parse_rest = |rest: &str| -> String {
        if let Some(stripped) = rest.strip_prefix('"') {
            return stripped.split('"').next().unwrap_or("").trim().to_string();
        }
        if let Some(stripped) = rest.strip_prefix('\'') {
            return stripped.split('\'').next().unwrap_or("").trim().to_string();
        }
        if let Some(end) = find_next_flag_boundary(rest) {
            return rest[..end].trim().to_string();
        }
        rest.trim().to_string()
    };

    let needle = format!("{flag}=");
    if let Some(pos) = cmdline.find(&needle) {
        return parse_rest(&cmdline[pos + needle.len()..]);
    }
    let needle_space = format!("{flag} ");
    if let Some(pos) = cmdline.find(&needle_space) {
        return parse_rest(cmdline[pos + needle_space.len()..].trim_start());
    }
    String::new()
}

fn parse_process_info(pid: u32, exe_path: String, cl: String) -> DaemonProcessInfo {
    let statedir = {
        let sd = extract_flag_value(&cl, "--statedir");
        if sd.is_empty() {
            extract_flag_value(&cl, "--state")
        } else {
            sd
        }
    };
    DaemonProcessInfo {
        pid,
        exe_path,
        tun_mode: extract_flag_value(&cl, "--tun"),
        statedir,
        socks5_server: extract_flag_value(&cl, "--socks5-server"),
        http_proxy: extract_flag_value(&cl, "--outbound-http-proxy-listen"),
        wg_port: extract_flag_value(&cl, "--port"),
        windows_mode: extract_flag_value(&cl, "--windows-mode"),
        socket: extract_flag_value(&cl, "--socket"),
        command_line: cl,
    }
}

#[cfg(windows)]
pub fn inspect_daemon_processes() -> Vec<DaemonProcessInfo> {
    let script = r#"@(Get-CimInstance Win32_Process -Filter "Name='tailscaled.exe'" | ForEach-Object { [PSCustomObject]@{ pid = $_.ProcessId; exe_path = [string]$_.ExecutablePath; command_line = [string]$_.CommandLine } }) | ConvertTo-Json -Compress"#;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    cmd.creation_flags(CREATE_NO_WINDOW);

    let Ok(output) = cmd.output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() || text == "null" {
        return Vec::new();
    }

    #[derive(Deserialize)]
    struct RawProc {
        pid: u32,
        exe_path: Option<String>,
        command_line: Option<String>,
    }

    let raw_list: Vec<RawProc> = if text.starts_with('[') {
        serde_json::from_str(&text).unwrap_or_default()
    } else {
        serde_json::from_str::<RawProc>(&text)
            .map(|p| vec![p])
            .unwrap_or_default()
    };

    raw_list
        .into_iter()
        .map(|r| {
            parse_process_info(
                r.pid,
                r.exe_path.unwrap_or_default(),
                r.command_line.unwrap_or_default(),
            )
        })
        .collect()
}

#[cfg(not(windows))]
pub fn inspect_daemon_processes() -> Vec<DaemonProcessInfo> {
    let Ok(output) = Command::new("ps")
        .args(["-ax", "-o", "pid=,command="])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut list = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some((pid_s, cmd)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let cmd = cmd.trim();
        if !is_daemon_cmdline(cmd) {
            continue;
        }
        let Ok(pid) = pid_s.parse::<u32>() else {
            continue;
        };
        let exe_path = extract_exe_from_cmdline(cmd).to_string();
        list.push(parse_process_info(pid, exe_path, cmd.to_string()));
    }
    list
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TailscaleCli {
    pub path: PathBuf,
    pub use_be_cli_env: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundledTailscaledInfo {
    pub path: PathBuf,
    pub version: Option<String>,
}

pub fn find_bundled_tailscaled() -> Option<PathBuf> {
    #[cfg(windows)]
    let bin_name = "tailscaled.exe";
    #[cfg(not(windows))]
    let bin_name = "tailscaled";

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sidecar = dir.join(bin_name);
        if sidecar.exists() {
            return Some(sidecar);
        }
    }

    let triple = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "x86_64-pc-windows-msvc.exe"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "aarch64-apple-darwin"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "x86_64-apple-darwin"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "aarch64-unknown-linux-gnu"
    } else {
        "x86_64-unknown-linux-gnu"
    };
    let dev_name = format!("tailscaled-{triple}");
    let dev_paths = [
        PathBuf::from("src-tauri/binaries").join(&dev_name),
        PathBuf::from("binaries").join(&dev_name),
    ];
    for p in dev_paths {
        if p.exists() {
            return std::fs::canonicalize(&p).ok().or(Some(p));
        }
    }
    None
}

pub fn probe_tailscaled_version(path: &Path) -> Option<String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    let combined = if !out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stdout).to_string()
    } else {
        String::from_utf8_lossy(&out.stderr).to_string()
    };
    combined
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(ToString::to_string)
}

pub fn detect_bundled_tailscaled() -> Option<BundledTailscaledInfo> {
    let path = find_bundled_tailscaled()?;
    let version = probe_tailscaled_version(&path);
    Some(BundledTailscaledInfo { path, version })
}

pub fn build_managed_args_for_platform(
    cfg: &AppConfig,
    state_dir: &Path,
    socket_path: &str,
    is_windows: bool,
) -> Vec<String> {
    let tun = if cfg.bundled_tun_mode.trim().is_empty() {
        "userspace-networking"
    } else {
        cfg.bundled_tun_mode.trim()
    };
    let mut args = vec![
        format!("--tun={tun}"),
        format!("--statedir={}", state_dir.display()),
    ];
    if is_windows {
        args.push("--windows-mode=dev".to_string());
        let default_pipe = ts_localapi::pipe::windows_dev_pipe().unwrap_or_default();
        if !socket_path.trim().is_empty()
            && !socket_path.trim().eq_ignore_ascii_case(default_pipe.trim())
        {
            args.push(format!("--socket={}", socket_path.trim()));
        }
    } else if !socket_path.trim().is_empty() {
        args.push(format!("--socket={}", socket_path.trim()));
    }
    if !cfg.bundled_socks5_addr.trim().is_empty() {
        args.push(format!("--socks5-server={}", cfg.bundled_socks5_addr.trim()));
    }
    if !cfg.bundled_http_proxy_addr.trim().is_empty() {
        args.push(format!(
            "--outbound-http-proxy-listen={}",
            cfg.bundled_http_proxy_addr.trim()
        ));
    }
    if cfg.bundled_no_logs_no_support {
        args.push("--no-logs-no-support".to_string());
    }
    args
}

pub struct ManagedDaemon {
    child: Option<Child>,
    pub pid: Option<u32>,
    pub state_dir: PathBuf,
    pub socket_path: String,
    pub log_path: PathBuf,
}

impl Default for ManagedDaemon {
    fn default() -> Self {
        Self::new()
    }
}

impl ManagedDaemon {
    pub fn default_state_dir() -> PathBuf {
        AppConfig::config_dir().join("tailscaled-state")
    }

    pub fn default_log_path() -> PathBuf {
        AppConfig::config_dir().join("tailscaled.log")
    }

    pub fn default_socket_path() -> String {
        #[cfg(windows)]
        {
            ts_localapi::pipe::windows_dev_pipe().unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            Self::default_state_dir()
                .join("tailscaled.sock")
                .to_string_lossy()
                .to_string()
        }
    }

    pub fn new() -> Self {
        Self {
            child: None,
            pid: None,
            state_dir: Self::default_state_dir(),
            socket_path: Self::default_socket_path(),
            log_path: Self::default_log_path(),
        }
    }

    pub fn is_running(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.child = None;
                    self.pid = None;
                    return false;
                }
            }
        }
        false
    }

    pub fn start(&mut self, bin_path: &Path, cfg: &AppConfig) -> anyhow::Result<u32> {
        if self.is_running()
            && let Some(pid) = self.pid
        {
            return Ok(pid);
        }
        std::fs::create_dir_all(&self.state_dir)?;
        if let Some(parent) = self.log_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let log_out = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_path)?;
        let log_err = log_out.try_clone()?;

        let args = build_managed_args_for_platform(
            cfg,
            &self.state_dir,
            &self.socket_path,
            cfg!(windows),
        );
        let mut cmd = Command::new(bin_path);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_out))
            .stderr(Stdio::from(log_err));
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd.spawn()?;
        let pid = child.id();
        self.pid = Some(pid);
        self.child = Some(child);
        tracing::info!(
            "Started bundled tailscaled (PID {pid}): {} {}",
            bin_path.display(),
            args.join(" ")
        );
        Ok(pid)
    }

    pub fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            self.pid = None;
            return;
        };
        let pid = child.id();
        #[cfg(unix)]
        {
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status();
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if let Ok(Some(_)) = child.try_wait() {
                    self.pid = None;
                    tracing::info!("Stopped bundled tailscaled (PID {pid}) gracefully");
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        self.pid = None;
        tracing::info!("Stopped bundled tailscaled (PID {pid})");
    }

    pub fn tail_log(&self, max_lines: usize) -> String {
        let Ok(raw) = std::fs::read_to_string(&self.log_path) else {
            return String::new();
        };
        let lines: Vec<&str> = raw.lines().collect();
        let start = lines.len().saturating_sub(max_lines);
        lines[start..].join("\n")
    }
}

pub fn find_tailscale_cli(
    procs: &[DaemonProcessInfo],
    bundled_tailscaled: Option<&Path>,
) -> Option<TailscaleCli> {
    #[cfg(windows)]
    let bin_name = "tailscale.exe";
    #[cfg(not(windows))]
    let bin_name = "tailscale";

    for p in procs {
        if !p.exe_path.is_empty()
            && let Some(parent) = Path::new(&p.exe_path).parent()
        {
            let cand = parent.join(bin_name);
            if cand.exists() {
                return Some(TailscaleCli {
                    path: cand,
                    use_be_cli_env: false,
                });
            }
        }
    }

    #[cfg(windows)]
    {
        let std_path = PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe");
        if std_path.exists() {
            return Some(TailscaleCli {
                path: std_path,
                use_be_cli_env: false,
            });
        }
        let mut cmd = Command::new("where");
        cmd.arg(bin_name);
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output()
            && out.status.success()
        {
            let first = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if !first.is_empty() && Path::new(&first).exists() {
                return Some(TailscaleCli {
                    path: PathBuf::from(first),
                    use_be_cli_env: false,
                });
            }
        }
    }

    #[cfg(not(windows))]
    {
        for p in [
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
            "/opt/homebrew/bin/tailscale",
            "/usr/local/bin/tailscale",
        ] {
            let path = PathBuf::from(p);
            if path.exists() {
                return Some(TailscaleCli {
                    path,
                    use_be_cli_env: false,
                });
            }
        }
        if let Ok(out) = Command::new("which").arg(bin_name).output()
            && out.status.success()
        {
            let first = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if !first.is_empty() && Path::new(&first).exists() {
                return Some(TailscaleCli {
                    path: PathBuf::from(first),
                    use_be_cli_env: false,
                });
            }
        }
    }

    bundled_tailscaled.filter(|p| p.exists()).map(|p| TailscaleCli {
        path: p.to_path_buf(),
        use_be_cli_env: true,
    })
}

pub fn run_netcheck(cli: &TailscaleCli, socket: Option<&str>) -> anyhow::Result<String> {
    let mut cmd = Command::new(&cli.path);
    if cli.use_be_cli_env {
        cmd.env("TS_BE_CLI", "true");
    }
    if let Some(s) = socket.filter(|s| !s.trim().is_empty() && !s.starts_with("tcp://")) {
        cmd.arg("--socket").arg(s.trim());
    }
    cmd.args(["netcheck", "--format=json"]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !stdout.is_empty() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&stdout) {
            return Ok(serde_json::to_string_pretty(&v).unwrap_or(stdout));
        }
        return Ok(stdout);
    }
    if !stderr.is_empty() {
        anyhow::bail!("{stderr}");
    }
    anyhow::bail!("netcheck produced no output")
}

pub fn launch_ssh(
    cli: Option<&TailscaleCli>,
    socket: Option<&str>,
    target: &str,
) -> anyhow::Result<()> {
    let t = target.trim();
    if t.is_empty() {
        anyhow::bail!("SSH target is empty");
    }
    let command_str = if let Some(cli) = cli {
        let prefix = if cli.use_be_cli_env {
            #[cfg(windows)]
            {
                "set TS_BE_CLI=true && "
            }
            #[cfg(not(windows))]
            {
                "TS_BE_CLI=true "
            }
        } else {
            ""
        };
        if let Some(s) = socket.filter(|s| !s.trim().is_empty() && !s.starts_with("tcp://")) {
            format!(
                "{prefix}\"{}\" --socket \"{}\" ssh {}",
                cli.path.display(),
                s.trim(),
                t
            )
        } else {
            format!("{prefix}\"{}\" ssh {}", cli.path.display(), t)
        }
    } else {
        format!("ssh {t}")
    };

    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/c", "start", "Tailscale SSH", "cmd", "/k", &command_str])
            .spawn()?;
    }

    #[cfg(target_os = "macos")]
    {
        let escaped = command_str.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("tell application \"Terminal\" to do script \"{escaped}\"");
        Command::new("osascript")
            .args(["-e", &script])
            .spawn()?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("sh").args(["-c", &command_str]).spawn()?;
    }

    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadscaleProbeResult {
    pub ok: bool,
    pub normalized_url: String,
    pub http_status: Option<u16>,
    pub latency_ms: u64,
    pub noise_public_key: Option<String>,
    pub message: String,
}

fn run_curl_probe(url: &str) -> Result<(u16, String), String> {
    #[cfg(windows)]
    let bin = "curl.exe";
    #[cfg(not(windows))]
    let bin = "curl";

    let mut cmd = Command::new(bin);
    cmd.args([
        "-sS",
        "--connect-timeout",
        "5",
        "--max-time",
        "8",
        "-w",
        "\n__STATUS__:%{http_code}",
        url,
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("curl launch failed: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

    if let Some((body, tail)) = stdout.rsplit_once("\n__STATUS__:") {
        let code = tail.trim().parse::<u16>().unwrap_or(0);
        if code == 0 && !out.status.success() {
            return Err(if stderr.is_empty() {
                "Connection failed".to_string()
            } else {
                stderr
            });
        }
        return Ok((code, body.trim().to_string()));
    }
    if !out.status.success() {
        return Err(if stderr.is_empty() {
            format!("curl exited with {}", out.status)
        } else {
            stderr
        });
    }
    Err("Unexpected probe response".to_string())
}

pub fn probe_headscale_server(url: &str) -> HeadscaleProbeResult {
    let normalized = AppConfig::normalize_control_url(url);
    if normalized.is_empty() {
        return HeadscaleProbeResult {
            ok: false,
            normalized_url: normalized,
            http_status: None,
            latency_ms: 0,
            noise_public_key: None,
            message: "Control URL is empty".to_string(),
        };
    }

    let start = Instant::now();
    let key_url = format!("{normalized}/key?v=130");
    match run_curl_probe(&key_url) {
        Ok((200, body)) => {
            let latency_ms = start.elapsed().as_millis() as u64;
            let pk = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| {
                    v.get("publicKey")
                        .and_then(|x| x.as_str())
                        .map(ToString::to_string)
                });
            let ok = pk.is_some();
            HeadscaleProbeResult {
                ok,
                normalized_url: normalized,
                http_status: Some(200),
                latency_ms,
                noise_public_key: pk,
                message: if ok {
                    "Headscale / Control Server OK".to_string()
                } else {
                    "HTTP 200 returned without Tailscale Noise publicKey".to_string()
                },
            }
        }
        Ok((400, key_body)) => {
            let health_url = format!("{normalized}/health");
            match run_curl_probe(&health_url) {
                Ok((200, _)) => HeadscaleProbeResult {
                    ok: true,
                    normalized_url: normalized,
                    http_status: Some(200),
                    latency_ms: start.elapsed().as_millis() as u64,
                    noise_public_key: None,
                    message: "Server reachable (/health OK)".to_string(),
                },
                Ok((code, _)) => HeadscaleProbeResult {
                    ok: false,
                    normalized_url: normalized,
                    http_status: Some(code),
                    latency_ms: start.elapsed().as_millis() as u64,
                    noise_public_key: None,
                    message: format!("HTTP 400 ({key_body}); /health -> HTTP {code}"),
                },
                Err(e) => HeadscaleProbeResult {
                    ok: false,
                    normalized_url: normalized,
                    http_status: Some(400),
                    latency_ms: start.elapsed().as_millis() as u64,
                    noise_public_key: None,
                    message: format!("HTTP 400 ({key_body}); /health failed: {e}"),
                },
            }
        }
        Ok((code, body)) => HeadscaleProbeResult {
            ok: false,
            normalized_url: normalized,
            http_status: Some(code),
            latency_ms: start.elapsed().as_millis() as u64,
            noise_public_key: None,
            message: if body.is_empty() {
                format!("HTTP {code}")
            } else {
                format!("HTTP {code}: {}", body.chars().take(120).collect::<String>())
            },
        },
        Err(e) => HeadscaleProbeResult {
            ok: false,
            normalized_url: normalized,
            http_status: None,
            latency_ms: start.elapsed().as_millis() as u64,
            noise_public_key: None,
            message: e,
        },
    }
}

pub fn launch_rdp(target: &str) -> anyhow::Result<()> {
    let t = target.trim();
    if t.is_empty() {
        anyhow::bail!("RDP target is empty");
    }
    #[cfg(windows)]
    {
        Command::new("mstsc").arg(format!("/v:{t}")).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(format!("rdp://full%20address=s:{t}")).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open").arg(format!("rdp://{t}")).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mini_daemon_and_reject_ui_process() {
        let mini_cmd = "/opt/homebrew/bin/tailscaled --tun=userspace-networking --state=/Users/gis/Library/Application Support/tailscale/tailscaled.state --socket=/Users/gis/Library/Application Support/tailscale/tailscaled.sock --no-logs-no-support";
        assert!(is_daemon_cmdline(mini_cmd));
        let info = parse_process_info(53336, extract_exe_from_cmdline(mini_cmd).into(), mini_cmd.into());
        assert_eq!(info.exe_path, "/opt/homebrew/bin/tailscaled");
        assert_eq!(info.tun_mode, "userspace-networking");
        assert_eq!(
            info.statedir,
            "/Users/gis/Library/Application Support/tailscale/tailscaled.state"
        );
        assert_eq!(
            info.socket,
            "/Users/gis/Library/Application Support/tailscale/tailscaled.sock"
        );

        let ui_cmd = "/Applications/Tailscale Rust UI.app/Contents/MacOS/tailscale-rust-ui --socket=/Users/gis/Library/Application Support/tailscale/tailscaled.sock";
        assert!(!is_daemon_cmdline(ui_cmd));

        let ipn_ext = "/Applications/Tailscale.app/Contents/PlugIns/IPNExtension.appex/Contents/MacOS/IPNExtension -AppleLanguages (en)";
        assert!(is_daemon_cmdline(ipn_ext));
    }

    #[test]
    fn managed_args_and_be_cli_fallback() {
        let cfg = AppConfig {
            bundled_tun_mode: "userspace-networking".to_string(),
            bundled_socks5_addr: "127.0.0.1:1080".to_string(),
            bundled_http_proxy_addr: "127.0.0.1:1081".to_string(),
            bundled_no_logs_no_support: true,
            ..Default::default()
        };
        let mac_args = build_managed_args_for_platform(
            &cfg,
            Path::new("/Users/gis/Library/Application Support/tailscale-rust-ui/tailscaled-state"),
            "/Users/gis/Library/Application Support/tailscale-rust-ui/tailscaled-state/tailscaled.sock",
            false,
        );
        assert!(mac_args.contains(&"--tun=userspace-networking".to_string()));
        assert!(mac_args.contains(&"--socket=/Users/gis/Library/Application Support/tailscale-rust-ui/tailscaled-state/tailscaled.sock".to_string()));
        assert!(mac_args.contains(&"--socks5-server=127.0.0.1:1080".to_string()));
        assert!(mac_args.contains(&"--outbound-http-proxy-listen=127.0.0.1:1081".to_string()));
        assert!(mac_args.contains(&"--no-logs-no-support".to_string()));
        assert!(!mac_args.contains(&"--windows-mode=dev".to_string()));

        let win_args = build_managed_args_for_platform(
            &cfg,
            Path::new(r"C:\Users\gis\AppData\Roaming\tailscale-rust-ui\config\tailscaled-state"),
            r"\\.\pipe\tailscale-rust-ui-custom",
            true,
        );
        assert!(win_args.contains(&"--windows-mode=dev".to_string()));
        assert!(win_args.contains(&r"--socket=\\.\pipe\tailscale-rust-ui-custom".to_string()));

        let cli = find_tailscale_cli(&[], Some(Path::new("/nonexistent/tailscaled")));
        assert!(cli.is_none());
    }
}
