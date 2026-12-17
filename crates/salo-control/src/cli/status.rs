//! `salo --status`: is the server running, and how to reach it.

use super::args::InstallKind;
use super::install::{kind_label, Install, USER_UNIT};
use crate::system::{
    apply_systemd_state, fetch_backups_local, fill_host_details, format_bytes, format_duration,
    read_proc_rss, BackupEntry, HostSnapshot, ServiceState, TailscaleMode,
};
use chrono::{Local, TimeZone};
use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::process::{Command, Stdio};

/// Is this install's server running right now?
pub fn is_running(i: &Install) -> bool {
    match i.kind {
        InstallKind::Dedicated => systemctl_is_active(false, "salo.service"),
        InstallKind::User => systemctl_is_active(true, USER_UNIT),
        InstallKind::Portable => portable_pid(i).is_some(),
    }
}

fn systemctl_is_active(user: bool, unit: &str) -> bool {
    Command::new("systemctl")
        .args(if user { &["--user"][..] } else { &[][..] })
        .args(["is-active", "--quiet", unit])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// The Portable server's pid from `salo.pid`, only if that process is alive and really is
/// salo-server (a pid file left over from before a reboot may name another process).
pub fn portable_pid(i: &Install) -> Option<u32> {
    let root = i.root.as_ref()?;
    let pid: u32 = fs::read_to_string(root.join("salo.pid")).ok()?.trim().parse().ok()?;
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let argv0 = cmdline.split(|b| *b == 0).next()?;
    String::from_utf8_lossy(argv0).ends_with("salo-server").then_some(pid)
}

pub fn gather(i: &Install) -> HostSnapshot {
    let mut s = HostSnapshot {
        service_installed: true,
        port: i.port,
        host_bind: i.host.clone(),
        db_path: i.db_path.to_string_lossy().into_owned(),
        ..HostSnapshot::default()
    };
    match i.kind {
        InstallKind::Dedicated => apply_systemd_state(&mut s, false, "salo.service"),
        InstallKind::User => apply_systemd_state(&mut s, true, USER_UNIT),
        InstallKind::Portable => match portable_pid(i) {
            Some(pid) => {
                s.service_state = ServiceState::Running;
                s.main_pid = Some(pid);
                s.server_rss_bytes = read_proc_rss(pid);
                s.uptime_secs = i
                    .root
                    .as_ref()
                    .and_then(|r| fs::metadata(r.join("salo.pid")).ok())
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.elapsed().ok())
                    .map(|d| d.as_secs());
            }
            None => s.service_state = ServiceState::Stopped,
        },
    }
    fill_host_details(&mut s);
    s
}

#[derive(Debug, Clone)]
pub enum LastBackup {
    None,
    Some(BackupEntry),
    NeedsSudo,
}

pub fn last_backup(i: &Install) -> LastBackup {
    match fs::metadata(i.backup_dir()) {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => return LastBackup::NeedsSudo,
        Err(_) => return LastBackup::None,
        Ok(_) => {}
    }
    match fetch_backups_local(&i.db_path.to_string_lossy()) {
        Ok(list) => list
            .into_iter()
            .max_by_key(|b| b.mtime_epoch)
            .map_or(LastBackup::None, LastBackup::Some),
        Err(true) => LastBackup::NeedsSudo,
        Err(false) => LastBackup::None,
    }
}

fn line(out: &mut String, label: &str, value: &str) {
    let _ = writeln!(out, "  {label:<15}{value}");
}

/// The addresses a phone can use, most likely first.
pub fn addresses(s: &HostSnapshot) -> Vec<String> {
    let mut list = Vec::new();
    let local_only = matches!(s.host_bind.as_str(), "127.0.0.1" | "localhost" | "::1");
    if local_only {
        list.push(format!("http://127.0.0.1:{}  (this computer only)", s.port));
    } else {
        list.push(format!("http://{}:{}", s.lan_ip.as_deref().unwrap_or("localhost"), s.port));
    }
    let dns = s.tailscale_dns.as_deref().map(|d| d.trim_end_matches('.'));
    match (s.tailscale_mode, dns) {
        (TailscaleMode::Serve, Some(d)) => list.push(format!("https://{d}  (Tailscale, private)")),
        (TailscaleMode::Funnel, Some(d)) => list.push(format!("https://{d}  (Tailscale, public)")),
        _ if !local_only => {
            if let Some(ip) = &s.tailscale_ip {
                list.push(format!("http://{ip}:{}  (Tailscale)", s.port));
            }
        }
        _ => {}
    }
    list
}

