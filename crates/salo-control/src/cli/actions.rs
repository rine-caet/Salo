//! Carries out an action on the chosen install.

use super::args::{Action, Cli, InstallKind, TsMode};
use super::install::{port_conflict, Install, USER_UNIT};
use super::localdata;
use super::status::{addresses, gather, is_running, portable_pid};
use crate::system::{
    fetch_backups_local, format_bytes, is_running_as_root, parse_backups_output, parse_db_check,
    probe_health, BackupEntry, BackupKind,
};
use chrono::{Local, TimeZone};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const SALO_ADMIN: &str = "/usr/local/bin/salo-admin";
/// A server older than 0.4.0-pre5 doesn't know `reset-password` and would start serving
/// instead. It can never listen on this host name, so it stops with an error. salo-admin
/// sets the same one for a Dedicated install.
pub const NO_LISTEN_HOST: &str = "reset-password.invalid";
/// The first server API level with `reset-password`.
const RESET_API_LEVEL: u32 = 7;
const START_WAIT: Duration = Duration::from_secs(15);
const STOP_WAIT: Duration = Duration::from_secs(10);

/// Whether this kind of install can do this action; `Err` is the reason, for the person.
pub fn available(kind: InstallKind, a: &Action) -> Result<(), &'static str> {
    match (kind, a) {
        (InstallKind::Portable, Action::Boot(_)) => Err(
            "a Portable install has no background service, so it can't start on boot.\n\
             For that, run install.sh again and choose the Dedicated install.",
        ),
        (InstallKind::User, Action::Update { .. }) => Err(
            "this user service wasn't set up by install.sh, so salo can't update it.\n\
             Replace its program the same way it was put there.",
        ),
        _ => Ok(()),
    }
}

/// The `salo-admin` arguments for a Dedicated install, or `None` when salo-admin has no such
/// command (those are handled without it).
pub fn admin_args(a: &Action) -> Option<Vec<String>> {
    let words: Vec<String> = match a {
        Action::Start => vec!["start".into()],
        Action::Stop => vec!["stop".into()],
        Action::Restart => vec!["restart".into()],
        Action::Boot(true) => vec!["enable-boot".into()],
        Action::Boot(false) => vec!["disable-boot".into()],
        Action::Tailscale(mode) => vec![
            "tailscale-mode".into(),
            match mode {
                TsMode::Off => "lan",
                TsMode::Private => "serve",
                TsMode::Public => "funnel",
            }
            .into(),
        ],
        Action::Backup => vec!["backup".into()],
        Action::Backups => vec!["list-backups".into()],
        Action::Restore { name: Some(name) } => vec!["restore".into(), name.clone()],
        Action::Check => vec!["db-check".into()],
        Action::Update { bundle } => vec!["update".into(), bundle.to_string_lossy().into_owned()],
        Action::Reset => vec!["factory-reset".into()],
        Action::ResetPassword { username } => vec!["reset-password".into(), username.clone()],
        Action::Logs { lines, follow: false } => vec!["logs".into(), lines.to_string()],
        _ => return None,
    };
    Some(words)
}

/// The program and arguments that run salo-admin: directly as root, else through sudo.
pub fn elevate(argv: Vec<String>, is_root: bool) -> (String, Vec<String>) {
    if is_root {
        (SALO_ADMIN.to_string(), argv)
    } else {
        let mut args = vec![SALO_ADMIN.to_string()];
        args.extend(argv);
        ("sudo".to_string(), args)
    }
}

/// `systemctl` arguments for the user service.
pub fn user_unit_args(a: &Action) -> Option<Vec<&'static str>> {
    let verb = match a {
        Action::Start => "start",
        Action::Stop => "stop",
        Action::Restart => "restart",
        Action::Boot(true) => "enable",
        Action::Boot(false) => "disable",
        _ => return None,
    };
    Some(vec!["--user", verb, USER_UNIT])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Yes,
    No,
    NoTerminal,
}

