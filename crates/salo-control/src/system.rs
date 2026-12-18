use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    Stopped,
    Failed,
    NotInstalled,
}

impl ServiceState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Stopped => "Stopped",
            Self::Failed => "Failed",
            Self::NotInstalled => "Not Installed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailscaleMode {
    LanOnly,
    Serve,
    Funnel,
    Unknown,
}

impl TailscaleMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::LanOnly => "LAN Only",
            Self::Serve => "Private Tailnet (Serve)",
            Self::Funnel => "Public Family Link (Funnel)",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupKind {
    Snapshot,
    Directory,
}

impl BackupKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Snapshot => "SQLite Snapshot (.db.gz)",
            Self::Directory => "Full Safety Backup",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BackupEntry {
    pub name: String,
    pub kind: BackupKind,
    pub size_bytes: u64,
    pub mtime_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct LogFetchResult {
    pub lines: Vec<String>,
    pub permission_denied: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HostSnapshot {
    pub service_installed: bool,
    pub service_state: ServiceState,
    pub boot_enabled: bool,
    pub main_pid: Option<u32>,
    pub server_rss_bytes: Option<u64>,
    pub uptime_secs: Option<u64>,
    pub port: u16,
    pub host_bind: String,
    pub db_path: String,
    pub db_size_bytes: Option<u64>,
    pub api_healthy: bool,
    pub api_has_users: Option<bool>,
    pub server_version: Option<String>,
    pub api_level: Option<u32>,
    pub schema_version: Option<i64>,
    pub cpu_percent: f32,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_total_bytes: u64,
    pub temp_celsius: Option<f32>,
    pub lan_ip: Option<String>,
    pub host_arch: String,
    pub hostname: String,
    pub tailscale_installed: bool,
    pub tailscale_state: String,
    pub tailscale_ip: Option<String>,
    pub tailscale_dns: Option<String>,
    pub tailscale_mode: TailscaleMode,
    pub salo_admin_installed: bool,
}

impl Default for HostSnapshot {
    fn default() -> Self {
        Self {
            service_installed: false,
            service_state: ServiceState::NotInstalled,
            boot_enabled: false,
            main_pid: None,
            server_rss_bytes: None,
            uptime_secs: None,
            port: 8080,
            host_bind: "0.0.0.0".to_string(),
            db_path: "/var/lib/salo/salo.db".to_string(),
            db_size_bytes: None,
            api_healthy: false,
            api_has_users: None,
            server_version: None,
            api_level: None,
            schema_version: None,
            cpu_percent: 0.0,
            mem_used_bytes: 0,
            mem_total_bytes: 0,
            disk_used_bytes: 0,
            disk_total_bytes: 0,
            temp_celsius: None,
            lan_ip: None,
            host_arch: std::env::consts::ARCH.to_string(),
            hostname: "localhost".to_string(),
            tailscale_installed: false,
            tailscale_state: "NotInstalled".to_string(),
            tailscale_ip: None,
            tailscale_dns: None,
            tailscale_mode: TailscaleMode::Unknown,
            salo_admin_installed: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct CpuSampler {
    prev_total: u64,
    prev_idle: u64,
}

impl CpuSampler {
    pub fn sample(&mut self) -> f32 {
        let Ok(stat) = fs::read_to_string("/proc/stat") else {
            return 0.0;
        };
        let Some(first_line) = stat.lines().next() else {
            return 0.0;
        };
        let nums: Vec<u64> = first_line
            .split_whitespace()
            .skip(1)
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if nums.len() < 4 {
            return 0.0;
        }
        let idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
        let total: u64 = nums.iter().sum();

        let pct = if self.prev_total == 0 {
            0.0
        } else {
            let d_total = total.saturating_sub(self.prev_total);
            let d_idle = idle.saturating_sub(self.prev_idle);
            if d_total == 0 {
                0.0
            } else {
                ((d_total.saturating_sub(d_idle)) as f32 / d_total as f32) * 100.0
            }
        };
        self.prev_total = total;
        self.prev_idle = idle;
        pct.clamp(0.0, 100.0)
    }
}

pub fn collect_snapshot(cpu_sampler: &mut CpuSampler) -> HostSnapshot {
    let mut snap = HostSnapshot {
        cpu_percent: cpu_sampler.sample(),
        ..HostSnapshot::default()
    };

    let (port, host_bind, db_path) = read_salo_env();
    snap.port = port;
    snap.host_bind = host_bind;
    snap.db_path = db_path;

    let unit_exists = Path::new("/etc/systemd/system/salo.service").exists()
        || Path::new("/usr/local/bin/salo-server").exists();
    snap.service_installed = unit_exists;
    if unit_exists {
        apply_systemd_state(&mut snap, false, "salo.service");
    }
    fill_host_details(&mut snap);
    snap
}

/// Fills service state, boot, pid, memory and uptime from `systemctl [--user] show <unit>`.
pub fn apply_systemd_state(snap: &mut HostSnapshot, user: bool, unit: &str) {
    let show = read_systemctl_show_for(user, unit);
    let active = show.get("ActiveState").map(String::as_str).unwrap_or("");
    snap.service_state = match active {
        "active" | "activating" | "reloading" => ServiceState::Running,
        "failed" => ServiceState::Failed,
        "inactive" | "deactivating" => ServiceState::Stopped,
        _ => {
            if user || Path::new("/etc/systemd/system/salo.service").exists() {
                ServiceState::Stopped
            } else {
                ServiceState::NotInstalled
            }
        }
    };
    snap.boot_enabled = show
        .get("UnitFileState")
        .map(|v| v == "enabled" || v == "enabled-runtime")
        .unwrap_or(false);
    snap.main_pid = show
        .get("MainPID")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&pid| pid > 0);
    snap.server_rss_bytes = show
        .get("MemoryCurrent")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&bytes| bytes < u64::MAX / 2)
        .or_else(|| snap.main_pid.and_then(read_proc_rss));
    snap.uptime_secs = show
        .get("ActiveEnterTimestampMonotonic")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&start_us| start_us > 0)
        .and_then(|start_us| {
            if snap.service_state == ServiceState::Running {
                read_monotonic_uptime_us().map(|now_us| now_us.saturating_sub(start_us) / 1_000_000)
            } else {
                None
            }
        });
}

/// Fills everything that does not depend on how the server is run: host, database size,
/// health, memory, disk, temperature, addresses and Tailscale. Uses `snap.port` and
/// `snap.db_path`.
pub fn fill_host_details(snap: &mut HostSnapshot) {
    snap.salo_admin_installed = Path::new("/usr/local/bin/salo-admin").is_file();
    snap.hostname = read_hostname();
    snap.host_arch = std::env::consts::ARCH.to_string();
    if let Ok(meta) = fs::metadata(&snap.db_path) {
        snap.db_size_bytes = Some(meta.len());
    }

    let health = probe_health(snap.port);
    snap.api_healthy = health.healthy;
    snap.api_has_users = health.has_users;
    snap.server_version = health.version;
    snap.api_level = health.api_level;
    snap.schema_version = health.schema_version;

    let (mem_used, mem_total) = read_meminfo();
    snap.mem_used_bytes = mem_used;
    snap.mem_total_bytes = mem_total;

    let disk_target = Path::new(&snap.db_path)
        .parent()
        .filter(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/".to_string());
    let (disk_used, disk_total) = read_disk_usage(&disk_target);
    snap.disk_used_bytes = disk_used;
    snap.disk_total_bytes = disk_total;

    snap.temp_celsius = read_cpu_temp();
    snap.lan_ip = read_lan_ip();

    collect_tailscale(snap);
}

fn read_hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            Command::new("hostname")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        })
        .unwrap_or_else(|| "localhost".to_string())
}

