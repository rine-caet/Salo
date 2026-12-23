//! The `salo --help` guide.

pub fn help_text() -> String {
    GUIDE.to_string()
}

const GUIDE: &str = "\
salo - run and look after your Salo server

Usage: salo <option> [--install KIND] [--yes]

Everyday
  --start            Start the server and show where to reach it
  --stop             Stop the server
  --restart          Stop it, then start it again
  --status           Running? Version, addresses, last backup, disk space
  --logs [N]         Show the last N lines of the server log (default 50)
  --follow           Keep showing new log lines (Ctrl+C to stop)
  --control          A menu in the terminal with everything listed here

Backups
  --backup           Make a backup now
  --backups          List the backups
  --restore NAME     Put a backup back (a safety copy is made first)

Remote access
  --tailscale MODE   off      home network only
                     private  your own Tailscale devices (https)
                     public   anyone with the link (Tailscale Funnel)

Maintenance
  --check            Check the database for damage
  --update FILE      Install a new version from a bundle (.tar.gz),
                     keeping every account and entry
  --boot on|off      Start the server when the computer starts
  --reset            Factory reset: removes every account and entry
                     (a safety copy is made first)
  --reset-password NAME
                     Give an account a new temporary password, e.g. when the
                     admin has forgotten theirs. Members can ask the admin,
                     who resets it in the app.
  --version          Show the version
  --help             Show this guide

Options
  --install KIND     Which install to act on, when there is more than one:
                     dedicated, portable or user
  --yes              Don't ask before --restore, --reset or --reset-password
                     (for scripts)

Where things live
  Dedicated  data in /var/lib/salo, settings in /etc/salo/salo.env.
             Changes ask for your password (sudo).
  Portable   everything in ~/.local/share/salo (data/, salo.env, salo.log)
  User       the systemd user service salo-server; its unit file
             holds the settings

Connecting a phone
  Run salo --status and enter the \"Reach it at\" address in the Salo app.
  Away from home: salo --tailscale private, then install Tailscale on the
  phone and sign in to the same Tailscale account.

Examples
  salo --status
  salo --logs 200
  salo --restore salo-20261218-030000.db.gz
  sudo salo --status   (Dedicated: also shows settings and backups)

Exit codes
  0 done or running   1 something failed   2 wrong options   3 not running
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_mentions_every_flag() {
        let text = help_text();
        for flag in [
            "--start", "--stop", "--restart", "--status", "--logs", "--follow", "--backup",
            "--backups", "--restore", "--check", "--update", "--boot", "--tailscale", "--reset",
            "--reset-password", "--control", "--version", "--help", "--install", "--yes",
        ] {
            assert!(text.contains(flag), "guide is missing {flag}");
        }
    }

    #[test]
    fn help_says_where_data_lives() {
        let text = help_text();
        for place in ["/var/lib/salo", "~/.local/share/salo", "salo-server"] {
            assert!(text.contains(place), "guide is missing {place}");
        }
    }

    #[test]
    fn help_lists_exit_codes() {
        let text = help_text();
        assert!(text.contains("Exit codes"));
        assert!(text.contains("3 not running"));
    }

    #[test]
    fn help_fits_a_screenful() {
        let text = help_text();
        assert!(text.lines().count() <= 90, "{} lines", text.lines().count());
        for line in text.lines() {
            assert!(line.chars().count() <= 80, "too wide: {line}");
        }
    }
}