/// Asks the person to type `word` before something that can't be undone.
pub fn confirm(
    word: &str,
    yes: bool,
    is_tty: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Confirm {
    if yes {
        return Confirm::Yes;
    }
    if !is_tty {
        return Confirm::NoTerminal;
    }
    let _ = write!(out, "Type {word} to go ahead, or press Enter to cancel: ");
    let _ = out.flush();
    let mut line = String::new();
    if input.read_line(&mut line).is_err() {
        return Confirm::No;
    }
    if line.trim() == word {
        Confirm::Yes
    } else {
        Confirm::No
    }
}

// ---------------------------------------------------------------------------------------
// Running things

fn exit_code(result: io::Result<ExitStatus>, what: &str) -> i32 {
    match result {
        Ok(status) => status.code().unwrap_or(1),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            eprintln!("salo: {what} isn't installed on this machine.");
            1
        }
        Err(err) => {
            eprintln!("salo: couldn't run {what}: {err}");
            1
        }
    }
}

/// salo-admin with the terminal attached, so sudo can ask for the password.
fn admin_command(argv: Vec<String>) -> Command {
    let (program, args) = elevate(argv, is_running_as_root());
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd
}

fn run_admin(argv: Vec<String>) -> i32 {
    exit_code(admin_command(argv).status(), "sudo")
}

/// salo-admin with its output captured (sudo still asks on the terminal).
fn admin_output(argv: Vec<String>) -> Result<String, i32> {
    match admin_command(argv).stdout(Stdio::piped()).stderr(Stdio::inherit()).output() {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        Ok(out) => Err(out.status.code().unwrap_or(1)),
        Err(err) => {
            eprintln!("salo: couldn't run sudo: {err}");
            Err(1)
        }
    }
}

fn systemctl_user(args: &[&str]) -> i32 {
    exit_code(Command::new("systemctl").args(args).status(), "systemctl")
}

pub fn wait_until_answering(port: u16, mut still_alive: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + START_WAIT;
    while Instant::now() < deadline {
        if probe_health(port).healthy {
            return true;
        }
        if !still_alive() {
            return false;
        }
        sleep(Duration::from_millis(250));
    }
    false
}

/// Starts a Portable server in the background, the way its salo-start script does.
pub fn portable_start(i: &Install) -> Result<u32, String> {
    let root = i.root.as_ref().ok_or("this install has no folder")?;
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("salo.log"))
        .map_err(|e| format!("couldn't open salo.log: {e}"))?;
    let log_err = log.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&i.server_bin);
    cmd.current_dir(root)
        .envs(i.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log_err);
    // A session of its own, so logging out of SSH doesn't stop it (like nohup).
    unsafe {
        cmd.pre_exec(|| {
            let _ = setsid();
            Ok(())
        });
    }
    let child = cmd.spawn().map_err(|e| format!("couldn't start {}: {e}", i.server_bin.display()))?;
    let pid = child.id();
    fs::write(root.join("salo.pid"), format!("{pid}\n"))
        .map_err(|e| format!("started, but couldn't write salo.pid: {e}"))?;
    Ok(pid)
}

extern "C" {
    fn setsid() -> i32;
}

pub fn portable_stop(i: &Install) -> Result<(), String> {
    let Some(root) = i.root.as_ref() else { return Ok(()) };
    let Some(pid) = portable_pid(i) else {
        let _ = fs::remove_file(root.join("salo.pid"));
        return Ok(());
    };
    let status = Command::new("kill").arg(pid.to_string()).status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("couldn't stop process {pid}"));
    }
    let deadline = Instant::now() + STOP_WAIT;
    while Path::new(&format!("/proc/{pid}")).exists() && !is_zombie(pid) {
        if Instant::now() > deadline {
            return Err(format!("process {pid} didn't stop within 10 seconds"));
        }
        sleep(Duration::from_millis(100));
    }
    let _ = fs::remove_file(root.join("salo.pid"));
    Ok(())
}

fn is_zombie(pid: u32) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rsplit(')').next().map(|rest| rest.trim_start().starts_with('Z')))
        .unwrap_or(false)
}

fn service_start(i: &Install, action: &Action) -> i32 {
    match i.kind {
        InstallKind::Dedicated => run_admin(admin_args(action).unwrap_or_default()),
        InstallKind::User => systemctl_user(&user_unit_args(action).unwrap_or_default()),
        InstallKind::Portable => {
            if matches!(action, Action::Restart) {
                if let Err(err) = portable_stop(i) {
                    eprintln!("salo: {err}");
                    return 1;
                }
            }
            match portable_start(i) {
                Ok(_) => 0,
                Err(err) => {
                    eprintln!("salo: {err}");
                    1
                }
            }
        }
    }
}

