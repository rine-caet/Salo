//! Finds the Salo installs on this machine and picks the one to act on.

use super::args::InstallKind;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const DEDICATED_SERVER_BIN: &str = "/usr/local/bin/salo-server";
pub const DEDICATED_DEFAULT_DB: &str = "/var/lib/salo/salo.db";
pub const USER_UNIT: &str = "salo-server.service";

/// Where to look. `from_env` gives the real places; tests point it at temp dirs.
#[derive(Debug, Clone)]
pub struct Probe {
    pub etc: PathBuf,
    pub home: PathBuf,
    pub config_home: PathBuf,
}

impl Probe {
    pub fn from_env() -> Probe {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        Probe { etc: PathBuf::from("/etc"), home, config_home }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub kind: InstallKind,
    pub port: u16,
    pub host: String,
    pub db_path: PathBuf,
    pub server_bin: PathBuf,
    /// Portable: its folder (~/.local/share/salo).
    pub root: Option<PathBuf>,
    /// The settings the server runs with (KEY, VALUE).
    pub env: Vec<(String, String)>,
    /// False when the settings file exists but this user may not read it.
    pub settings_readable: bool,
}

impl Install {
    pub fn data_dir(&self) -> PathBuf {
        self.db_path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn backup_dir(&self) -> PathBuf {
        self.data_dir().join("backups")
    }

    pub fn label(&self) -> &'static str {
        kind_label(self.kind)
    }
}

pub fn kind_label(kind: InstallKind) -> &'static str {
    match kind {
        InstallKind::Dedicated => "Dedicated",
        InstallKind::Portable => "Portable",
        InstallKind::User => "User service",
    }
}

/// `KEY=VALUE` lines; blank lines and `#` comments skipped; one layer of quotes removed.
pub fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), unquote(v.trim()).to_string()))
        })
        .collect()
}

fn unquote(v: &str) -> &str {
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

/// Splits a unit value into words, keeping quoted words whole (quotes removed).
fn unit_words(value: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut in_word = false;
    for c in value.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_word = true;
            }
            None if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            None => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    words
}

fn unit_lines<'a>(texts: &'a [String]) -> impl Iterator<Item = (&'a str, &'a str)> {
    texts.iter().flat_map(|t| t.lines()).filter_map(|l| {
        let l = l.trim();
        if l.starts_with('#') || l.starts_with(';') {
            return None;
        }
        let (k, v) = l.split_once('=')?;
        Some((k.trim(), v.trim()))
    })
}

fn unit_value(texts: &[String], key: &str) -> Option<String> {
    unit_lines(texts).filter(|(k, _)| *k == key).map(|(_, v)| v.to_string()).last()
}

/// Reads a systemd unit and its drop-ins, in order: the `Environment=` pairs, and the
/// program of the last non-empty `ExecStart=` (an empty `ExecStart=` clears earlier ones).
pub fn parse_unit(texts: &[String]) -> (Vec<(String, String)>, Option<PathBuf>) {
    let mut env: Vec<(String, String)> = Vec::new();
    let mut exec = None;
    for (key, value) in unit_lines(texts) {
        match key {
            "Environment" => {
                for word in unit_words(value) {
                    if let Some((k, v)) = word.split_once('=') {
                        env.retain(|(old, _)| old != k);
                        env.push((k.to_string(), v.to_string()));
                    }
                }
            }
            "ExecStart" => {
                exec = unit_words(value).into_iter().next().map(|w| {
                    PathBuf::from(w.trim_start_matches(|c| matches!(c, '-' | '@' | ':' | '+' | '!')))
                });
            }
            _ => {}
        }
    }
    (env, exec)
}

fn read_env(path: &Path) -> (Vec<(String, String)>, bool) {
    match fs::read_to_string(path) {
        Ok(text) => (parse_env_file(&text), true),
        Err(e) if e.kind() == ErrorKind::NotFound => (Vec::new(), true),
        Err(_) => (Vec::new(), false),
    }
}

fn env_get<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
    env.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
}

/// A relative path in the settings is relative to the folder the server runs in.
fn resolve(base: &Path, path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    base.join(p.components().filter(|c| !matches!(c, std::path::Component::CurDir)).collect::<PathBuf>())
}

#[allow(clippy::too_many_arguments)]
fn build(
    kind: InstallKind,
    env: Vec<(String, String)>,
    settings_readable: bool,
    server_bin: PathBuf,
    root: Option<PathBuf>,
    run_dir: &Path,
    default_db: &str,
    default_host: &str,
) -> Install {
    let port = env_get(&env, "SALO_PORT").and_then(|v| v.parse().ok()).unwrap_or(8080);
    let host = env_get(&env, "SALO_HOST").unwrap_or(default_host).to_string();
    let db_path = resolve(run_dir, env_get(&env, "SALO_DB_PATH").unwrap_or(default_db));
    Install { kind, port, host, db_path, server_bin, root, env, settings_readable }
}