fn read_salo_env() -> (u16, String, String) {
    let mut port = 8080_u16;
    let mut host = "0.0.0.0".to_string();
    let mut db_path = "/var/lib/salo/salo.db".to_string();

    if let Ok(raw) = fs::read_to_string("/etc/salo/salo.env") {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let val = v.trim().trim_matches('"').trim_matches('\'');
                match k.trim() {
                    "SALO_PORT" => {
                        if let Ok(p) = val.parse::<u16>() {
                            port = p;
                        }
                    }
                    "SALO_HOST" if !val.is_empty() => host = val.to_string(),
                    "SALO_DB_PATH" if !val.is_empty() => db_path = val.to_string(),
                    _ => {}
                }
            }
        }
    }
    (port, host, db_path)
}

pub fn read_systemctl_show_for(user: bool, unit: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("systemctl")
        .args(if user { &["--user"][..] } else { &[][..] })
        .args([
            "show",
            unit,
            "--no-pager",
            "-p",
            "ActiveState",
            "-p",
            "UnitFileState",
            "-p",
            "MainPID",
            "-p",
            "MemoryCurrent",
            "-p",
            "ActiveEnterTimestampMonotonic",
        ])
        .output()
    else {
        return map;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

pub fn read_proc_rss(pid: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

/// Linux's id for the clock that stops while the machine sleeps.
const CLOCK_MONOTONIC: i32 = 1;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

extern "C" {
    fn clock_gettime(clock_id: i32, tp: *mut Timespec) -> i32;
}

/// CLOCK_MONOTONIC in µs: the clock systemd's `ActiveEnterTimestampMonotonic` uses. Not
/// `/proc/uptime`, which counts time asleep and made the running time too long after a suspend.
fn read_monotonic_uptime_us() -> Option<u64> {
    let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `ts` is a valid, writable timespec for the call's duration.
    if unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) } != 0 {
        return None;
    }
    let secs = u64::try_from(ts.tv_sec).ok()?;
    let nanos = u64::try_from(ts.tv_nsec).ok()?;
    Some(secs * 1_000_000 + nanos / 1_000)
}

/// The API level this build of salo-control expects from the server.
pub const EXPECTED_API_LEVEL: u32 = 2;

/// What `/api/v1/health` says. A 0.1.x server sends no `api_level` or `schema_version`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HealthInfo {
    pub healthy: bool,
    pub has_users: Option<bool>,
    pub version: Option<String>,
    pub api_level: Option<u32>,
    pub schema_version: Option<i64>,
}