/// Stops the server; Ok when it is stopped afterwards.
pub fn stop_server(i: &Install) -> Result<(), String> {
    let code = match i.kind {
        InstallKind::Dedicated => run_admin(admin_args(&Action::Stop).unwrap_or_default()),
        InstallKind::User => systemctl_user(&user_unit_args(&Action::Stop).unwrap_or_default()),
        InstallKind::Portable => return portable_stop(i),
    };
    if code == 0 {
        Ok(())
    } else {
        Err("the server didn't stop".into())
    }
}

/// Starts the server and waits for it to answer.
pub fn start_server(i: &Install) -> Result<(), String> {
    if service_start(i, &Action::Start) != 0 {
        return Err("the server didn't start".into());
    }
    if wait_until_answering(i.port, || is_running(i)) {
        Ok(())
    } else {
        Err("the server started but isn't answering — see salo --logs".into())
    }
}

fn print_reach(i: &Install) {
    println!("Salo is running. Reach it at:");
    for addr in addresses(&gather(i)) {
        println!("  {addr}");
    }
}

/// True when this install isn't running yet something already answers Salo's health check
/// on its port: another Salo, perhaps one this account can't see (another user's, or under
/// sudo the person's own).
fn port_answered_by_another(i: &Install) -> bool {
    !is_running(i) && probe_health(i.port).healthy
}

fn refuse_busy_port(i: &Install) -> i32 {
    eprintln!(
        "salo: something is already answering on port {}: another Salo server, perhaps one this\n\
         account can't see. Stop that one first. Nothing was started.",
        i.port
    );
    1
}

fn start_or_restart(i: &Install, found: &[Install], action: &Action) -> i32 {
    if let Some(idx) = found.iter().position(|f| f == i) {
        if let Some(other) = port_conflict(idx, found, &is_running) {
            let other = &found[other];
            eprintln!(
                "salo: the {} install is already running on port {}.\nStop it first: salo --install {} --stop",
                other.label(),
                other.port,
                other.kind.word()
            );
            return 1;
        }
    }
    if matches!(action, Action::Start) && is_running(i) {
        print_reach(i);
        return 0;
    }
    if port_answered_by_another(i) {
        return refuse_busy_port(i);
    }
    let code = service_start(i, action);
    if code != 0 {
        return code;
    }
    if wait_until_answering(i.port, || is_running(i)) {
        print_reach(i);
        0
    } else {
        eprintln!("salo: Salo started but isn't answering yet. See what happened with: salo --logs");
        1
    }
}

fn stop(i: &Install) -> i32 {
    if !is_running(i) {
        if i.kind == InstallKind::Portable {
            let _ = portable_stop(i);
        }
        println!("Salo is already stopped.");
        return 0;
    }
    match stop_server(i) {
        Ok(()) => {
            println!("Salo is stopped.");
            0
        }
        Err(err) => {
            eprintln!("salo: {err}");
            1
        }
    }
}

fn can_read_system_journal() -> bool {
    if is_running_as_root() {
        return true;
    }
    Command::new("id")
        .arg("-Gn")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .any(|g| matches!(g, "systemd-journal" | "adm" | "wheel"))
        })
        .unwrap_or(false)
}

fn logs(i: &Install, lines: u32, follow: bool) -> i32 {
    let n = lines.to_string();
    match i.kind {
        InstallKind::Dedicated if !follow => run_admin(vec!["logs".into(), n]),
        InstallKind::Dedicated => {
            let args = ["-u", "salo.service", "-f", "-n", n.as_str(), "--no-pager"];
            if can_read_system_journal() {
                exit_code(Command::new("journalctl").args(args).status(), "journalctl")
            } else {
                exit_code(Command::new("sudo").arg("journalctl").args(args).status(), "sudo")
            }
        }
        InstallKind::User => {
            let mut cmd = Command::new("journalctl");
            cmd.args(["--user", "-u", USER_UNIT, "-n", n.as_str(), "--no-pager"]);
            if follow {
                cmd.arg("-f");
            }
            exit_code(cmd.status(), "journalctl")
        }
        InstallKind::Portable => {
            let log = i.root.clone().unwrap_or_default().join("salo.log");
            if !log.exists() {
                println!("No log yet: the server hasn't been started with salo.");
                return 0;
            }
            let mut cmd = Command::new("tail");
            cmd.args(["-n", n.as_str()]);
            if follow {
                cmd.arg("-f");
            }
            exit_code(cmd.arg(&log).status(), "tail")
        }
    }
}