pub fn find_installs(p: &Probe) -> Vec<Install> {
    let mut found = Vec::new();

    if p.etc.join("systemd/system/salo.service").exists() {
        let (env, readable) = read_env(&p.etc.join("salo/salo.env"));
        found.push(build(
            InstallKind::Dedicated,
            env,
            readable,
            PathBuf::from(DEDICATED_SERVER_BIN),
            None,
            Path::new("/var/lib/salo"),
            DEDICATED_DEFAULT_DB,
            "0.0.0.0", // what install.sh writes for a Dedicated install
        ));
    }

    let root = p.home.join(".local/share/salo");
    if root.join("bin/salo-server").exists() {
        let (env, readable) = read_env(&root.join("salo.env"));
        let default_db = root.join("data/salo.db").to_string_lossy().into_owned();
        found.push(build(
            InstallKind::Portable,
            env,
            readable,
            root.join("bin/salo-server"),
            Some(root.clone()),
            &root,
            &default_db,
            "127.0.0.1",
        ));
    }

    let unit_dir = p.config_home.join("systemd/user");
    let unit = unit_dir.join(USER_UNIT);
    if unit.exists() {
        let mut texts = vec![fs::read_to_string(&unit).unwrap_or_default()];
        let mut dropins: Vec<PathBuf> = fs::read_dir(unit_dir.join(format!("{USER_UNIT}.d")))
            .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
            .unwrap_or_default();
        dropins.retain(|path| path.extension().is_some_and(|x| x == "conf"));
        dropins.sort();
        texts.extend(dropins.iter().map(|d| fs::read_to_string(d).unwrap_or_default()));
        let (env, exec) = parse_unit(&texts);
        let run_dir = unit_value(&texts, "WorkingDirectory")
            .map(PathBuf::from)
            .unwrap_or_else(|| p.home.clone());
        found.push(build(
            InstallKind::User,
            env,
            true,
            exec.unwrap_or_else(|| PathBuf::from("salo-server")),
            None,
            &run_dir,
            "./data/salo.db",
            "127.0.0.1", // the server's own default
        ));
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChooseError {
    NoneFound,
    NotFound(InstallKind),
    Ambiguous(Vec<InstallKind>),
}

impl fmt::Display for ChooseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoneFound => write!(
                f,
                "no Salo install found on this machine. Install one with install.sh from a Salo bundle."
            ),
            Self::NotFound(kind) => write!(f, "no {} install found on this machine.", kind_label(*kind)),
            Self::Ambiguous(kinds) => {
                let names: Vec<&str> = kinds.iter().map(|k| k.word()).collect();
                write!(
                    f,
                    "found more than one Salo install ({}) and can't tell which you mean.\n\
                     See each with: salo --install <{}> --status, then add --install to your command.",
                    names.join(", "),
                    names.join("|")
                )
            }
        }
    }
}

/// Picks the install to act on: the one asked for; the only one; or the only running one.
pub fn choose(
    found: &[Install],
    wanted: Option<InstallKind>,
    running: &dyn Fn(&Install) -> bool,
) -> Result<usize, ChooseError> {
    if let Some(kind) = wanted {
        return found.iter().position(|i| i.kind == kind).ok_or(ChooseError::NotFound(kind));
    }
    match found.len() {
        0 => Err(ChooseError::NoneFound),
        1 => Ok(0),
        _ => {
            let live: Vec<usize> = (0..found.len()).filter(|&i| running(&found[i])).collect();
            match live.as_slice() {
                [only] => Ok(*only),
                _ => Err(ChooseError::Ambiguous(found.iter().map(|i| i.kind).collect())),
            }
        }
    }
}