pub fn render(
    i: &Install,
    s: &HostSnapshot,
    last: &LastBackup,
    others: &[(InstallKind, bool)],
) -> String {
    let mut out = String::new();
    // What the port answers belongs to this install only while it runs: when it is stopped,
    // another install may be answering on the same port.
    let live = s.service_state == ServiceState::Running;
    match s.server_version.as_ref().filter(|_| live) {
        Some(v) => {
            let _ = writeln!(out, "Salo {v} · {} install", i.label());
        }
        None => {
            let _ = writeln!(out, "Salo · {} install", i.label());
        }
    }

    let server = match s.service_state {
        ServiceState::Running if s.api_healthy => {
            let mut text = match s.uptime_secs {
                Some(secs) => format!("running for {}", format_duration(secs)),
                None => "running".to_string(),
            };
            if let Some(rss) = s.server_rss_bytes {
                let _ = write!(text, " · {}", format_bytes(rss));
            }
            text
        }
        ServiceState::Running => {
            format!("running, but not answering on port {} — see salo --logs", s.port)
        }
        ServiceState::Failed => "stopped after an error — see salo --logs".to_string(),
        ServiceState::Stopped | ServiceState::NotInstalled => {
            "stopped — start it with salo --start".to_string()
        }
    };
    line(&mut out, "Server", &server);

    match s.api_has_users.filter(|_| live) {
        Some(true) => line(&mut out, "Accounts", "set up"),
        Some(false) => line(&mut out, "Accounts", "none yet — the first sign-up becomes the owner"),
        None => {}
    }

    if !i.settings_readable {
        line(
            &mut out,
            "Port",
            &format!("{} (assumed — run sudo salo --status to read settings)", s.port),
        );
    }

    for (n, addr) in addresses(s).iter().enumerate() {
        line(&mut out, if n == 0 { "Reach it at" } else { "" }, addr);
    }

    let boot = match i.kind {
        InstallKind::Portable => "not available for a Portable install",
        _ if s.boot_enabled => "on",
        _ => "off",
    };
    line(&mut out, "Start on boot", boot);

    let mut db = s.db_path.clone();
    if !i.settings_readable {
        db.push_str(" (assumed)");
    }
    if let Some(size) = s.db_size_bytes {
        let _ = write!(db, " · {}", format_bytes(size));
    }
    if let Some(schema) = s.schema_version.filter(|_| live) {
        let _ = write!(db, " · schema {schema}");
    }
    line(&mut out, "Database", &db);

    let backup = match last {
        LastBackup::None => "none yet — make one with salo --backup".to_string(),
        LastBackup::NeedsSudo => "run sudo salo --status to see".to_string(),
        LastBackup::Some(entry) => match Local.timestamp_opt(entry.mtime_epoch, 0).single() {
            Some(t) => format!("{} · {}", entry.name, t.format("%Y-%m-%d %H:%M")),
            None => entry.name.clone(),
        },
    };
    line(&mut out, "Last backup", &backup);

    if s.disk_total_bytes > 0 {
        let free = s.disk_total_bytes.saturating_sub(s.disk_used_bytes);
        line(
            &mut out,
            "Disk",
            &format!("{} free of {}", format_bytes(free), format_bytes(s.disk_total_bytes)),
        );
    }

    for (n, (kind, running)) in others.iter().enumerate() {
        let state = if *running { "running" } else { "stopped" };
        line(
            &mut out,
            if n == 0 { "Also found" } else { "" },
            &format!("{} install ({state})", kind_label(*kind)),
        );
    }
    out
}