fn check(i: &Install) -> i32 {
    let raw = match i.kind {
        InstallKind::Dedicated => match admin_output(vec!["db-check".into()]) {
            Ok(out) => out,
            Err(code) => return code,
        },
        _ => {
            let out = Command::new(&i.server_bin)
                .args(["db-check", "--db"])
                .arg(&i.db_path)
                .stderr(Stdio::inherit())
                .output();
            match out {
                Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
                Err(err) => {
                    eprintln!("salo: couldn't run {}: {err}", i.server_bin.display());
                    return 1;
                }
            }
        }
    };
    let report = match parse_db_check(&raw) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("salo: the database check didn't give a readable answer: {err}");
            return 1;
        }
    };
    if report.integrity_ok {
        println!(
            "The database looks healthy: integrity check passed, schema {} (this version expects {}).",
            report.schema_version, report.bundled_version
        );
        0
    } else {
        println!("The database check found problems:");
        for line in report.integrity.iter().take(10) {
            println!("  {line}");
        }
        println!("Put a backup back with salo --restore, or ask for help before changing anything.");
        1
    }
}

fn boot(i: &Install, on: bool) -> i32 {
    match i.kind {
        InstallKind::Dedicated => run_admin(admin_args(&Action::Boot(on)).unwrap_or_default()),
        InstallKind::User => {
            let code = systemctl_user(&user_unit_args(&Action::Boot(on)).unwrap_or_default());
            if code == 0 && on && !linger_on() {
                println!(
                    "Note: your user services only run while you're logged in. To keep Salo running\n\
                     after a reboot before anyone logs in, run once: sudo loginctl enable-linger $USER"
                );
            }
            code
        }
        InstallKind::Portable => 1, // refused by `available`
    }
}

fn linger_on() -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    Command::new("loginctl")
        .args(["show-user", &user, "-p", "Linger"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "Linger=yes")
        .unwrap_or(false)
}

fn tailscale(i: &Install, mode: TsMode) -> i32 {
    if i.kind == InstallKind::Dedicated {
        return run_admin(admin_args(&Action::Tailscale(mode)).unwrap_or_default());
    }
    let code = run_steps(&tailscale_steps(mode, i.port), &mut |args| {
        exit_code(Command::new("tailscale").args(args).status(), "tailscale")
    });
    if code == 0 && mode == TsMode::Off {
        println!("Tailscale sharing is off: Salo is reachable on your home network only.");
    }
    if code != 0 {
        eprintln!(
            "salo: Tailscale said no. If it was about permission, run this once and try again:\n  sudo tailscale set --operator=$USER"
        );
    }
    code
}

/// The `tailscale` commands for a mode, run in order; any failure stops the rest.
pub fn tailscale_steps(mode: TsMode, port: u16) -> Vec<Vec<String>> {
    let mut steps = vec![vec!["serve".to_string(), "reset".to_string()]];
    match mode {
        TsMode::Off => {}
        TsMode::Private => steps.push(vec!["serve".into(), "--bg".into(), port.to_string()]),
        TsMode::Public => steps.push(vec!["funnel".into(), "--bg".into(), port.to_string()]),
    }
    steps
}

/// Runs steps in order with `exec`; returns the first non-zero code, else 0.
pub fn run_steps(steps: &[Vec<String>], exec: &mut dyn FnMut(&[String]) -> i32) -> i32 {
    for step in steps {
        let code = exec(step);
        if code != 0 {
            return code;
        }
    }
    0
}

/// A new folder only this user can open, under `base`; fails rather than reuse one.
pub fn private_work_dir(base: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let mut last_err = None;
    for _ in 0..16 {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = base.join(format!("salo-update-{}-{nanos:09}-{n}", std::process::id()));
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Ok(path),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::other("couldn't make a work folder")))
}

