//! Runs the real `salo` program against a Portable install in a temp HOME, with a real
//! salo-server on a free 127.0.0.1 port and a temp database.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

fn server_bin() -> PathBuf {
    let path = std::env::var_os("SALO_SERVER_BIN").map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/salo-server")
    });
    assert!(path.is_file(), "build the server first: cargo build -p salo-server ({})", path.display());
    path
}

struct Cleanup {
    home: PathBuf,
    root: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Ok(pid) = fs::read_to_string(self.root.join("salo.pid")) {
            let _ = Command::new("kill").arg(pid.trim()).status();
        }
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn portable_install_round_trip() {
    let home = std::env::temp_dir().join(format!("salo-cli-it-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let root = home.join(".local/share/salo");
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::create_dir_all(root.join("data")).unwrap();
    let _cleanup = Cleanup { home: home.clone(), root: root.clone() };
    fs::copy(server_bin(), root.join("bin/salo-server")).unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    fs::write(
        root.join("salo.env"),
        format!(
            "SALO_HOST=127.0.0.1\nSALO_PORT={port}\nSALO_DB_PATH={}\nSALO_EXTERNAL_LOOKUPS=false\n",
            root.join("data/salo.db").display()
        ),
    )
    .unwrap();

    let salo = |args: &[&str]| -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_salo"))
            .args(["--install", "portable"])
            .args(args)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), text)
    };

    let (code, out) = salo(&["--start"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&format!("http://127.0.0.1:{port}")), "{out}");

    let (code, out) = salo(&["--status"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Portable install") && out.contains("running"), "{out}");

    let (code, out) = salo(&["--backup"]);
    assert_eq!(code, 0, "{out}");
    let backups = root.join("data/backups");
    let snaps: Vec<String> = fs::read_dir(&backups)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".db.gz"))
        .collect();
    assert_eq!(snaps.len(), 1, "{snaps:?}");

    let (code, out) = salo(&["--backups"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(&snaps[0]), "{out}");

    let (code, out) = salo(&["--restore", &snaps[0], "--yes"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Restored"), "{out}");
    let safety = fs::read_dir(&backups)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("pre-restore-"))
        .count();
    assert_eq!(safety, 1);

    let (code, out) = salo(&["--status"]);
    assert_eq!(code, 0, "after restore: {out}");

    let (code, out) = salo(&["--stop"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = salo(&["--status"]);
    assert_eq!(code, 3, "{out}");
}
