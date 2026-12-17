//! Backups, restore and factory reset for installs whose data belongs to the person
//! (Portable and user service). Same names and layout as salo-admin uses for Dedicated,
//! so one listing and one restore work everywhere.

use chrono::Local;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const NEED_TOOLS: &str = "install sqlite3 and gzip first (Ubuntu: sudo apt install sqlite3 gzip).";
const SUFFIXES: [&str; 3] = ["", "-wal", "-shm"];

fn stamp() -> String {
    Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn tool_missing(err: &std::io::Error) -> String {
    if err.kind() == ErrorKind::NotFound {
        NEED_TOOLS.to_string()
    } else {
        err.to_string()
    }
}

fn tools_present() -> Result<(), String> {
    for tool in ["sqlite3", "gzip"] {
        Command::new(tool)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| tool_missing(&e))?;
    }
    Ok(())
}

pub fn integrity_ok(db: &Path) -> Result<(), String> {
    let out = Command::new("sqlite3")
        .args(["-init", "/dev/null"])
        .arg(db)
        .arg("PRAGMA integrity_check;")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| tool_missing(&e))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && text == "ok" {
        return Ok(());
    }
    let why = text
        .lines()
        .chain(String::from_utf8_lossy(&out.stderr).lines())
        .find(|l| !l.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "sqlite3 couldn't read it".into());
    Err(why)
}