/// 0 running and answering, 1 running but not answering, 3 not running.
pub fn status_exit_code(s: &HostSnapshot) -> i32 {
    match s.service_state {
        ServiceState::Running if s.api_healthy => 0,
        ServiceState::Running => 1,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testutil::{temp_dir, write};
    use crate::system::BackupKind;
    use std::path::PathBuf;

    fn install(kind: InstallKind) -> Install {
        Install {
            kind,
            port: 8080,
            host: "0.0.0.0".into(),
            db_path: PathBuf::from("/srv/salo/data/salo.db"),
            server_bin: PathBuf::from("/srv/salo/salo-server"),
            root: None,
            env: vec![],
            settings_readable: true,
        }
    }

    fn running_snap() -> HostSnapshot {
        HostSnapshot {
            service_installed: true,
            service_state: ServiceState::Running,
            boot_enabled: true,
            uptime_secs: Some(3 * 3600 + 12 * 60),
            port: 8080,
            host_bind: "0.0.0.0".into(),
            db_path: "/srv/salo/data/salo.db".into(),
            db_size_bytes: Some(2_200_000),
            api_healthy: true,
            api_has_users: Some(true),
            server_version: Some("0.3.2".into()),
            schema_version: Some(7),
            lan_ip: Some("192.168.1.20".into()),
            disk_used_bytes: 10_000_000_000,
            disk_total_bytes: 30_000_000_000,
            ..HostSnapshot::default()
        }
    }

    #[test]
    fn render_running_with_tailscale() {
        let mut s = running_snap();
        s.tailscale_mode = TailscaleMode::Serve;
        s.tailscale_dns = Some("box.tail1234.ts.net.".into());
        let out = render(&install(InstallKind::User), &s, &LastBackup::None, &[]);
        assert!(out.starts_with("Salo 0.3.2 · User service install"), "{out}");
        assert!(out.contains("running for"), "{out}");
        assert!(out.contains("http://192.168.1.20:8080"), "{out}");
        assert!(out.contains("https://box.tail1234.ts.net "), "{out}");
        assert!(out.contains("(Tailscale, private)"), "{out}");
        assert!(out.contains("Accounts       set up"), "{out}");
        assert!(out.contains("Start on boot  on"), "{out}");
        assert!(out.contains("schema 7"), "{out}");
        assert!(out.contains("none yet"), "{out}");
    }

    #[test]
    fn render_no_accounts_yet() {
        let mut s = running_snap();
        s.api_has_users = Some(false);
        let out = render(&install(InstallKind::Dedicated), &s, &LastBackup::None, &[]);
        assert!(out.contains("none yet — the first sign-up becomes the owner"), "{out}");
    }

    #[test]
    fn render_needs_sudo_for_backups_and_settings() {
        let mut i = install(InstallKind::Dedicated);
        i.settings_readable = false;
        let out = render(&i, &running_snap(), &LastBackup::NeedsSudo, &[]);
        assert!(out.contains("8080 (assumed — run sudo salo --status to read settings)"), "{out}");
        assert!(out.contains("Last backup    run sudo salo --status to see"), "{out}");
        assert!(out.contains("/srv/salo/data/salo.db (assumed)"), "{out}");
    }

    #[test]
    fn render_lists_other_installs() {
        let last = LastBackup::Some(BackupEntry {
            name: "salo-20261218-030000.db.gz".into(),
            kind: BackupKind::Snapshot,
            size_bytes: 1000,
            mtime_epoch: 1_766_000_000,
        });
        let out = render(
            &install(InstallKind::User),
            &running_snap(),
            &last,
            &[(InstallKind::Dedicated, false)],
        );
        assert!(out.contains("Also found     Dedicated install (stopped)"), "{out}");
        assert!(out.contains("salo-20261218-030000.db.gz"), "{out}");
    }

    #[test]
    fn render_stopped_and_portable_boot() {
        let mut s = running_snap();
        s.service_state = ServiceState::Stopped;
        // Another install may answer on the same port: none of that belongs to this one.
        let out = render(&install(InstallKind::Portable), &s, &LastBackup::None, &[]);
        assert!(out.starts_with("Salo · Portable install"), "{out}");
        assert!(out.contains("Server         stopped — start it with salo --start"), "{out}");
        assert!(out.contains("not available for a Portable install"), "{out}");
        assert!(!out.contains("Accounts"), "{out}");
        assert!(!out.contains("schema"), "{out}");
    }

    #[test]
    fn exit_codes() {
        let mut s = running_snap();
        assert_eq!(status_exit_code(&s), 0);
        s.api_healthy = false;
        assert_eq!(status_exit_code(&s), 1);
        s.service_state = ServiceState::Stopped;
        assert_eq!(status_exit_code(&s), 3);
        s.service_state = ServiceState::Failed;
        assert_eq!(status_exit_code(&s), 3);
    }

    #[test]
    fn stale_pid_is_not_running() {
        let root = temp_dir("stalepid");
        let mut i = install(InstallKind::Portable);
        i.root = Some(root.clone());
        assert_eq!(portable_pid(&i), None);
        write(&root.join("salo.pid"), &format!("{}\n", std::process::id()));
        assert_eq!(portable_pid(&i), None);
        assert!(!is_running(&i));
        write(&root.join("salo.pid"), "garbage");
        assert_eq!(portable_pid(&i), None);
        fs::remove_dir_all(root).unwrap();
    }
}