#[derive(Deserialize)]
struct HealthPayload {
    status: String,
    #[serde(default)]
    has_users: Option<bool>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    api_level: Option<u32>,
    #[serde(default)]
    schema_version: Option<i64>,
}

/// Parses a `/api/v1/health` body. Anything that is not a health payload reads as unhealthy.
pub fn parse_health_body(body: &str) -> HealthInfo {
    match serde_json::from_str::<HealthPayload>(body.trim()) {
        Ok(h) => HealthInfo {
            healthy: h.status == "ok",
            has_users: h.has_users,
            version: h.version,
            api_level: h.api_level,
            schema_version: h.schema_version,
        },
        Err(_) => HealthInfo::default(),
    }
}

/// True when the server is older than this salo-control. A missing level means 0.1.x (level 1).
pub fn needs_update(api_level: Option<u32>) -> bool {
    api_level.unwrap_or(1) < EXPECTED_API_LEVEL
}

pub fn probe_health(port: u16) -> HealthInfo {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return HealthInfo::default();
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let req = format!(
        "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return HealthInfo::default();
    }
    let mut buf = Vec::new();
    if stream.read_to_end(&mut buf).is_err() {
        return HealthInfo::default();
    }
    let resp = String::from_utf8_lossy(&buf);
    let Some((_, body)) = resp.split_once("\r\n\r\n") else {
        return HealthInfo::default();
    };
    parse_health_body(body)
}

fn read_meminfo() -> (u64, u64) {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut total_kb = 0_u64;
    let mut avail_kb = 0_u64;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
        }
    }
    let total = total_kb * 1024;
    let used = total_kb.saturating_sub(avail_kb) * 1024;
    (used, total)
}

