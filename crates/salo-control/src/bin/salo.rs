//! `salo` — run and look after a Salo server from the terminal.

use salo_control::cli::{actions, menu};
use salo_control::cli::args::{parse_args, Action, Cli};
use salo_control::cli::help::help_text;
use salo_control::cli::install::{choose, find_installs, ChooseError, Probe};
use salo_control::cli::status::{gather, is_running, last_backup, render, status_exit_code};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse_args(&args) {
        Err(err) => {
            eprintln!("salo: {err}\nTry: salo --help");
            2
        }
        Ok(cli) => run(cli),
    };
    std::process::exit(code);
}

fn run(cli: Cli) -> i32 {
    match cli.action {
        Action::Help => {
            print!("{}", help_text());
            return 0;
        }
        Action::Version => {
            println!("salo {}", env!("CARGO_PKG_VERSION"));
            return 0;
        }
        _ => {}
    }

    let found = find_installs(&Probe::from_env());
    let idx = match choose(&found, cli.install, &is_running) {
        Ok(idx) => idx,
        Err(err) => {
            eprintln!("salo: {err}");
            return if matches!(err, ChooseError::Ambiguous(_)) { 2 } else { 1 };
        }
    };
    let install = &found[idx];

    match cli.action {
        Action::Status => {
            let snap = gather(install);
            let others: Vec<_> = found
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != idx)
                .map(|(_, other)| (other.kind, is_running(other)))
                .collect();
            print!("{}", render(install, &snap, &last_backup(install), &others));
            status_exit_code(&snap)
        }
        Action::Control => menu::run_menu(install, &found, cli.yes),
        _ => actions::run(install, &found, &cli),
    }
}
