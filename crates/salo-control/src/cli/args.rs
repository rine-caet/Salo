//! Reads the `salo` command line: one action flag, plus `--install` and `--yes`.

use std::fmt;
use std::path::PathBuf;

pub const DEFAULT_LOG_LINES: u32 = 50;
pub const MAX_LOG_LINES: u32 = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    Dedicated,
    Portable,
    User,
}

impl InstallKind {
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "dedicated" => Some(Self::Dedicated),
            "portable" => Some(Self::Portable),
            "user" => Some(Self::User),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Dedicated => "dedicated",
            Self::Portable => "portable",
            Self::User => "user",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TsMode {
    Off,
    Private,
    Public,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    Status,
    Logs { lines: u32, follow: bool },
    Backup,
    Backups,
    Restore { name: Option<String> },
    Check,
    Update { bundle: PathBuf },
    Boot(bool),
    Tailscale(TsMode),
    Reset,
    ResetPassword { username: String },
    Control,
    Version,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub action: Action,
    pub install: Option<InstallKind>,
    pub yes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgError {
    TwoActions(String, String),
    Unknown(String),
    BareWord { word: String, suggestion: String },
    MissingValue(&'static str),
    BadValue { flag: &'static str, value: String },
}

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TwoActions(a, b) => {
                write!(f, "use one action at a time ({a} and {b} were both given).")
            }
            Self::Unknown(arg) => write!(f, "unknown option '{arg}'."),
            Self::BareWord { word, suggestion } => {
                write!(f, "did you mean {suggestion}? ('{word}' needs two dashes in front.)")
            }
            Self::MissingValue(flag) => write!(f, "{flag} needs {}.", allowed(flag)),
            Self::BadValue { flag, value } => {
                write!(f, "'{value}' doesn't work with {flag}; it takes {}.", allowed(flag))
            }
        }
    }
}

fn allowed(flag: &str) -> &'static str {
    match flag {
        "--boot" => "on or off",
        "--tailscale" => "off, private or public",
        "--install" => "dedicated, portable or user",
        "--logs" => "a number of lines from 1 to 2000",
        "--update" => "the path to a Salo bundle (.tar.gz)",
        "--reset-password" => "a username",
        _ => "a value",
    }
}

const ACTION_WORDS: &[&str] = &[
    "start", "stop", "restart", "status", "logs", "follow", "backup", "backups", "restore",
    "check", "update", "boot", "tailscale", "reset", "reset-password", "control", "version", "help",
];