fn read_disk_usage(path: &str) -> (u64, u64) {
    let Ok(out) = Command::new("df")
        .args(["-B1", "--output=used,size", path])
        .output()
    else {
        return (0, 0);
    };
    if !out.status.success() {
        return (0, 0);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let Some(data_line) = text.lines().nth(1) else {
        return (0, 0);
    };
    let mut parts = data_line.split_whitespace();
    let used = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let size = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    (used, size)
}

fn read_cpu_temp() -> Option<f32> {
    let mut best_temp: Option<f32> = None;
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for entry in entries.flatten() {
            let p = entry.path();
            let zone_type = fs::read_to_string(p.join("type")).unwrap_or_default();
            if let Ok(raw) = fs::read_to_string(p.join("temp")) {
                if let Ok(milli) = raw.trim().parse::<f32>() {
                    let c = if milli > 200.0 { milli / 1000.0 } else { milli };
                    if (5.0..=125.0).contains(&c) {
                        let lower = zone_type.to_ascii_lowercase();
                        if lower.contains("cpu") || lower.contains("x86_pkg") || lower.contains("soc") {
                            return Some(c);
                        }
                        if best_temp.is_none() {
                            best_temp = Some(c);
                        }
                    }
                }
            }
        }
    }
    if best_temp.is_some() {
        return best_temp;
    }

    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(raw) = fs::read_to_string(p.join("temp1_input")) {
                if let Ok(milli) = raw.trim().parse::<f32>() {
                    let c = if milli > 200.0 { milli / 1000.0 } else { milli };
                    if (5.0..=125.0).contains(&c) {
                        return Some(c);
                    }
                }
            }
        }
    }
    None
}

fn read_lan_ip() -> Option<String> {
    let out = Command::new("ip")
        .args(["-4", "route", "get", "1.1.1.1"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if pair[0] == "src" {
            return Some(pair[1].to_string());
        }
    }
    None
}

#[derive(Deserialize)]
struct TailscaleStatusJson {
    #[serde(rename = "BackendState", default)]
    backend_state: String,
    #[serde(rename = "Self", default)]
    self_node: Option<TailscaleSelfNode>,
}

#[derive(Deserialize)]
struct TailscaleSelfNode {
    #[serde(rename = "DNSName", default)]
    dns_name: String,
    #[serde(rename = "TailscaleIPs", default)]
    tailscale_ips: Vec<String>,
}

pub const TAILSCALED_SOCKETS: [&str; 3] = [
    "/run/tailscale/tailscaled.sock",
    "/var/run/tailscale/tailscaled.sock",
    "/var/snap/tailscale/common/socket/tailscaled.sock",
];

/// tailscaled is up when one of its control sockets exists.
pub fn tailscaled_running(sockets: &[&str]) -> bool {
    sockets.iter().any(|p| Path::new(p).exists())
}

fn collect_tailscale(snap: &mut HostSnapshot) {
    let has_cli = Command::new("tailscale")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok();
    snap.tailscale_installed = has_cli;
    if !has_cli {
        snap.tailscale_state = "NotInstalled".to_string();
        snap.tailscale_mode = TailscaleMode::LanOnly;
        return;
    }
    // With the daemon down, each `tailscale` call waits about 2 s before failing when it
    // has no terminal; skip them.
    if !tailscaled_running(&TAILSCALED_SOCKETS) {
        snap.tailscale_state = "Stopped".to_string();
        snap.tailscale_mode = TailscaleMode::LanOnly;
        return;
    }

    if let Ok(out) = Command::new("tailscale").args(["status", "--json"]).output() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Ok(parsed) = serde_json::from_str::<TailscaleStatusJson>(&stdout) {
            if !parsed.backend_state.is_empty() {
                snap.tailscale_state = parsed.backend_state;
            } else {
                snap.tailscale_state = if out.status.success() {
                    "Running".to_string()
                } else {
                    "Stopped".to_string()
                };
            }
            if let Some(self_node) = parsed.self_node {
                let dns = self_node.dns_name.trim_end_matches('.').to_string();
                if !dns.is_empty() {
                    snap.tailscale_dns = Some(dns);
                }
                snap.tailscale_ip = self_node
                    .tailscale_ips
                    .into_iter()
                    .find(|ip| !ip.contains(':'));
            }
        } else {
            let combined = format!(
                "{} {}",
                stdout,
                String::from_utf8_lossy(&out.stderr)
            );
            if combined.contains("stopped") {
                snap.tailscale_state = "Stopped".to_string();
            } else if combined.contains("Logged out") || combined.contains("NeedsLogin") {
                snap.tailscale_state = "NeedsLogin".to_string();
            } else {
                snap.tailscale_state = "Unknown".to_string();
            }
        }
    }

    snap.tailscale_mode = detect_tailscale_mode();
}

