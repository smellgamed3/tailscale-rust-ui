//! Cross-platform `tailscaled` process inspector, CLI locator, netcheck runner,
//! SSH/RDP launchers, and portable dev-daemon launcher builder.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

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

pub fn find_tailscale_cli(procs: &[DaemonProcessInfo]) -> Option<PathBuf> {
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
                return Some(cand);
            }
        }
    }

    #[cfg(windows)]
    {
        let std_path = PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe");
        if std_path.exists() {
            return Some(std_path);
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
                return Some(PathBuf::from(first));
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
                return Some(path);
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
                return Some(PathBuf::from(first));
            }
        }
    }

    None
}

pub fn run_netcheck(cli_path: &Path, socket: Option<&str>) -> anyhow::Result<String> {
    let mut cmd = Command::new(cli_path);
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

pub fn launch_ssh(cli_path: Option<&Path>, socket: Option<&str>, target: &str) -> anyhow::Result<()> {
    let t = target.trim();
    if t.is_empty() {
        anyhow::bail!("SSH target is empty");
    }
    let command_str = if let Some(cli) = cli_path {
        if let Some(s) = socket.filter(|s| !s.trim().is_empty() && !s.starts_with("tcp://")) {
            format!("\"{}\" --socket \"{}\" ssh {}", cli.display(), s.trim(), t)
        } else {
            format!("\"{}\" ssh {}", cli.display(), t)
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
}