/// Another found install that is running on the same port as `found[target]`.
pub fn port_conflict(
    target: usize,
    found: &[Install],
    running: &dyn Fn(&Install) -> bool,
) -> Option<usize> {
    let port = found.get(target)?.port;
    (0..found.len()).find(|&j| j != target && found[j].port == port && running(&found[j]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testutil::{temp_dir, write};

    fn probe(base: &Path) -> Probe {
        Probe {
            etc: base.join("etc"),
            home: base.join("home"),
            config_home: base.join("home/.config"),
        }
    }

    fn mk(kind: InstallKind, port: u16) -> Install {
        Install {
            kind,
            port,
            host: "0.0.0.0".into(),
            db_path: PathBuf::from("/x/salo.db"),
            server_bin: PathBuf::from("/x/salo-server"),
            root: None,
            env: vec![],
            settings_readable: true,
        }
    }

    #[test]
    fn finds_each_kind() {
        let base = temp_dir("finds");
        let p = probe(&base);
        assert!(find_installs(&p).is_empty());
        write(&base.join("etc/systemd/system/salo.service"), "[Service]\n");
        write(&base.join("home/.local/share/salo/bin/salo-server"), "");
        write(
            &base.join("home/.config/systemd/user/salo-server.service"),
            "[Service]\nExecStart=/opt/salo-server\n",
        );
        let kinds: Vec<InstallKind> = find_installs(&p).iter().map(|i| i.kind).collect();
        assert_eq!(kinds, vec![InstallKind::Dedicated, InstallKind::Portable, InstallKind::User]);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reads_ports_and_db_paths() {
        let base = temp_dir("reads");
        let p = probe(&base);
        write(&base.join("etc/systemd/system/salo.service"), "");
        write(&base.join("etc/salo/salo.env"), "SALO_PORT=8181\n");
        let root = base.join("home/.local/share/salo");
        write(&root.join("bin/salo-server"), "");
        write(
            &root.join("salo.env"),
            "# comment\n\nSALO_HOST=127.0.0.1\nSALO_PORT=\"18123\"\nSALO_DB_PATH=/x/salo.db\n",
        );
        let unit_dir = base.join("home/.config/systemd/user");
        write(
            &unit_dir.join("salo-server.service"),
            "[Service]\nWorkingDirectory=/srv/salo\nEnvironment=SALO_PORT=8080\nExecStart=/a/b\n",
        );
        write(
            &unit_dir.join("salo-server.service.d/10-pin.conf"),
            "[Service]\nEnvironment=\"SALO_PORT=9001\"\nExecStart=\nExecStart=/c/d --flag\n",
        );

        let found = find_installs(&p);
        let ded = &found[0];
        assert_eq!((ded.port, ded.settings_readable), (8181, true));
        assert_eq!(ded.db_path, PathBuf::from(DEDICATED_DEFAULT_DB));
        assert_eq!(ded.server_bin, PathBuf::from(DEDICATED_SERVER_BIN));

        let portable = &found[1];
        assert_eq!(portable.port, 18123);
        assert_eq!(portable.host, "127.0.0.1");
        assert_eq!(portable.db_path, PathBuf::from("/x/salo.db"));
        assert_eq!(portable.server_bin, root.join("bin/salo-server"));
        assert_eq!(portable.root.as_deref(), Some(root.as_path()));
        assert!(portable.env.contains(&("SALO_PORT".into(), "18123".into())));

        let user = &found[2];
        assert_eq!(user.port, 9001);
        assert_eq!(user.server_bin, PathBuf::from("/c/d"));
        assert_eq!(user.db_path, PathBuf::from("/srv/salo/data/salo.db"));
        assert_eq!(user.backup_dir(), PathBuf::from("/srv/salo/data/backups"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn unreadable_dedicated_settings_are_flagged() {
        use std::os::unix::fs::PermissionsExt;
        let base = temp_dir("unreadable");
        write(&base.join("etc/systemd/system/salo.service"), "");
        let env = base.join("etc/salo/salo.env");
        write(&env, "SALO_PORT=8181\n");
        fs::set_permissions(&env, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_to_string(&env).is_err() {
            let ded = &find_installs(&probe(&base))[0];
            assert!(!ded.settings_readable);
            assert_eq!(ded.port, 8080);
            assert_eq!(ded.host, "0.0.0.0", "install.sh writes 0.0.0.0 for Dedicated");
        } // else running as root: nothing to check
        fs::set_permissions(&env, fs::Permissions::from_mode(0o600)).unwrap();
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn choose_prefers_the_running_one() {
        let found = [mk(InstallKind::Dedicated, 8080), mk(InstallKind::User, 8080)];
        let running = |i: &Install| i.kind == InstallKind::User;
        assert_eq!(choose(&found, None, &running), Ok(1));
        assert_eq!(choose(&found[..1], None, &|_| false), Ok(0));
        assert_eq!(choose(&[], None, &|_| false), Err(ChooseError::NoneFound));
    }

    #[test]
    fn choose_refuses_to_guess() {
        let found = [mk(InstallKind::Dedicated, 8080), mk(InstallKind::User, 8080)];
        let err = choose(&found, None, &|_| false).unwrap_err();
        assert_eq!(err, ChooseError::Ambiguous(vec![InstallKind::Dedicated, InstallKind::User]));
        let msg = err.to_string();
        assert!(msg.contains("--install <dedicated|user>"), "{msg}");
        assert!(!msg.contains("--install dedicated"), "must not nudge toward one: {msg}");
        assert!(matches!(choose(&found, None, &|_| true), Err(ChooseError::Ambiguous(_))));
    }

    #[test]
    fn choose_honours_install_flag() {
        let found = [mk(InstallKind::Dedicated, 8080), mk(InstallKind::User, 8080)];
        let running = |i: &Install| i.kind == InstallKind::User;
        assert_eq!(choose(&found, Some(InstallKind::Dedicated), &running), Ok(0));
        assert_eq!(
            choose(&found, Some(InstallKind::Portable), &running),
            Err(ChooseError::NotFound(InstallKind::Portable))
        );
    }

    #[test]
    fn port_conflict_names_the_other_running_install() {
        let found = [
            mk(InstallKind::Dedicated, 8080),
            mk(InstallKind::Portable, 9000),
            mk(InstallKind::User, 8080),
        ];
        let user_running = |i: &Install| i.kind == InstallKind::User;
        assert_eq!(port_conflict(0, &found, &user_running), Some(2));
        assert_eq!(port_conflict(1, &found, &user_running), None);
        assert_eq!(port_conflict(0, &found, &|_| false), None);
        assert_eq!(port_conflict(2, &found, &|_| true), Some(0));
    }
}