fn update(i: &Install, bundle: &Path) -> i32 {
    let bundle = match fs::canonicalize(bundle) {
        Ok(path) if path.is_file() => path,
        _ => {
            eprintln!("salo: can't find the bundle {}", bundle.display());
            return 1;
        }
    };
    if i.kind == InstallKind::Dedicated {
        return run_admin(admin_args(&Action::Update { bundle }).unwrap_or_default());
    }
    let work = match private_work_dir(&std::env::temp_dir()) {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("salo: couldn't make a work folder: {err}");
            return 1;
        }
    };
    let code = (|| {
        let unpacked = Command::new("tar").arg("-xzf").arg(&bundle).arg("-C").arg(&work).status();
        if exit_code(unpacked, "tar") != 0 {
            eprintln!("salo: couldn't unpack {}", bundle.display());
            return 1;
        }
        let installer = [work.join("salo/install.sh"), work.join("install.sh")]
            .into_iter()
            .find(|p| p.is_file());
        let Some(installer) = installer else {
            eprintln!("salo: that file isn't a Salo bundle (no install.sh inside).");
            return 1;
        };
        let status = Command::new("bash")
            .arg(&installer)
            .args(["--update", "--mode", "local"])
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .status();
        exit_code(status, "bash")
    })();
    let _ = fs::remove_dir_all(&work);
    code
}

pub fn print_backups(list: &[BackupEntry]) {
    if list.is_empty() {
        println!("No backups yet. Make one with: salo --backup");
        return;
    }
    let mut list = list.to_vec();
    list.sort_by_key(|b| std::cmp::Reverse(b.mtime_epoch));
    let width = list.iter().map(|b| b.name.len()).max().unwrap_or(0);
    for b in &list {
        let when = Local
            .timestamp_opt(b.mtime_epoch, 0)
            .single()
            .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        let kind = match b.kind {
            BackupKind::Snapshot => "backup",
            BackupKind::Directory => "safety copy",
        };
        println!("  {:<width$}  {when}  {:>9}  {kind}", b.name, format_bytes(b.size_bytes));
    }
}

/// The backups, read directly where allowed, else through salo-admin (Dedicated).
pub fn list_backups(i: &Install) -> Result<Vec<BackupEntry>, i32> {
    let readable = !matches!(
        fs::metadata(i.backup_dir()),
        Err(ref e) if e.kind() == io::ErrorKind::PermissionDenied
    );
    if readable {
        if let Ok(list) = fetch_backups_local(&i.db_path.to_string_lossy()) {
            return Ok(list);
        }
    }
    if i.kind != InstallKind::Dedicated {
        eprintln!("salo: can't read {}", i.backup_dir().display());
        return Err(1);
    }
    admin_output(vec!["list-backups".into()]).map(|raw| parse_backups_output(&raw))
}

fn ask(word: &str, yes: bool) -> Confirm {
    let stdin = io::stdin();
    let is_tty = stdin.is_terminal();
    confirm(word, yes, is_tty, &mut stdin.lock(), &mut io::stdout())
}

fn confirmed(word: &str, yes: bool) -> bool {
    match ask(word, yes) {
        Confirm::Yes => true,
        Confirm::No => {
            println!("Nothing changed.");
            false
        }
        Confirm::NoTerminal => {
            eprintln!("salo: add --yes to do this without a terminal. Nothing changed.");
            false
        }
    }
}

