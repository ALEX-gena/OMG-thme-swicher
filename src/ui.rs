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

// The window reports clicks as "omg:<action>" lines on stderr and rereads
// moods.json, so it stays open while moods are tried one after another.
pub fn run(store: &Store) -> Result<(), String> {
    let dir = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("omg");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    fs::write(dir.join("main.qml"), QML).map_err(|e| e.to_string())?;
    write_list(store, &dir, "")?;

    let mut qml = Command::new("qml6");
    // without a terminal on stderr Qt would send the log to journald instead
    qml.arg(dir.join("main.qml"))
        .env("QML_XHR_ALLOW_FILE_READ", "1")
        .env("QT_FORCE_STDERR_LOGGING", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        qml.env("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop");
    }
    let mut child = qml.spawn().map_err(|e| format!("qml6: {e}"))?;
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
    Ok(())
}