fn detect_tailscale_mode() -> TailscaleMode {
    if let Ok(out) = Command::new("tailscale")
        .args(["serve", "status", "--json"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                let has_funnel = val
                    .get("AllowFunnel")
                    .and_then(|v| v.as_object())
                    .map(|m| m.values().any(|flag| flag.as_bool() == Some(true)))
                    .unwrap_or(false);
                if has_funnel {
                    return TailscaleMode::Funnel;
                }
                let has_web = val
                    .get("Web")
                    .and_then(|v| v.as_object())
                    .map(|m| !m.is_empty())
                    .unwrap_or(false);
                let has_tcp = val
                    .get("TCP")
                    .and_then(|v| v.as_object())
                    .map(|m| !m.is_empty())
                    .unwrap_or(false);
                if has_web || has_tcp {
                    return TailscaleMode::Serve;
                }
                return TailscaleMode::LanOnly;
            }
        }
    }

    if let Ok(out) = Command::new("tailscale").args(["serve", "status"]).output() {
        let text = String::from_utf8_lossy(&out.stdout);
        if text.contains("Funnel on") {
            return TailscaleMode::Funnel;
        }
        if text.contains("proxy http://") || text.contains("https://") {
            return TailscaleMode::Serve;
        }
        if text.contains("No serve config") {
            return TailscaleMode::LanOnly;
        }
    }
    TailscaleMode::LanOnly
}

pub fn fetch_logs(lines: usize, use_admin: bool) -> LogFetchResult {
    if use_admin {
        let arg = lines.clamp(1, 2000).to_string();
        return match run_admin_action(&["logs".to_string(), arg]) {
            Ok(stdout) => LogFetchResult {
                lines: stdout.lines().map(ToString::to_string).collect(),
                permission_denied: false,
                error: None,
            },
            Err(err) => LogFetchResult {
                lines: Vec::new(),
                permission_denied: false,
                error: Some(err),
            },
        };
    }

    let arg = lines.clamp(1, 2000).to_string();
    let Ok(out) = Command::new("journalctl")
        .args([
            "-u",
            "salo.service",
            "-n",
            &arg,
            "--no-pager",
            "--output=short-iso",
        ])
        .output()
    else {
        return LogFetchResult {
            lines: Vec::new(),
            permission_denied: false,
            error: Some("Failed to run journalctl.".to_string()),
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let combined_err = stderr.trim().to_string();
    let perm_denied = !out.status.success()
        || combined_err.contains("not seeing messages")
        || combined_err.contains("Permission denied")
        || combined_err.contains("No journal files");

    let collected: Vec<String> = stdout.lines().map(ToString::to_string).collect();
    if perm_denied && collected.is_empty() {
        return LogFetchResult {
            lines: Vec::new(),
            permission_denied: true,
            error: if combined_err.is_empty() {
                None
            } else {
                Some(combined_err)
            },
        };
    }

    LogFetchResult {
        lines: collected,
        permission_denied: perm_denied,
        error: None,
    }
}

pub fn fetch_backups_local(db_path: &str) -> Result<Vec<BackupEntry>, bool> {
    let data_dir = Path::new(db_path)
        .parent()
        .unwrap_or_else(|| Path::new("/var/lib/salo"));
    let backup_dir = data_dir.join("backups");
    if !backup_dir.exists() {
        return Ok(Vec::new());
    }

    let entries = match fs::read_dir(&backup_dir) {
        Ok(rd) => rd,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::PermissionDenied {
                return Err(true);
            }
            return Err(false);
        }
    };

    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        if meta.is_file() && name.starts_with("salo-") && name.ends_with(".db.gz") {
            list.push(BackupEntry {
                name,
                kind: BackupKind::Snapshot,
                size_bytes: meta.len(),
                mtime_epoch: mtime,
            });
        } else if meta.is_dir() && name.starts_with("pre-") {
            let size = dir_size(&path);
            list.push(BackupEntry {
                name,
                kind: BackupKind::Directory,
                size_bytes: size,
                mtime_epoch: mtime,
            });
        }
    }
    list.sort_by_key(|a| std::cmp::Reverse(a.mtime_epoch));
    Ok(list)
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

pub fn parse_backups_output(raw: &str) -> Vec<BackupEntry> {
    let mut list = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let kind = if parts[1] == "directory" {
            BackupKind::Directory
        } else {
            BackupKind::Snapshot
        };
        list.push(BackupEntry {
            name: parts[0].to_string(),
            kind,
            size_bytes: parts[2].parse().unwrap_or(0),
            mtime_epoch: parts[3].parse().unwrap_or(0),
        });
    }
    list.sort_by_key(|a| std::cmp::Reverse(a.mtime_epoch));
    list
}

