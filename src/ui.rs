use crate::kde::hex;
use crate::store::Store;
use serde_json::json;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const QML: &str = include_str!("../ui/main.qml");

fn url(s: &str) -> String {
    if s.starts_with('/') { format!("file://{s}") } else { s.to_string() }
}

fn write_list(store: &Store, dir: &Path, message: &str) -> Result<(), String> {
    let cur = store.current();
    let items: Vec<_> = store
        .names()
        .into_iter()
        .filter_map(|name| {
            let m = store.load(&name).ok()?;
            let cfg = m.wallpaper.as_ref().map(|w| &w.config);
            let image = m.preview.clone().or_else(|| cfg?.get("Image").cloned()).map(|s| url(&s));
            let color = cfg.and_then(|c| c.get("Color")).map(|c| hex(c));
            Some(json!({
                "name": name,
                "image": image.unwrap_or_default(),
                "color": color.unwrap_or_default(),
                "active": m.changes(&cur).is_empty(),
            }))
        })
        .collect();
    let path = dir.join("moods.json");
    let doc = json!({ "moods": items, "message": message });
    fs::write(&path, serde_json::to_string(&doc).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", path.display()))
}

// A window that is already open, from the pid file.
fn open_window(pid_file: &Path) -> Option<String> {
    let pid = fs::read_to_string(pid_file).ok()?.trim().to_string();
    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    comm.starts_with("qml").then_some(pid)
}

// The window reports clicks as "omg:<action>" lines on stderr and rereads
// moods.json, so it stays open while moods are tried one after another.
// Starting it while it is open closes it, so one shortcut toggles it.
pub fn run(store: &Store) -> Result<(), String> {
    let dir = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("omg");
    let pid_file = dir.join("ui.pid");
    if let Some(pid) = open_window(&pid_file) {
        Command::new("kill").arg(&pid).status().map_err(|e| format!("kill: {e}"))?;
        return Ok(());
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    fs::write(dir.join("main.qml"), QML).map_err(|e| e.to_string())?;
    write_list(store, &dir, "")?;

    let mut child = Command::new("qml6")
        .arg(dir.join("main.qml"))
        .env("QML_XHR_ALLOW_FILE_READ", "1")
        // without a terminal on stderr Qt would send the log to journald instead
        .env("QT_FORCE_STDERR_LOGGING", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("qml6: {e}"))?;
    fs::write(&pid_file, child.id().to_string()).map_err(|e| format!("{}: {e}", pid_file.display()))?;
    let Some(err) = child.stderr.take() else {
        return Err("qml6: no stderr".into());
    };

    for line in BufReader::new(err).lines().map_while(Result::ok) {
        let Some(i) = line.find("omg:") else {
            eprintln!("{line}");
            continue;
        };
        let res = match line[i + 4..].split_once(':') {
            Some(("apply", name)) => store.load(name).and_then(|m| store.apply(&m)).map(|(_, note)| note),
            Some(("save", name)) => store.save(name).map(|_| None),
            None if &line[i + 4..] == "undo" => store.undo().map(|(_, note)| note),
            _ => continue,
        };
        let message = match res {
            Ok(note) => note.unwrap_or_default(),
            Err(e) => e,
        };
        if !message.is_empty() {
            eprintln!("omg: {message}");
        }
        write_list(store, &dir, &message)?;
    }
    child.wait().map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&pid_file);
    Ok(())
}