/// Parses the arguments after the program name.
pub fn parse_args(args: &[String]) -> Result<Cli, ArgError> {
    let mut chosen: Option<(String, Action)> = None;
    let mut install = None;
    let mut yes = false;
    let mut follow = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        let next = args.get(i + 1).map(String::as_str);
        let value = next.filter(|v| !v.starts_with('-'));
        let mut consumed = false;

        let action = match arg {
            "--start" => Some(Action::Start),
            "--stop" => Some(Action::Stop),
            "--restart" => Some(Action::Restart),
            "--status" => Some(Action::Status),
            "--logs" => {
                let mut lines = DEFAULT_LOG_LINES;
                if let Some(v) = value.filter(|v| v.chars().all(|c| c.is_ascii_digit())) {
                    lines = match v.parse::<u32>() {
                        Ok(n) if (1..=MAX_LOG_LINES).contains(&n) => n,
                        _ => return Err(ArgError::BadValue { flag: "--logs", value: v.into() }),
                    };
                    consumed = true;
                }
                Some(Action::Logs { lines, follow: false })
            }
            "--follow" => {
                follow = true;
                None
            }
            "--backup" => Some(Action::Backup),
            "--backups" => Some(Action::Backups),
            "--restore" => {
                consumed = value.is_some();
                Some(Action::Restore { name: value.map(String::from) })
            }
            "--check" => Some(Action::Check),
            "--update" => {
                let path = value.ok_or(ArgError::MissingValue("--update"))?;
                consumed = true;
                Some(Action::Update { bundle: PathBuf::from(path) })
            }
            "--boot" => {
                let v = value.ok_or(ArgError::MissingValue("--boot"))?;
                consumed = true;
                Some(Action::Boot(match v {
                    "on" => true,
                    "off" => false,
                    _ => return Err(ArgError::BadValue { flag: "--boot", value: v.into() }),
                }))
            }
            "--tailscale" => {
                let v = value.ok_or(ArgError::MissingValue("--tailscale"))?;
                consumed = true;
                Some(Action::Tailscale(match v {
                    "off" => TsMode::Off,
                    "private" => TsMode::Private,
                    "public" => TsMode::Public,
                    _ => return Err(ArgError::BadValue { flag: "--tailscale", value: v.into() }),
                }))
            }
            "--reset" => Some(Action::Reset),
            "--reset-password" => {
                let name = value.map(str::trim).filter(|v| !v.is_empty());
                let username = name.ok_or(ArgError::MissingValue("--reset-password"))?.to_string();
                consumed = true;
                Some(Action::ResetPassword { username })
            }
            "--control" => Some(Action::Control),
            "-V" | "--version" => Some(Action::Version),
            "-h" | "--help" => Some(Action::Help),
            "--install" => {
                let v = value.ok_or(ArgError::MissingValue("--install"))?;
                consumed = true;
                install = Some(
                    InstallKind::from_word(v)
                        .ok_or(ArgError::BadValue { flag: "--install", value: v.into() })?,
                );
                None
            }
            "-y" | "--yes" => {
                yes = true;
                None
            }
            other if ACTION_WORDS.contains(&other) => {
                return Err(ArgError::BareWord {
                    word: other.into(),
                    suggestion: format!("--{other}"),
                })
            }
            other => return Err(ArgError::Unknown(other.into())),
        };

        if let Some(action) = action {
            if let Some((first, _)) = &chosen {
                return Err(ArgError::TwoActions(first.clone(), arg.into()));
            }
            chosen = Some((arg.to_string(), action));
        }
        i += if consumed { 2 } else { 1 };
    }

    let action = match (chosen, follow) {
        (None, false) => Action::Help,
        (None, true) => Action::Logs { lines: DEFAULT_LOG_LINES, follow: true },
        (Some((_, Action::Logs { lines, .. })), true) => Action::Logs { lines, follow: true },
        (Some((first, _)), true) => return Err(ArgError::TwoActions(first, "--follow".into())),
        (Some((_, action)), false) => action,
    };
    Ok(Cli { action, install, yes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Cli, ArgError> {
        let args: Vec<String> = line.split_whitespace().map(String::from).collect();
        parse_args(&args)
    }

    fn action(line: &str) -> Action {
        parse(line).expect(line).action
    }

    #[test]
    fn parses_each_action() {
        assert_eq!(action("--start"), Action::Start);
        assert_eq!(action("--stop"), Action::Stop);
        assert_eq!(action("--restart"), Action::Restart);
        assert_eq!(action("--status"), Action::Status);
        assert_eq!(action("--logs"), Action::Logs { lines: 50, follow: false });
        assert_eq!(action("--logs 200"), Action::Logs { lines: 200, follow: false });
        assert_eq!(action("--logs 20 --follow"), Action::Logs { lines: 20, follow: true });
        assert_eq!(action("--follow"), Action::Logs { lines: 50, follow: true });
        assert_eq!(action("--backup"), Action::Backup);
        assert_eq!(action("--backups"), Action::Backups);
        assert_eq!(action("--restore"), Action::Restore { name: None });
        assert_eq!(
            action("--restore salo-20261218-030000.db.gz"),
            Action::Restore { name: Some("salo-20261218-030000.db.gz".into()) }
        );
        assert_eq!(action("--check"), Action::Check);
        assert_eq!(
            action("--update /tmp/b.tar.gz"),
            Action::Update { bundle: PathBuf::from("/tmp/b.tar.gz") }
        );
        assert_eq!(action("--boot on"), Action::Boot(true));
        assert_eq!(action("--boot off"), Action::Boot(false));
        assert_eq!(action("--tailscale off"), Action::Tailscale(TsMode::Off));
        assert_eq!(action("--tailscale private"), Action::Tailscale(TsMode::Private));
        assert_eq!(action("--tailscale public"), Action::Tailscale(TsMode::Public));
        assert_eq!(action("--reset"), Action::Reset);
        assert_eq!(
            action("--reset-password alice"),
            Action::ResetPassword { username: "alice".into() }
        );
        assert_eq!(action("--control"), Action::Control);
        assert_eq!(action("--version"), Action::Version);
        assert_eq!(action("-V"), Action::Version);
        assert_eq!(action("--help"), Action::Help);
        assert_eq!(action("-h"), Action::Help);
    }

    #[test]
    fn no_args_is_help() {
        assert_eq!(parse("").unwrap(), Cli { action: Action::Help, install: None, yes: false });
    }

    #[test]
    fn two_actions_is_an_error() {
        assert_eq!(
            parse("--start --stop"),
            Err(ArgError::TwoActions("--start".into(), "--stop".into()))
        );
        assert!(matches!(parse("--status --follow"), Err(ArgError::TwoActions(..))));
    }

    #[test]
    fn bare_word_suggests_flag() {
        assert_eq!(
            parse("start"),
            Err(ArgError::BareWord { word: "start".into(), suggestion: "--start".into() })
        );
        assert_eq!(parse("--nope"), Err(ArgError::Unknown("--nope".into())));
    }

    #[test]
    fn bad_values_are_errors() {
        assert_eq!(parse("--logs 0"), Err(ArgError::BadValue { flag: "--logs", value: "0".into() }));
        assert_eq!(
            parse("--logs 2001"),
            Err(ArgError::BadValue { flag: "--logs", value: "2001".into() })
        );
        assert_eq!(
            parse("--boot maybe"),
            Err(ArgError::BadValue { flag: "--boot", value: "maybe".into() })
        );
        assert_eq!(parse("--boot"), Err(ArgError::MissingValue("--boot")));
        assert_eq!(
            parse("--tailscale lan"),
            Err(ArgError::BadValue { flag: "--tailscale", value: "lan".into() })
        );
        assert_eq!(
            parse("--status --install docker"),
            Err(ArgError::BadValue { flag: "--install", value: "docker".into() })
        );
        assert_eq!(parse("--update"), Err(ArgError::MissingValue("--update")));
        assert_eq!(parse("--reset-password"), Err(ArgError::MissingValue("--reset-password")));
        assert_eq!(
            parse("--reset-password --yes"),
            Err(ArgError::MissingValue("--reset-password"))
        );
        assert_eq!(parse("--update --yes"), Err(ArgError::MissingValue("--update")));
    }

    #[test]
    fn install_and_yes_combine() {
        assert_eq!(
            parse("--reset --yes --install portable").unwrap(),
            Cli { action: Action::Reset, install: Some(InstallKind::Portable), yes: true }
        );
    }

    #[test]
    fn errors_read_plainly() {
        let msg = ArgError::BadValue { flag: "--boot", value: "maybe".into() }.to_string();
        assert!(msg.contains("on or off"), "{msg}");
        let msg = ArgError::BareWord { word: "start".into(), suggestion: "--start".into() }.to_string();
        assert!(msg.contains("--start"), "{msg}");
    }
}
