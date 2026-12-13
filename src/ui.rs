use crate::kde::hex;
use crate::store::{Done, Store};
use serde_json::json;
use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const QML: &str = include_str!("../ui/main.qml");

fn local(image: &str) -> Option<&str> {
    image.strip_prefix("file://").or(image.starts_with('/').then_some(image))
}

// Small copy of the picture, keyed by path, size and mtime so an edited file
// gets a new one. The window writes it the first time it shows the picture.
fn thumb(cache: &Path, image: &str) -> Option<PathBuf> {
    let meta = fs::metadata(local(image)?).ok()?;
    let mut h = DefaultHasher::new();
    (image, meta.len(), meta.modified().ok()).hash(&mut h);
    Some(cache.join(format!("{:016x}.jpg", h.finish())))
}

fn write_list(store: &Store, dir: &Path, cache: &Path, message: &str) -> Result<Vec<PathBuf>, String> {
    let cur = store.current();
    let desks = store.desk_names();
    let mut thumbs = Vec::new();
    let items: Vec<_> = store
        .names()
        .into_iter()
        .filter_map(|name| {
            let m = store.load(&name).ok()?;
            let cfg = m.wallpaper.as_ref().map(|w| &w.config);
            let image = m.preview.clone().or_else(|| cfg?.get("Image").cloned()).unwrap_or_default();
            let image = if image.starts_with('/') { format!("file://{image}") } else { image };
            let th = thumb(cache, &image);
            thumbs.extend(th.clone());
            let ready = th.as_ref().is_some_and(|t| t.exists());
            Some(json!({
                "name": name,
                "image": image,
                "thumb": th.map(|t| t.to_string_lossy().into_owned()).unwrap_or_default(),
                "ready": ready,
                "color": cfg.and_then(|c| c.get("Color")).map(|c| hex(c)).unwrap_or_default(),
                "active": m.changes(&cur).is_empty(),
                "desk": desks.get(&name).map(|d| d.join(", ")).unwrap_or_default(),
            }))
        })
        .collect();
    let path = dir.join("moods.json");
    let doc = json!({ "moods": items, "message": message });
    fs::write(&path, serde_json::to_string(&doc).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(thumbs)
}

// Drops thumbnails of pictures no mood uses any more.
fn prune(cache: &Path, keep: &[PathBuf]) {
    for e in fs::read_dir(cache).into_iter().flatten().flatten() {
        if !keep.contains(&e.path()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

// A window that is already open, from the pid file.
fn open_window(pid_file: &Path) -> Option<String> {
    let pid = fs::read_to_string(pid_file).ok()?.trim().to_string();
    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    comm.starts_with("qml").then_some(pid)
}

fn note((_, note): Done) -> Option<String> {
    note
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
    let cache = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".cache"))
        .join("omg/thumbs");
    for d in [&dir, &cache] {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(dir.join("main.qml"), QML).map_err(|e| e.to_string())?;
    let keep = write_list(store, &dir, &cache, "")?;
    prune(&cache, &keep);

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
        let msg = &line[i + 4..];
        let (action, arg) = msg.split_once(':').unwrap_or((msg, ""));
        let res = match action {
            "apply" => store.apply_named(arg).map(note),
            "save" => store.save(arg).map(|_| None),
            "undo" => store.undo().map(note),
            // the window is already gone, so a failure goes to a notification
            "new" => store.new_desktop().map(|_| None).inspect_err(|e| {
                let _ = Command::new("notify-send").args(["OMG Theme Switcher", e]).status();
            }),
            "delete" => store.delete(arg),
            "rename" => match arg.split_once('\t') {
                Some((old, new)) => store.rename(old, new),
                None => continue,
            },
            _ => continue,
        };
        let message = match res {
            Ok(note) => note.unwrap_or_default(),
            Err(e) => e,
        };
        if !message.is_empty() {
            eprintln!("omg: {message}");
        }
        write_list(store, &dir, &cache, &message)?;
    }
    child.wait().map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&pid_file);
    Ok(())
}
