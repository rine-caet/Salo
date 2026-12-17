//! Runs the real `salo` program against a Portable install in a temp HOME, with a real
//! salo-server on a free 127.0.0.1 port and a temp database.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::io::{Read, Write};
use std::process::Command;

fn server_bin() -> PathBuf {
    let path = std::env::var_os("SALO_SERVER_BIN").map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/salo-server")
    });
    assert!(path.is_file(), "build the server first: cargo build -p salo-server ({})", path.display());
    path
}

/// A Portable install under a temp HOME, on a free port; removed (and its server stopped)
/// when dropped.
struct Fixture {
    home: PathBuf,
    root: PathBuf,
    port: u16,
}

impl Fixture {
    fn new(tag: &str) -> Fixture {
        let home = std::env::temp_dir().join(format!("salo-cli-it-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let root = home.join(".local/share/salo");
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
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
        Fixture { home, root, port }
    }

    fn salo(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_salo"))
            .args(["--install", "portable"])
            .args(args)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), text)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Ok(pid) = fs::read_to_string(self.root.join("salo.pid")) {
            let _ = Command::new("kill").arg(pid.trim()).status();
        }
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn start_refuses_when_something_else_answers_on_the_port() {
    let fx = Fixture::new("busy");
    let listener = TcpListener::bind(("127.0.0.1", fx.port)).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let body = r#"{"status":"ok","has_users":true}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let (code, out) = fx.salo(&["--start"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(&format!("already answering on port {}", fx.port)), "{out}");
    assert!(!fx.root.join("salo.pid").exists(), "must not start a second server");
}

#[test]
fn portable_install_round_trip() {
    let fx = Fixture::new("roundtrip");
    let (root, port) = (fx.root.clone(), fx.port);
    let salo = |args: &[&str]| fx.salo(args);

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
