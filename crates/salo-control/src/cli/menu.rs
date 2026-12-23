//! `salo --control`: a menu in the terminal with every action.

use super::actions::{self, available, list_backups, print_backups};
use super::args::{Action, Cli, InstallKind, TsMode, DEFAULT_LOG_LINES};
use super::install::Install;
use super::status::{gather, is_running, last_backup, render};
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

/// The menu items for this kind of install, in order; items the install can't do are left
/// out. Actions that need a value carry a placeholder the menu asks about.
pub fn entries(kind: InstallKind) -> Vec<(&'static str, Action)> {
    [
        ("Start", Action::Start),
        ("Stop", Action::Stop),
        ("Restart", Action::Restart),
        ("Show logs", Action::Logs { lines: DEFAULT_LOG_LINES, follow: false }),
        ("Make a backup", Action::Backup),
        ("Restore a backup", Action::Restore { name: None }),
        ("Check the database", Action::Check),
        ("Reset a password", Action::ResetPassword { username: String::new() }),
        ("Start on boot", Action::Boot(true)),
        ("Tailscale access", Action::Tailscale(TsMode::Off)),
        ("Update from a bundle", Action::Update { bundle: PathBuf::new() }),
        ("Factory reset", Action::Reset),
    ]
    .into_iter()
    .filter(|(_, action)| available(kind, action).is_ok())
    .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Item(usize),
    Refresh,
    Quit,
    Invalid,
}

/// Reads the person's answer: a number 1..=n (returned 0-based), Enter, or q.
pub fn parse_choice(input: &str, n: usize) -> Choice {
    let input = input.trim();
    if input.is_empty() {
        return Choice::Refresh;
    }
    if input.eq_ignore_ascii_case("q") {
        return Choice::Quit;
    }
    match input.parse::<usize>() {
        Ok(k) if (1..=n).contains(&k) => Choice::Item(k - 1),
        _ => Choice::Invalid,
    }
}

/// Asks a question; `None` when the input has ended.
fn prompt(question: &str) -> Option<String> {
    print!("{question}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_string()),
    }
}

/// Fills in the value an item needs; `None` to go back to the menu.
fn complete(i: &Install, action: &Action) -> Option<Action> {
    match action {
        Action::Restore { .. } => {
            let mut list = list_backups(i).ok()?;
            if list.is_empty() {
                print_backups(&list);
                return None;
            }
            list.sort_by_key(|b| std::cmp::Reverse(b.mtime_epoch));
            for (n, b) in list.iter().enumerate() {
                println!("  {:>2}  {}", n + 1, b.name);
            }
            let answer = prompt(&format!("Which backup (1–{}, Enter to go back)? ", list.len()))?;
            match parse_choice(&answer, list.len()) {
                Choice::Item(k) => Some(Action::Restore { name: Some(list[k].name.clone()) }),
                _ => None,
            }
        }
        Action::Boot(_) => match prompt("Start on boot: on or off? ")?.as_str() {
            "on" => Some(Action::Boot(true)),
            "off" => Some(Action::Boot(false)),
            _ => None,
        },
        Action::Tailscale(_) => {
            println!("  off      home network only");
            println!("  private  your own Tailscale devices");
            println!("  public   anyone with the link (Tailscale Funnel)");
            match prompt("Which one? ")?.as_str() {
                "off" => Some(Action::Tailscale(TsMode::Off)),
                "private" => Some(Action::Tailscale(TsMode::Private)),
                "public" => Some(Action::Tailscale(TsMode::Public)),
                _ => None,
            }
        }
        Action::Update { .. } => {
            let path = prompt("Path to the bundle (.tar.gz), Enter to go back: ")?;
            (!path.is_empty()).then(|| Action::Update { bundle: PathBuf::from(path) })
        }
        Action::ResetPassword { .. } => {
            let username = prompt("Username, Enter to go back: ")?;
            (!username.is_empty()).then_some(Action::ResetPassword { username })
        }
        other => Some(other.clone()),
    }
}

pub fn run_menu(i: &Install, found: &[Install], yes: bool) -> i32 {
    if !io::stdin().is_terminal() {
        eprintln!("salo: salo --control needs a terminal. Use the other options in scripts.");
        return 1;
    }
    let items = entries(i.kind);
    loop {
        if io::stdout().is_terminal() {
            print!("\x1b[2J\x1b[H");
        }
        let others: Vec<_> =
            found.iter().filter(|f| *f != i).map(|o| (o.kind, is_running(o))).collect();
        print!("{}", render(i, &gather(i), &last_backup(i), &others));
        println!();
        for (n, (label, _)) in items.iter().enumerate() {
            println!("  {:>2}  {label}", n + 1);
        }
        println!();
        let Some(answer) =
            prompt(&format!("Choose 1–{}, Enter to refresh, q to quit: ", items.len()))
        else {
            println!();
            return 0;
        };
        match parse_choice(&answer, items.len()) {
            Choice::Quit => return 0,
            Choice::Refresh | Choice::Invalid => continue,
            Choice::Item(k) => {
                println!();
                if let Some(action) = complete(i, &items[k].1) {
                    let cli = Cli { action, install: Some(i.kind), yes };
                    actions::run(i, found, &cli);
                }
                if prompt("\nPress Enter to go back to the menu.").is_none() {
                    return 0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(kind: InstallKind) -> Vec<&'static str> {
        entries(kind).into_iter().map(|(label, _)| label).collect()
    }

    #[test]
    fn dedicated_menu_has_everything_in_order() {
        assert_eq!(
            labels(InstallKind::Dedicated),
            vec![
                "Start",
                "Stop",
                "Restart",
                "Show logs",
                "Make a backup",
                "Restore a backup",
                "Check the database",
                "Reset a password",
                "Start on boot",
                "Tailscale access",
                "Update from a bundle",
                "Factory reset",
            ]
        );
    }

    #[test]
    fn portable_menu_has_no_boot() {
        assert!(!labels(InstallKind::Portable).contains(&"Start on boot"));
        assert!(labels(InstallKind::Portable).contains(&"Update from a bundle"));
    }

    #[test]
    fn user_menu_has_no_update() {
        assert!(!labels(InstallKind::User).contains(&"Update from a bundle"));
        assert!(labels(InstallKind::User).contains(&"Start on boot"));
    }

    #[test]
    fn parse_choice_cases() {
        assert_eq!(parse_choice("1\n", 11), Choice::Item(0));
        assert_eq!(parse_choice(" 11 ", 11), Choice::Item(10));
        assert_eq!(parse_choice("12", 11), Choice::Invalid);
        assert_eq!(parse_choice("0", 11), Choice::Invalid);
        assert_eq!(parse_choice("start", 11), Choice::Invalid);
        assert_eq!(parse_choice("\n", 11), Choice::Refresh);
        assert_eq!(parse_choice("q", 11), Choice::Quit);
        assert_eq!(parse_choice("Q\n", 11), Choice::Quit);
    }
}