/// `salo-server reset-password` for a Portable or user-service install, run as this user
/// with that install's data settings.
pub fn reset_password_command(i: &Install, username: &str) -> Command {
    let mut cmd = Command::new(&i.server_bin);
    cmd.args(["reset-password", username])
        .envs(i.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .env("SALO_DB_PATH", &i.db_path)
        .env("SALO_HOST", NO_LISTEN_HOST);
    cmd
}

/// Runs a reset-password command and returns the password: a current server prints nothing
/// else on stdout. Its error messages (unknown user) are passed on to the terminal.
pub fn temporary_password(cmd: &mut Command) -> Result<String, String> {
    cmd.stdin(Stdio::null());
    let out = cmd
        .output()
        .map_err(|e| format!("couldn't run {}: {e}", cmd.get_program().to_string_lossy()))?;
    let errors = String::from_utf8_lossy(&out.stderr);
    eprint!("{errors}");
    let text = String::from_utf8_lossy(&out.stdout);
    // The last line, in case sudo printed a notice of its own first.
    match text.lines().map(str::trim).rfind(|l| !l.is_empty()) {
        Some(password) if out.status.success() => Ok(password.to_string()),
        // The server said why itself.
        _ if errors.contains("reset-password: ") => Err("the password wasn't reset.".into()),
        _ => Err("the password wasn't reset. If the server is older than 0.4.0-pre5, update it first."
            .into()),
    }
}

fn reset_password(i: &Install, username: &str, yes: bool) -> i32 {
    if i.kind != InstallKind::Dedicated && !i.db_path.is_file() {
        eprintln!("salo: there's no database at {} yet.", i.db_path.display());
        return 1;
    }
    // Without the settings file the port is a guess, and could be another server's.
    if i.settings_readable
        && is_running(i)
        && probe_health(i.port).api_level.is_some_and(|level| level < RESET_API_LEVEL)
    {
        eprintln!("salo: this server is too old to reset passwords. Update it to 0.4.0-pre5 or later.");
        return 1;
    }
    println!("This gives {username} a new temporary password and signs them out on their devices.");
    if !confirmed(username, yes) {
        return 1;
    }
    let mut cmd = match i.kind {
        InstallKind::Dedicated => admin_command(
            admin_args(&Action::ResetPassword { username: username.to_string() }).unwrap_or_default(),
        ),
        _ => reset_password_command(i, username),
    };
    match temporary_password(&mut cmd) {
        Ok(password) => {
            println!("Temporary password for {username}:\n\n  {password}\n");
            println!("They sign in with it, then choose their own under Profile > Settings.");
            0
        }
        Err(err) => {
            eprintln!("salo: {err}");
            1
        }
    }
}

/// Carries out `cli.action` on `i`. Help, version, status and the menu are handled by the
/// caller.
pub fn run(i: &Install, found: &[Install], cli: &Cli) -> i32 {
    if let Err(why) = available(i.kind, &cli.action) {
        eprintln!("salo: {why}");
        return 1;
    }
    match &cli.action {
        Action::Start | Action::Restart => start_or_restart(i, found, &cli.action),
        Action::Stop => stop(i),
        Action::Logs { lines, follow } => logs(i, *lines, *follow),
        Action::Check => check(i),
        Action::Boot(on) => boot(i, *on),
        Action::Tailscale(mode) => tailscale(i, *mode),
        Action::Update { bundle } => update(i, bundle),
        Action::ResetPassword { username } => reset_password(i, username, cli.yes),
        Action::Backups => match list_backups(i) {
            Ok(list) => {
                print_backups(&list);
                0
            }
            Err(code) => code,
        },
        Action::Restore { name: None } => {
            let list = list_backups(i).unwrap_or_default();
            print_backups(&list);
            if !list.is_empty() {
                println!("Pick one: salo --restore <name>");
            }
            2
        }
        Action::Restore { name: Some(_) } | Action::Reset => {
            // salo-admin starts salo.service again afterwards, even if it was stopped.
            if i.kind == InstallKind::Dedicated && port_answered_by_another(i) {
                return refuse_busy_port(i);
            }
            let word = if cli.action == Action::Reset {
                println!("Factory reset removes every account and entry (a safety copy is made first).");
                "reset"
            } else {
                "restore"
            };
            if !confirmed(word, cli.yes) {
                return 1;
            }
            match i.kind {
                InstallKind::Dedicated => run_admin(admin_args(&cli.action).unwrap_or_default()),
                _ => local_data(i, &cli.action),
            }
        }
        Action::Backup => match i.kind {
            InstallKind::Dedicated => run_admin(admin_args(&Action::Backup).unwrap_or_default()),
            _ => local_data(i, &Action::Backup),
        },
        Action::Status | Action::Control | Action::Version | Action::Help => 2,
    }
}

/// Backup, restore and reset for installs whose data belongs to the person. The server is
/// stopped around restore and reset, and started again only if it was running before.
fn local_data(i: &Install, a: &Action) -> i32 {
    let db = &i.db_path;
    let dir = i.backup_dir();
    let was_running = is_running(i);
    let mut stop = || if was_running { stop_server(i) } else { Ok(()) };
    let mut start = || if was_running { start_server(i) } else { Ok(()) };
    let result = match a {
        Action::Backup => {
            localdata::snapshot_backup(db, &dir).map(|p| format!("Backup made: {}", p.display()))
        }
        Action::Restore { name: Some(name) } => {
            localdata::restore(db, &dir, name, &mut stop, &mut start)
        }
        Action::Reset => localdata::reset(db, &dir, &mut stop, &mut start),
        _ => return 2,
    };
    match result {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(err) => {
            eprintln!("salo: {err}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn v(words: &[&str]) -> Option<Vec<String>> {
        Some(words.iter().map(|w| w.to_string()).collect())
    }

    #[test]
    fn admin_args_cover_every_dedicated_action() {
        assert_eq!(admin_args(&Action::Start), v(&["start"]));
        assert_eq!(admin_args(&Action::Stop), v(&["stop"]));
        assert_eq!(admin_args(&Action::Restart), v(&["restart"]));
        assert_eq!(admin_args(&Action::Boot(true)), v(&["enable-boot"]));
        assert_eq!(admin_args(&Action::Boot(false)), v(&["disable-boot"]));
        assert_eq!(admin_args(&Action::Tailscale(TsMode::Off)), v(&["tailscale-mode", "lan"]));
        assert_eq!(admin_args(&Action::Tailscale(TsMode::Private)), v(&["tailscale-mode", "serve"]));
        assert_eq!(admin_args(&Action::Tailscale(TsMode::Public)), v(&["tailscale-mode", "funnel"]));
        assert_eq!(admin_args(&Action::Backup), v(&["backup"]));
        assert_eq!(admin_args(&Action::Backups), v(&["list-backups"]));
        assert_eq!(
            admin_args(&Action::Restore { name: Some("salo-x.db.gz".into()) }),
            v(&["restore", "salo-x.db.gz"])
        );
        assert_eq!(admin_args(&Action::Restore { name: None }), None);
        assert_eq!(admin_args(&Action::Check), v(&["db-check"]));
        assert_eq!(
            admin_args(&Action::Update { bundle: PathBuf::from("/tmp/b.tar.gz") }),
            v(&["update", "/tmp/b.tar.gz"])
        );
        assert_eq!(admin_args(&Action::Reset), v(&["factory-reset"]));
        assert_eq!(
            admin_args(&Action::ResetPassword { username: "al ice".into() }),
            v(&["reset-password", "al ice"])
        );
        assert_eq!(admin_args(&Action::Logs { lines: 80, follow: false }), v(&["logs", "80"]));
        assert_eq!(admin_args(&Action::Logs { lines: 80, follow: true }), None);
        assert_eq!(admin_args(&Action::Status), None);
    }

    #[test]
    fn dedicated_actions_go_through_sudo_when_not_root() {
        assert_eq!(
            elevate(vec!["start".into()], false),
            ("sudo".to_string(), vec![SALO_ADMIN.to_string(), "start".to_string()])
        );
        assert_eq!(
            elevate(vec!["start".into()], true),
            (SALO_ADMIN.to_string(), vec!["start".to_string()])
        );
    }

    #[test]
    fn user_unit_args_map_start_stop_boot() {
        assert_eq!(user_unit_args(&Action::Start), Some(vec!["--user", "start", USER_UNIT]));
        assert_eq!(user_unit_args(&Action::Stop), Some(vec!["--user", "stop", USER_UNIT]));
        assert_eq!(user_unit_args(&Action::Restart), Some(vec!["--user", "restart", USER_UNIT]));
        assert_eq!(user_unit_args(&Action::Boot(true)), Some(vec!["--user", "enable", USER_UNIT]));
        assert_eq!(user_unit_args(&Action::Boot(false)), Some(vec!["--user", "disable", USER_UNIT]));
        assert_eq!(user_unit_args(&Action::Backup), None);
    }

    #[test]
    fn unavailable_actions_explain_why() {
        let why = available(InstallKind::Portable, &Action::Boot(true)).unwrap_err();
        assert!(why.contains("Dedicated"), "{why}");
        let why = available(InstallKind::User, &Action::Update { bundle: "b".into() }).unwrap_err();
        assert!(why.contains("install.sh"), "{why}");
        assert!(available(InstallKind::Dedicated, &Action::Boot(true)).is_ok());
        assert!(available(InstallKind::Portable, &Action::Update { bundle: "b".into() }).is_ok());
        assert!(available(InstallKind::User, &Action::Boot(false)).is_ok());
    }

    #[test]
    fn confirm_needs_the_exact_word() {
        let mut out = Vec::new();
        assert_eq!(confirm("reset", false, true, &mut &b"reset\n"[..], &mut out), Confirm::Yes);
        assert!(String::from_utf8_lossy(&out).contains("reset"));
        assert_eq!(confirm("reset", false, true, &mut &b"y\n"[..], &mut Vec::new()), Confirm::No);
        assert_eq!(confirm("reset", false, true, &mut &b""[..], &mut Vec::new()), Confirm::No);
    }

    #[test]
    fn confirm_refuses_without_tty() {
        assert_eq!(
            confirm("restore", false, false, &mut &b"restore\n"[..], &mut Vec::new()),
            Confirm::NoTerminal
        );
    }

    #[test]
    fn tailscale_steps_per_mode() {
        let s = |w: &[&str]| w.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        assert_eq!(tailscale_steps(TsMode::Off, 8080), vec![s(&["serve", "reset"])]);
        assert_eq!(
            tailscale_steps(TsMode::Private, 8080),
            vec![s(&["serve", "reset"]), s(&["serve", "--bg", "8080"])]
        );
        assert_eq!(
            tailscale_steps(TsMode::Public, 9000),
            vec![s(&["serve", "reset"]), s(&["funnel", "--bg", "9000"])]
        );
    }

    #[test]
    fn tailscale_off_fails_when_reset_is_refused() {
        let mut calls = 0;
        let code = run_steps(&tailscale_steps(TsMode::Off, 8080), &mut |_| {
            calls += 1;
            1
        });
        assert_eq!((code, calls), (1, 1));
        let code = run_steps(&tailscale_steps(TsMode::Private, 8080), &mut |args| {
            if args[0] == "serve" && args[1] == "reset" { 1 } else { 0 }
        });
        assert_eq!(code, 1, "a refused reset must not be followed by serve");
    }

    #[test]
    fn work_dir_is_new_and_private() {
        use std::os::unix::fs::PermissionsExt;
        let base = crate::cli::testutil::temp_dir("workdir");
        let a = private_work_dir(&base).unwrap();
        let b = private_work_dir(&base).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o700);
        fs::remove_dir_all(base).unwrap();
    }

    /// A Portable-like install whose "server" is a shell script named reset-password, so
    /// that `sh reset-password <username>` runs it.
    fn stub_install(tag: &str, script: &str) -> (PathBuf, Install) {
        let base = crate::cli::testutil::temp_dir(tag);
        crate::cli::testutil::write(&base.join("reset-password"), script);
        let install = Install {
            kind: InstallKind::Portable,
            port: 1,
            host: "0.0.0.0".into(),
            db_path: base.join("data/salo.db"),
            server_bin: "sh".into(),
            root: Some(base.clone()),
            env: vec![
                ("SALO_HOST".into(), "0.0.0.0".into()),
                ("SALO_DB_PATH".into(), "./data/salo.db".into()),
                ("SALO_EXTERNAL_LOOKUPS".into(), "false".into()),
            ],
            settings_readable: true,
        };
        (base, install)
    }

    fn run_stub(tag: &str, script: &str) -> (PathBuf, Result<String, String>) {
        let (base, install) = stub_install(tag, script);
        let mut cmd = reset_password_command(&install, "al ice");
        cmd.current_dir(&base);
        let result = temporary_password(&mut cmd);
        fs::remove_dir_all(&base).unwrap();
        (base, result)
    }

    #[test]
    fn reset_password_uses_the_installs_data_settings() {
        let (base, got) = run_stub(
            "reset-pw-ok",
            "echo \"$1|$SALO_DB_PATH|$SALO_HOST|$SALO_EXTERNAL_LOOKUPS\"\n",
        );
        // The absolute database path, the unbindable host, and the other settings as they are.
        assert_eq!(
            got,
            Ok(format!("al ice|{}|{NO_LISTEN_HOST}|false", base.join("data/salo.db").display()))
        );
    }

    #[test]
    fn reset_password_needs_success_and_a_password() {
        // An old server that started up instead, then failed to listen.
        let err = run_stub("reset-pw-old", "echo starting; echo 'Error: lookup' >&2; exit 1\n").1;
        assert!(err.unwrap_err().contains("older"));
        let err = run_stub("reset-pw-user", "echo \"reset-password: no user\" >&2; exit 1\n").1;
        assert_eq!(err, Err("the password wasn't reset.".into()));
        assert!(run_stub("reset-pw-empty", "exit 0\n").1.is_err());
        assert_eq!(run_stub("reset-pw-notice", "echo notice; echo pw\n").1, Ok("pw".into()));
    }

    #[test]
    fn yes_skips_the_question() {
        let mut out = Vec::new();
        assert_eq!(confirm("reset", true, false, &mut &b""[..], &mut out), Confirm::Yes);
        assert!(out.is_empty());
    }
}