pub fn is_running_as_root() -> bool {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return false;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next() == Some("0");
        }
    }
    false
}

pub fn run_admin_action(args: &[String]) -> Result<String, String> {
    let helper = "/usr/local/bin/salo-admin";
    if !Path::new(helper).is_file() {
        return Err(
            "Admin helper /usr/local/bin/salo-admin is not installed yet. Run Salo's install.sh first."
                .to_string(),
        );
    }

    let output = if is_running_as_root() {
        Command::new(helper).args(args).output()
    } else {
        let mut pkexec_args = Vec::with_capacity(args.len() + 1);
        pkexec_args.push(helper.to_string());
        pkexec_args.extend(args.iter().cloned());
        Command::new("pkexec").args(&pkexec_args).output()
    };

    match output {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Ok(stdout)
            } else if out.status.code() == Some(126) || out.status.code() == Some(127) {
                Err("Authentication was cancelled or pkexec could not run.".to_string())
            } else if !stderr.is_empty() {
                Err(stderr)
            } else if !stdout.is_empty() {
                Err(stdout)
            } else {
                Err(format!("Action exited with status {}", out.status))
            }
        }
        Err(err) => Err(format!("Failed to execute admin helper: {err}")),
    }
}

/// The report `salo-server db-check` prints. Every field defaults, so a report from a newer
/// or older server still parses; unknown fields are ignored.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct DbCheckReport {
    #[serde(default)]
    pub checked_at: String,
    #[serde(default)]
    pub integrity_ok: bool,
    #[serde(default)]
    pub integrity: Vec<String>,
    #[serde(default)]
    pub schema_version: i64,
    #[serde(default)]
    pub bundled_version: i64,
    #[serde(default)]
    pub migrations: DbMigrations,
    #[serde(default)]
    pub tables: Vec<DbTableCount>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct DbMigrations {
    #[serde(default)]
    pub applied: Vec<DbAppliedMigration>,
    #[serde(default)]
    pub bundled: Vec<DbBundledMigration>,
    #[serde(default)]
    pub pending: Vec<i64>,
    #[serde(default)]
    pub failed: Vec<i64>,
    #[serde(default)]
    pub unknown: Vec<i64>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct DbAppliedMigration {
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub success: bool,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct DbBundledMigration {
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub description: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct DbTableCount {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rows: i64,
}

impl DbCheckReport {
    /// Bundled migrations that are applied successfully: the n of "n of m applied".
    pub fn applied_bundled_count(&self) -> usize {
        self.migrations
            .bundled
            .iter()
            .filter(|b| {
                self.migrations
                    .applied
                    .iter()
                    .any(|a| a.success && a.version == b.version)
            })
            .count()
    }

    /// "4 (v020 cozy cottage)": a version with the description the report gives for it.
    pub fn migration_label(&self, version: i64) -> String {
        let m = &self.migrations;
        let description = m
            .bundled
            .iter()
            .find(|b| b.version == version)
            .map(|b| b.description.as_str())
            .or_else(|| {
                m.applied
                    .iter()
                    .find(|a| a.version == version)
                    .map(|a| a.description.as_str())
            })
            .filter(|d| !d.is_empty());
        match description {
            Some(d) => format!("{version} ({d})"),
            None => version.to_string(),
        }
    }

    /// `checked_at` (RFC 3339) in local time, or the raw text if it does not parse.
    pub fn checked_at_local(&self) -> String {
        chrono::DateTime::parse_from_rfc3339(&self.checked_at)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|_| self.checked_at.clone())
    }
}

pub fn parse_db_check(json: &str) -> Result<DbCheckReport, String> {
    serde_json::from_str(json.trim())
        .map_err(|e| format!("Could not read the db-check report: {e}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DbCheckRoute {
    /// Run this salo-server binary as the current user.
    Direct(PathBuf),
    /// Run `salo-admin db-check` (through pkexec unless already root).
    Admin,
}

pub fn choose_db_check_route(db_readable: bool, server_bin: Option<PathBuf>) -> DbCheckRoute {
    match server_bin {
        Some(bin) if db_readable => DbCheckRoute::Direct(bin),
        _ => DbCheckRoute::Admin,
    }
}

pub fn find_server_binary() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("/usr/local/bin/salo-server")];
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/share/salo/bin/salo-server"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Runs the read-only database check. It never runs on its own: each Admin run may ask
/// for a password.
pub fn run_db_check(db_path: &str) -> Result<DbCheckReport, String> {
    let db_readable = fs::File::open(db_path).is_ok();
    match choose_db_check_route(db_readable, find_server_binary()) {
        DbCheckRoute::Direct(bin) => {
            let out = Command::new(&bin)
                .arg("db-check")
                .arg("--db")
                .arg(db_path)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| format!("Could not run {}: {e}", bin.display()))?;
            if out.status.success() {
                return parse_db_check(&String::from_utf8_lossy(&out.stdout));
            }
            // Exit 1 means SQLite could not open the file as this user, for example a WAL
            // database whose directory only salo can write. salo-admin reads it as salo.
            if out.status.code() == Some(1) && Path::new("/usr/local/bin/salo-admin").is_file() {
                return parse_db_check(&run_admin_action(&["db-check".to_string()])?);
            }
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if stderr.is_empty() {
                format!("db-check exited with status {}", out.status)
            } else {
                stderr
            })
        }
        DbCheckRoute::Admin => parse_db_check(&run_admin_action(&["db-check".to_string()])?),
    }
}

pub fn pick_bundle_file() -> Option<String> {
    if let Ok(out) = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Select Salo Server Bundle (.tar.gz)",
            "--file-filter=Salo Bundles (*.tar.gz) | *.tar.gz",
        ])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(p);
            }
        }
    }

    if let Ok(out) = Command::new("kdialog")
        .args([
            "--getopenfilename",
            ".",
            "*.tar.gz|Salo Bundles (*.tar.gz)",
            "--title",
            "Select Salo Server Bundle (.tar.gz)",
        ])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(p);
            }
        }
    }

    None
}