pub fn snapshot_backup(db: &Path, dir: &Path) -> Result<PathBuf, String> {
    if !db.is_file() {
        return Err(format!("there's no database at {} yet.", db.display()));
    }
    fs::create_dir_all(dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    let copy = dir.join(format!("salo-{}.db", stamp()));
    let copy_text = copy.to_string_lossy();
    if copy_text.contains('\'') {
        return Err("the backup folder's path contains a quote mark; please move it.".into());
    }
    let cleanup = || {
        for s in SUFFIXES.iter().chain(&["-journal"]) {
            let _ = fs::remove_file(with_suffix(&copy, s));
        }
    };
    let out = Command::new("sqlite3")
        .args(["-init", "/dev/null"])
        .arg(db)
        .arg(format!(".backup '{copy_text}'"))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| tool_missing(&e))?;
    if !out.status.success() {
        cleanup();
        return Err(format!(
            "sqlite3 couldn't copy the database: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    if let Err(why) = integrity_ok(&copy) {
        cleanup();
        return Err(format!("the backup copy failed its check ({why}); no backup was written."));
    }
    let zipped = Command::new("gzip").arg("-f").arg(&copy).status().map_err(|e| tool_missing(&e))?;
    if !zipped.success() {
        cleanup();
        return Err("gzip couldn't compress the backup; no backup was written.".into());
    }
    Ok(with_suffix(&copy, ".gz"))
}

fn copy_checked(from: &Path, to: &Path) -> Result<(), String> {
    let copied = fs::copy(from, to).map_err(|e| format!("couldn't copy {}: {e}", from.display()))?;
    let expected = fs::metadata(from).map(|m| m.len()).unwrap_or(copied);
    if copied != expected {
        return Err(format!("the copy of {} came out short (is the disk full?)", from.display()));
    }
    Ok(())
}

pub fn safety_backup(db: &Path, dir: &Path, reason: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    let base = format!("pre-{reason}-{}", stamp());
    let mut target = dir.join(&base);
    let mut n = 2;
    while target.exists() {
        target = dir.join(format!("{base}-{n}"));
        n += 1;
    }
    fs::create_dir(&target).map_err(|e| format!("couldn't make {}: {e}", target.display()))?;
    let result = (|| {
        for s in SUFFIXES {
            let from = with_suffix(db, s);
            if from.is_file() {
                copy_checked(&from, &target.join(format!("salo.db{s}")))?;
            }
        }
        let jwt = db.parent().unwrap_or(Path::new(".")).join(".jwt_secret");
        if jwt.is_file() {
            copy_checked(&jwt, &target.join(".jwt_secret"))?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(target),
        Err(err) => {
            let _ = fs::remove_dir_all(&target);
            Err(err)
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn remove_if_there(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(format!("couldn't remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Unpacks or copies the backup into `staging` and checks it; returns the staged db.
fn stage(target: &Path, staging: &Path) -> Result<PathBuf, String> {
    let staged = staging.join("salo.db");
    if target.is_dir() {
        for s in SUFFIXES {
            let from = target.join(format!("salo.db{s}"));
            if from.is_file() {
                copy_checked(&from, &with_suffix(&staged, s))?;
            }
        }
    } else {
        let out = File::create(&staged).map_err(|e| format!("couldn't stage the backup: {e}"))?;
        let status = Command::new("gzip")
            .arg("-dc")
            .arg(target)
            .stdout(out)
            .stderr(Stdio::null())
            .status()
            .map_err(|e| tool_missing(&e))?;
        if !status.success() {
            return Err("it couldn't be unpacked".into());
        }
    }
    integrity_ok(&staged).map_err(|why| format!("it didn't pass its check ({why})"))?;
    Ok(staged)
}

pub fn restore(
    db: &Path,
    dir: &Path,
    name: &str,
    stop: &mut dyn FnMut() -> Result<(), String>,
    start: &mut dyn FnMut() -> Result<(), String>,
) -> Result<String, String> {
    if !valid_name(name) {
        return Err(format!("'{name}' isn't a backup name. See them with: salo --backups"));
    }
    let target = dir.join(name);
    match fs::symlink_metadata(&target) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!("{name} is a link, not a backup; nothing was changed."))
        }
        Ok(meta) if meta.is_dir() && !target.join("salo.db").is_file() => {
            return Err(format!("{name} has no salo.db inside; nothing was changed."))
        }
        Ok(meta) if meta.is_file() && !name.ends_with(".db.gz") => {
            return Err(format!("{name} isn't a backup Salo can restore; nothing was changed."))
        }
        Ok(_) => {}
        Err(_) => return Err(format!("there's no backup called {name}. See them with: salo --backups")),
    }
    tools_present()?;
    stop().map_err(|e| format!("couldn't stop the server ({e}); nothing was changed."))?;

    let data_dir = db.parent().unwrap_or(Path::new(".")).to_path_buf();
    let staging = data_dir.join(format!(".salo-restore-{}-{}", stamp(), std::process::id()));
    let mut safety: Option<PathBuf> = None;
    let mut replaced = false;
    let result = (|| -> Result<(), String> {
        safety = Some(
            safety_backup(db, dir, "restore")
                .map_err(|e| format!("couldn't make a safety copy first ({e})."))?,
        );
        fs::create_dir_all(&staging).map_err(|e| format!("couldn't stage the backup: {e}"))?;
        let staged =
            stage(&target, &staging).map_err(|why| format!("the backup {name} can't be used: {why}."))?;

        // Move the live -wal/-shm aside rather than deleting them, so a failure below can
        // put them back: the -wal may hold changes not yet in the main file.
        let aside = staging.join("live");
        fs::create_dir_all(&aside).map_err(|e| format!("couldn't stage the backup: {e}"))?;
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        let put_back = |moved: &[(PathBuf, PathBuf)]| {
            for (from, to) in moved {
                let _ = fs::rename(from, to);
            }
        };
        for s in ["-wal", "-shm"] {
            let live = with_suffix(db, s);
            if live.exists() {
                let to = aside.join(format!("salo.db{s}"));
                if let Err(e) = fs::rename(&live, &to) {
                    put_back(&moved);
                    return Err(format!("couldn't move {} aside: {e}.", live.display()));
                }
                moved.push((to, live));
            }
        }
        if let Err(e) = fs::rename(&staged, db) {
            put_back(&moved);
            return Err(format!("couldn't put the backup in place: {e}."));
        }
        replaced = true;

        for s in ["-wal", "-shm"] {
            let leftover = with_suffix(&staged, s);
            if leftover.is_file() {
                fs::rename(&leftover, with_suffix(db, s))
                    .map_err(|e| format!("couldn't put the backup's {s} file in place: {e}."))?;
            }
        }
        let jwt = target.join(".jwt_secret");
        if target.is_dir() && jwt.is_file() {
            copy_checked(&jwt, &data_dir.join(".jwt_secret"))?;
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&staging);
    let started = start();

    let kept = safety
        .as_ref()
        .map(|p| format!(" The data from before is kept in {}.", p.display()))
        .unwrap_or_default();
    let start_note = match &started {
        Ok(()) => String::new(),
        Err(e) => format!(" The server didn't start again ({e}); start it with salo --start."),
    };
    match result {
        Ok(()) if started.is_ok() => Ok(format!("Restored {name}.{kept}")),
        Ok(()) => Err(format!("restored {name}.{start_note}{kept}")),
        Err(e) if !replaced => Err(format!("{e} The current data is unchanged.{kept}{start_note}")),
        Err(e) => Err(format!(
            "{e} The backup was put in place, but this step after it failed.{kept}{start_note}"
        )),
    }
}

pub fn reset(
    db: &Path,
    dir: &Path,
    stop: &mut dyn FnMut() -> Result<(), String>,
    start: &mut dyn FnMut() -> Result<(), String>,
) -> Result<String, String> {
    stop().map_err(|e| format!("couldn't stop the server ({e}); nothing was deleted."))?;
    let data_dir = db.parent().unwrap_or(Path::new(".")).to_path_buf();
    let safety = if db.exists() {
        match safety_backup(db, dir, "reset") {
            Ok(path) => Some(path),
            Err(e) => {
                let _ = start();
                return Err(format!("couldn't make a safety copy first ({e}); nothing was deleted."));
            }
        }
    } else {
        None
    };
    let mut removed = Ok(());
    for path in SUFFIXES.iter().map(|s| with_suffix(db, s)).chain([data_dir.join(".jwt_secret")]) {
        if let Err(e) = remove_if_there(&path) {
            removed = Err(e);
        }
    }
    let started = start();
    let kept = safety
        .map(|p| format!(" The old data is kept in {}.", p.display()))
        .unwrap_or_default();
    removed?;
    started.map_err(|e| format!("reset done, but the server didn't start: {e}.{kept}"))?;
    Ok(format!("Factory reset done: there are no accounts now.{kept}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::testutil::temp_dir;
    use std::cell::Cell;
    use std::fs;
    use std::process::Command;

    fn sql(db: &Path, statement: &str) -> String {
        let out = Command::new("sqlite3").arg(db).arg(statement).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A data dir with salo.db holding t(v)=1 and a .jwt_secret.
    fn setup(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = temp_dir(tag);
        let db = base.join("salo.db");
        sql(&db, "CREATE TABLE t(v); INSERT INTO t VALUES(1);");
        fs::write(base.join(".jwt_secret"), "secret-1").unwrap();
        let dir = base.join("backups");
        (base, db, dir)
    }

    fn names(dir: &Path, prefix: &str) -> Vec<String> {
        let mut list: Vec<String> = fs::read_dir(dir)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        list.retain(|n| n.starts_with(prefix));
        list.sort();
        list
    }

    #[test]
    fn snapshot_backup_writes_checked_gz() {
        let (base, db, dir) = setup("snap");
        let path = snapshot_backup(&db, &dir).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("salo-") && name.ends_with(".db.gz"), "{name}");
        assert_eq!(names(&dir, "salo-"), vec![name]);
        assert!(snapshot_backup(&base.join("missing.db"), &dir).is_err());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restore_round_trip() {
        let (base, db, dir) = setup("roundtrip");
        let snap = snapshot_backup(&db, &dir).unwrap();
        sql(&db, "UPDATE t SET v = 2;");
        let (stops, starts) = (Cell::new(0), Cell::new(0));
        let name = snap.file_name().unwrap().to_string_lossy().into_owned();
        let msg = restore(
            &db,
            &dir,
            &name,
            &mut || {
                stops.set(stops.get() + 1);
                Ok(())
            },
            &mut || {
                starts.set(starts.get() + 1);
                Ok(())
            },
        )
        .unwrap();
        assert!(msg.contains(&name), "{msg}");
        assert_eq!(sql(&db, "SELECT v FROM t;"), "1");
        assert_eq!((stops.get(), starts.get()), (1, 1));
        let safety = names(&dir, "pre-restore-");
        assert_eq!(safety.len(), 1);
        assert_eq!(sql(&dir.join(&safety[0]).join("salo.db"), "SELECT v FROM t;"), "2");
        assert!(dir.join(&safety[0]).join(".jwt_secret").is_file());
        assert!(names(&base, ".salo-restore").is_empty(), "staging left behind");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restore_from_a_safety_copy() {
        let (base, db, dir) = setup("fromsafety");
        let safety = safety_backup(&db, &dir, "test").unwrap();
        sql(&db, "UPDATE t SET v = 2;");
        fs::write(base.join(".jwt_secret"), "secret-2").unwrap();
        let name = safety.file_name().unwrap().to_string_lossy().into_owned();
        restore(&db, &dir, &name, &mut || Ok(()), &mut || Ok(())).unwrap();
        assert_eq!(sql(&db, "SELECT v FROM t;"), "1");
        assert_eq!(fs::read_to_string(base.join(".jwt_secret")).unwrap(), "secret-1");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restore_of_bad_backup_leaves_data_and_restarts() {
        let (base, db, dir) = setup("badbackup");
        sql(&db, "UPDATE t SET v = 2;");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("salo-20260101-000000.db.gz"), "not a backup").unwrap();
        let starts = Cell::new(0);
        let err = restore(&db, &dir, "salo-20260101-000000.db.gz", &mut || Ok(()), &mut || {
            starts.set(starts.get() + 1);
            Ok(())
        })
        .unwrap_err();
        assert!(err.contains("unchanged"), "{err}");
        assert!(err.contains("pre-restore-"), "should name the safety copy: {err}");
        assert_eq!(sql(&db, "SELECT v FROM t;"), "2");
        assert_eq!(starts.get(), 1);
        assert!(names(&base, ".salo-restore").is_empty(), "staging left behind");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restore_says_when_the_server_did_not_start_again() {
        let (base, db, dir) = setup("nostart");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("salo-20260101-000000.db.gz"), "not a backup").unwrap();
        let err = restore(&db, &dir, "salo-20260101-000000.db.gz", &mut || Ok(()), &mut || {
            Err("port busy".to_string())
        })
        .unwrap_err();
        assert!(err.contains("port busy") && err.contains("salo --start"), "{err}");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restore_rejects_bad_names_without_stopping() {
        let (base, db, dir) = setup("badnames");
        fs::create_dir_all(&dir).unwrap();
        for name in ["../x", ".", "..", "", "salo-missing.db.gz"] {
            let stops = Cell::new(0);
            let result = restore(&db, &dir, name, &mut || {
                stops.set(stops.get() + 1);
                Ok(())
            }, &mut || Ok(()));
            assert!(result.is_err(), "{name}");
            assert_eq!(stops.get(), 0, "{name}");
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reset_keeps_a_safety_copy() {
        let (base, db, dir) = setup("reset");
        let starts = Cell::new(0);
        let msg = reset(&db, &dir, &mut || Ok(()), &mut || {
            starts.set(starts.get() + 1);
            Ok(())
        })
        .unwrap();
        assert!(!db.exists() && !base.join(".jwt_secret").exists());
        let safety = names(&dir, "pre-reset-");
        assert_eq!(safety.len(), 1);
        assert!(msg.contains(&safety[0]), "{msg}");
        assert_eq!(sql(&dir.join(&safety[0]).join("salo.db"), "SELECT v FROM t;"), "1");
        assert_eq!(starts.get(), 1);
        fs::remove_dir_all(base).unwrap();
    }
}
