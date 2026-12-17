//! `salo` — run and look after a Salo server from the terminal.

use salo_control::cli::args::{parse_args, Action};
use salo_control::cli::help::help_text;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse_args(&args) {
        Err(err) => {
            eprintln!("salo: {err}\nTry: salo --help");
            2
        }
        Ok(cli) => match cli.action {
            Action::Help => {
                print!("{}", help_text());
                0
            }
            Action::Version => {
                println!("salo {}", env!("CARGO_PKG_VERSION"));
                0
            }
            _ => {
                eprintln!("salo: not built yet");
                1
            }
        },
    };
    std::process::exit(code);
}