pub fn open_url(url: &str) {
    let _ = Command::new("xdg-open")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_duration(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    let rem = secs % 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m {rem}s")
    } else {
        format!("{rem}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[repr(C)]
    struct TestTimespec {
        tv_sec: i64,
        tv_nsec: i64,
    }

    extern "C" {
        #[link_name = "clock_gettime"]
        fn test_clock_gettime(clock_id: i32, tp: *mut TestTimespec) -> i32;
    }

    fn monotonic_us_direct() -> u64 {
        let mut ts = TestTimespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `ts` is a valid, writable timespec; CLOCK_MONOTONIC is 1 on Linux.
        assert_eq!(unsafe { test_clock_gettime(1, &mut ts) }, 0);
        ts.tv_sec as u64 * 1_000_000 + ts.tv_nsec as u64 / 1_000
    }

    #[test]
    fn monotonic_uptime_matches_clock_monotonic() {
        // systemd's ActiveEnterTimestampMonotonic is CLOCK_MONOTONIC, which stops during sleep.
        let before = monotonic_us_direct();
        let value = read_monotonic_uptime_us().expect("clock readable");
        let after = monotonic_us_direct();
        assert!(
            before <= value && value <= after,
            "{before} <= {value} <= {after}"
        );
    }

    #[test]
    fn tailscaled_check_looks_for_its_socket() {
        let sock = std::env::temp_dir().join(format!("salo-ts-sock-{}", std::process::id()));
        let sock_text = sock.to_string_lossy().into_owned();
        assert!(!tailscaled_running(&[sock_text.as_str()]));
        std::fs::write(&sock, "").unwrap();
        assert!(tailscaled_running(&["/nonexistent/tailscaled.sock", sock_text.as_str()]));
        std::fs::remove_file(&sock).unwrap();
    }

    #[test]
    fn health_old_server() {
        let h = parse_health_body(r#"{"status":"ok","version":"0.1.1","has_users":true}"#);
        assert!(h.healthy);
        assert_eq!(h.api_level, None);
        assert_eq!(h.version.as_deref(), Some("0.1.1"));
        assert_eq!(h.has_users, Some(true));
        assert!(needs_update(None));
    }

    #[test]
    fn health_new_server() {
        let h = parse_health_body(
            r#"{"status":"ok","version":"0.2.0","has_users":false,"api_level":2,"schema_version":4}"#,
        );
        assert!(h.healthy);
        assert_eq!(h.api_level, Some(2));
        assert_eq!(h.schema_version, Some(4));
        assert!(!needs_update(Some(2)));
        assert!(!needs_update(Some(3)));
        assert!(needs_update(Some(1)));
    }

    #[test]
    fn health_garbage() {
        let h = parse_health_body("not json");
        assert!(!h.healthy);
        assert_eq!(h.api_level, None);
    }

    #[test]
    fn db_check_parses_server_output() {
        let json = r#"{
            "checked_at": "2026-12-16T21:25:49Z",
            "db_path": "/var/lib/salo/salo.db",
            "integrity_ok": true,
            "integrity": ["ok"],
            "schema_version": 4,
            "bundled_version": 4,
            "migrations": {
                "applied": [
                    {"version": 1, "description": "initial schema", "success": true},
                    {"version": 2, "description": "server settings", "success": true},
                    {"version": 3, "description": "quests and pixel hero", "success": true},
                    {"version": 4, "description": "v020 cozy cottage", "success": true}
                ],
                "bundled": [
                    {"version": 1, "description": "initial schema"},
                    {"version": 2, "description": "server settings"},
                    {"version": 3, "description": "quests and pixel hero"},
                    {"version": 4, "description": "v020 cozy cottage"}
                ],
                "pending": [],
                "failed": [],
                "unknown": []
            },
            "tables": [{"name": "users", "rows": 2}],
            "from_the_future": {"x": 1}
        }"#;
        let report = parse_db_check(json).unwrap();
        assert!(report.integrity_ok);
        assert_eq!(report.integrity, vec!["ok".to_string()]);
        assert_eq!(report.tables[0].rows, 2);
        assert_eq!(report.migrations.bundled.len(), 4);
        assert_eq!(report.applied_bundled_count(), 4);
        assert!(parse_db_check("oops").is_err());
    }

    #[test]
    fn route_choice() {
        let p = PathBuf::from("/usr/local/bin/salo-server");
        assert_eq!(
            choose_db_check_route(true, Some(p.clone())),
            DbCheckRoute::Direct(p.clone())
        );
        assert_eq!(choose_db_check_route(true, None), DbCheckRoute::Admin);
        assert_eq!(choose_db_check_route(false, Some(p)), DbCheckRoute::Admin);
    }
}
