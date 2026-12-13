use crate::mood::{Kde, Mood, Wallpaper};
use crate::{kde, sched};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// What plasmashell keeps the panels, widgets and desktop containments in.
const LAYOUT_FILES: &[&str] = &["plasma-org.kde.plasma.desktop-appletsrc", "plasmashellrc"];

pub struct Store {
    pub config: PathBuf,
    moods: PathBuf,
    layouts: PathBuf,
    state: PathBuf,
}

#[derive(Deserialize, Default)]
pub struct Schedule {
    #[serde(default)]
    pub times: BTreeMap<String, String>,
}

pub type Done = (usize, Option<String>);

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}

fn io<T>(path: &Path, r: std::io::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("{}: {e}", path.display()))
}

// Readers never see a half written file.
fn put(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        io(dir, fs::create_dir_all(dir))?;
    }
    let tmp = path.with_extension("tmp");
    io(&tmp, fs::write(&tmp, text))?;
    io(path, fs::rename(&tmp, path))
}

fn read_state(path: &Path) -> String {
    fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn systemctl(action: &str) -> Result<(), String> {
    let ok = Command::new("systemctl")
        .args(["--user", action, "plasma-plasmashell.service"])
        .status()
        .map_err(|e| format!("systemctl: {e}"))?
        .success();
    if ok { Ok(()) } else { Err(format!("systemctl --user {action} plasma-plasmashell failed")) }
}

fn shell_on_bus() -> bool {
    Command::new("gdbus")
        .args(["call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus"])
        .args(["--method", "org.freedesktop.DBus.NameHasOwner", "org.kde.plasmashell"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("true"))
}

// The unit allows three starts a minute; a few layout switches in a row would
// hit that and leave the desktop empty, so the counter is cleared first.
fn start_shell() -> Result<(), String> {
    let _ = systemctl("reset-failed");
    let res = systemctl("start").or_else(|_| {
        thread::sleep(Duration::from_secs(1));
        let _ = systemctl("reset-failed");
        systemctl("start")
    });
    if let Err(e) = &res {
        let _ = Command::new("notify-send")
            .args(["-u", "critical", "OMG Theme Switcher", &format!("{e}\nrun: systemctl --user start plasma-plasmashell")])
            .status();
    }
    res
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric())
}

// A layout dir with this file and nothing else means KDE's default layout.
const FRESH: &str = "fresh";

// plasmashell takes a moment to bring its desktops up again
fn wait_for_shell() {
    for _ in 0..100 {
        let up = Command::new("qdbus6")
            .args(["org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell.evaluateScript", "print(desktops().length)"])
            .output()
            .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().is_ok_and(|n| n > 0));
        if up {
            return;
        }
        thread::sleep(Duration::from_millis(150));
    }
}

impl Store {
    pub fn new() -> Store {
        let config = xdg("XDG_CONFIG_HOME", ".config");
        Store {
            moods: config.join("omg/moods"),
            layouts: config.join("omg/layouts"),
            state: xdg("XDG_STATE_HOME", ".local/state").join("omg"),
            config,
        }
    }

    fn st(&self, name: &str) -> PathBuf {
        self.state.join(name)
    }

    // Everything that changes moods or the screen takes this, so the timer
    // and the picker never run at the same time.
    fn lock(&self) -> Result<File, String> {
        io(&self.state, fs::create_dir_all(&self.state))?;
        let path = self.st("lock");
        let f = io(&path, File::create(&path))?;
        io(&path, f.lock())?;
        Ok(f)
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        if name.trim().is_empty() || name.starts_with('.') || name.contains(['/', '\t', '\n']) {
            return Err(format!("bad mood name: {name:?}"));
        }
        Ok(self.moods.join(format!("{name}.toml")))
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.moods)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".toml").map(String::from))
            .collect();
        names.sort();
        names
    }

    pub fn load(&self, name: &str) -> Result<Mood, String> {
        read(&self.path(name)?)
    }

    fn store(&self, name: &str, mut m: Mood) -> Result<(), String> {
        let path = self.path(name)?;
        let old = read(&path).ok();
        // a hand-picked preview survives saving over the mood
        m.preview = old.as_ref().and_then(|o| o.preview.clone());
        if old.as_ref() == Some(&m) {
            return Ok(());
        }
        write(&path, &m)
    }

    // What is on screen, with the layout in use if omg knows it.
    pub fn current(&self) -> Mood {
        let mut m = kde::capture(&self.config);
        m.layout = Some(read_state(&self.st("layout"))).filter(|l| !l.is_empty());
        m
    }

    // A saved mood keeps the layout too. With none known yet, the files on
    // disk become a new one.
    pub fn save(&self, name: &str) -> Result<(), String> {
        let _l = self.lock()?;
        let m = self.current_with_layout()?;
        self.store(name, m)
    }

    fn current_with_layout(&self) -> Result<Mood, String> {
        self.ensure_layout()?;
        Ok(self.current())
    }

    // Gives the layout on disk a key when omg does not know it yet, so it is
    // always kept somewhere before anything replaces it.
    fn ensure_layout(&self) -> Result<String, String> {
        let active = read_state(&self.st("layout"));
        if valid_key(&active) && self.layouts.join(&active).is_dir() {
            return Ok(active);
        }
        let key = new_key();
        self.copy_layout(&self.config, &self.layouts.join(&key))?;
        put(&self.st("layout"), &key)?;
        if self.base().is_none() {
            put(&self.st("base"), &key)?;
        }
        Ok(key)
    }

    pub fn base(&self) -> Option<String> {
        let key = read_state(&self.st("base"));
        (valid_key(&key) && self.layouts.join(&key).is_dir()).then_some(key)
    }

    // Moods saved before omg kept layouts have none. They were made on the
    // layout omg first saw, so they get that one back rather than whatever
    // is up now, which may be a fresh start.
    fn base_layout(&self) -> Result<Option<String>, String> {
        if let Some(key) = self.base() {
            return Ok(Some(key));
        }
        let active = self.ensure_layout()?;
        if self.layouts.join(&active).join(FRESH).exists() {
            return Ok(None);
        }
        put(&self.st("base"), &active)?;
        Ok(Some(active))
    }

    fn scheduled_note(&self, name: &str) -> Option<String> {
        self.schedule()
            .times
            .values()
            .any(|m| m == name)
            .then(|| format!("schedule.toml still names {name}"))
    }

    pub fn delete(&self, name: &str) -> Result<Option<String>, String> {
        let _l = self.lock()?;
        let path = self.path(name)?;
        // the saved layout stays: undo may still need it, and it is small
        io(&path, fs::remove_file(&path))?;
        Ok(self.scheduled_note(name))
    }

    pub fn rename(&self, old: &str, new: &str) -> Result<Option<String>, String> {
        let _l = self.lock()?;
        let new = new.trim();
        let (from, to) = (self.path(old)?, self.path(new)?);
        if to.exists() {
            return Err(format!("{new} already exists"));
        }
        io(&from, fs::rename(&from, &to))?;
        Ok(self.scheduled_note(old))
    }

    pub fn schedule(&self) -> Schedule {
        let path = self.config.join("omg/schedule.toml");
        fs::read_to_string(path).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }

    fn matching(&self, look: &Mood) -> Option<String> {
        self.names().into_iter().find(|n| self.load(n).is_ok_and(|m| m.same_look(look)))
    }

    fn unique(&self, base: &str) -> String {
        let names = self.names();
        (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| !names.contains(n)).unwrap_or_default()
    }

    fn copy_layout(&self, from: &Path, to: &Path) -> Result<(), String> {
        io(to, fs::create_dir_all(to))?;
        for f in LAYOUT_FILES {
            let src = from.join(f);
            if src.exists() {
                let tmp = to.join(format!("{f}.tmp"));
                io(&tmp, fs::copy(&src, &tmp))?;
                io(&tmp, fs::rename(&tmp, to.join(f)))?;
            }
        }
        let _ = fs::remove_file(to.join(FRESH));
        Ok(())
    }

    // Puts a saved layout in place of the one in ~/.config, file by file
    // through a temporary name; a fresh one removes the files instead.
    fn place_layout(&self, saved: &Path) -> Result<(), String> {
        let fresh = saved.join(FRESH).exists();
        for f in LAYOUT_FILES {
            let dst = self.config.join(f);
            if !fresh && saved.join(f).exists() {
                let tmp = self.config.join(format!("{f}.omg"));
                io(&tmp, fs::copy(saved.join(f), &tmp))?;
                io(&dst, fs::rename(&tmp, &dst))?;
            } else if dst.exists() {
                io(&dst, fs::remove_file(&dst))?;
            }
        }
        Ok(())
    }

    // Swaps the panel and widget layout. plasmashell is stopped first so it
    // writes out the layout in use, which is kept under its key; then the
    // wanted one is put in place. If that goes wrong half way the old one is
    // put back, and plasmashell is started again in any case.
    fn switch_layout(&self, key: &str) -> Result<(), String> {
        let saved = self.layouts.join(key);
        if !valid_key(key) || !saved.is_dir() {
            return Err(format!("no saved layout {key:?}"));
        }
        let active = self.ensure_layout()?;
        systemctl("stop")?;
        if shell_on_bus() {
            // running outside the unit, it would write its layout over ours
            let _ = start_shell();
            return Err("plasmashell is not run by plasma-plasmashell.service, layout left alone".into());
        }
        let kept = self.layouts.join(&active);
        let res = self.copy_layout(&self.config, &kept).and_then(|_| {
            self.place_layout(&saved).inspect_err(|_| {
                let _ = self.place_layout(&kept);
            })
        });
        let res = res.and_then(|_| put(&self.st("layout"), key));
        let started = start_shell();
        wait_for_shell();
        res.and(started)
    }

    // Applies only what differs from the screen. With remember, the old values
    // are kept for undo. Ok carries the number of changes and anything skipped.
    fn apply(&self, want: &Mood, remember: bool) -> Result<Done, String> {
        if want.layout.is_some() {
            self.ensure_layout()?;
        }
        let before = self.current();
        let mut ch = want.changes(&before);
        let mut note = None;
        if ch.kitty.is_some() && !self.kitty_included() {
            ch.kitty = None;
            note = Some(format!("kitty skipped: add \"{}\" to the end of kitty.conf", kde::KITTY_INCLUDE));
        }
        if ch.is_empty() {
            return Ok((0, note));
        }
        let last = self.st("last.toml");
        let failed = self.st("last.failed");
        if remember {
            let mut undo = ch.mask(&before);
            if failed.exists()
                && let Ok(older) = read(&last)
            {
                undo.keep_older(&older);
            }
            write(&last, &undo)?;
        }
        let count = ch.count();
        if let Some(key) = &ch.layout {
            self.switch_layout(key).inspect_err(|_| {
                if remember {
                    let _ = fs::write(&failed, "");
                }
            })?;
            // the new layout comes with its own wallpaper and so on
            ch = want.changes(&self.current());
            if !self.kitty_included() {
                ch.kitty = None;
            }
        }
        let errs = kde::run(&kde::plan(&ch, &self.config));
        if errs.is_empty() {
            let _ = fs::remove_file(&failed);
            Ok((count, note))
        } else {
            if remember {
                let _ = fs::write(&failed, "");
            }
            Err(errs.join("\n"))
        }
    }

    pub fn apply_named(&self, name: &str) -> Result<Done, String> {
        let mut m = self.load(name)?;
        let _l = self.lock()?;
        if m.layout.is_none() {
            m.layout = self.base_layout()?;
        }
        self.apply(&m, true)
    }

    pub fn undo(&self) -> Result<Done, String> {
        let _l = self.lock()?;
        let m = read(&self.st("last.toml")).map_err(|_| "nothing to undo".to_string())?;
        self.apply(&m, true)
    }

    // The look a fresh start gets: ~/.config/omg/blank.toml, or a plain dark
    // Breeze with a single color wallpaper.
    fn blank(&self) -> Result<Mood, String> {
        let path = self.config.join("omg/blank.toml");
        if path.exists() {
            return read(&path);
        }
        let s = |v: &str| Some(v.to_string());
        Ok(Mood {
            wallpaper: Some(Wallpaper {
                plugin: "org.kde.color".into(),
                config: [("Color".to_string(), "#1b1e24".to_string())].into(),
            }),
            kde: Kde {
                colors: s("BreezeDark"),
                accent: s(""),
                plasma: s("default"),
                decoration: s("org.kde.breeze"),
                decoration_theme: s("Breeze"),
                icons: s("breeze-dark"),
                cursor: s("breeze_cursors"),
                font: s(kde::DEFAULT_FONT),
            },
            ..Default::default()
        })
    }

    // Keeps what is on screen, panels included (under the mood it is exactly,
    // or a new "auto" one), then starts over from KDE's defaults: default
    // panels and widgets, and the blank look. Undo brings it all back.
    pub fn reset(&self) -> Result<String, String> {
        let _l = self.lock()?;
        let look = self.current_with_layout()?;
        if self.matching(&look).is_none() {
            let n = self.unique(&format!("自動 {}", sched::now("%m-%d %H:%M")));
            self.store(&n, look)?;
        }
        let mut fresh = self.blank()?;
        let key = new_key();
        put(&self.layouts.join(&key).join(FRESH), "")?;
        fresh.layout = Some(key);
        let name = self.unique(&format!("まっさら {}", sched::now("%m-%d %H:%M")));
        self.store(&name, fresh.clone())?;
        self.apply(&fresh, true)?;
        Ok(name)
    }

    fn scheduled(&self) -> Option<Mood> {
        let s = self.schedule();
        let name = sched::pick(&s.times, &sched::now("%H:%M"))?;
        self.load(name).ok()
    }

    // Changes the look only; restarting plasmashell in the middle of work
    // would be rude.
    pub fn tick(&self) -> Result<Done, String> {
        let Some(mut m) = self.scheduled() else {
            return Ok((0, None));
        };
        m.layout = None;
        let _l = self.lock()?;
        self.apply(&m, false)
    }

    fn kitty_included(&self) -> bool {
        fs::read_to_string(self.config.join("kitty/kitty.conf"))
            .is_ok_and(|s| s.lines().any(|l| l.trim() == kde::KITTY_INCLUDE))
    }
}

fn new_key() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{:x}{:05x}", t.as_secs(), t.subsec_micros())
}

fn read(path: &Path) -> Result<Mood, String> {
    let text = io(path, fs::read_to_string(path))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, m: &Mood) -> Result<(), String> {
    put(path, &toml::to_string(m).map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(tag: &str) -> Store {
        let root = env::temp_dir().join(format!("omg-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("omg/moods")).unwrap();
        Store { moods: root.join("omg/moods"), layouts: root.join("omg/layouts"), state: root.join("state"), config: root }
    }

    fn mood(colors: &str) -> Mood {
        let mut m = Mood::default();
        m.kde.colors = Some(colors.into());
        m
    }

    #[test]
    fn rename_and_delete() {
        let s = store("names");
        s.store("a", mood("A")).unwrap();
        s.store("b", mood("B")).unwrap();
        put(&s.config.join("omg/schedule.toml"), "[times]\n\"07:00\" = \"a\"\n").unwrap();
        assert!(s.rename("a", "night").unwrap().is_some());
        assert!(s.rename("night", "b").is_err());
        assert!(s.delete("b").unwrap().is_none());
        assert_eq!(s.names(), vec!["night"]);
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn delete_keeps_layouts_and_keys_are_checked() {
        let s = store("layouts");
        fs::create_dir_all(s.layouts.join("k1")).unwrap();
        s.store("a", Mood { layout: Some("k1".into()), ..mood("A") }).unwrap();
        s.delete("a").unwrap();
        assert!(s.layouts.join("k1").exists());
        assert!(!valid_key(""));
        assert!(!valid_key(".."));
        assert!(!valid_key("/tmp"));
        assert!(valid_key(&new_key()));
        assert!(s.switch_layout("..").is_err());
        assert!(s.switch_layout("missing").is_err());
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn place_saved_and_fresh_layouts() {
        let s = store("place");
        fs::write(s.config.join(LAYOUT_FILES[0]), "now").unwrap();
        fs::write(s.config.join(LAYOUT_FILES[1]), "now rc").unwrap();
        let saved = s.layouts.join("k1");
        fs::create_dir_all(&saved).unwrap();
        fs::write(saved.join(LAYOUT_FILES[0]), "saved").unwrap();
        s.place_layout(&saved).unwrap();
        assert_eq!(fs::read_to_string(s.config.join(LAYOUT_FILES[0])).unwrap(), "saved");
        assert!(!s.config.join(LAYOUT_FILES[1]).exists());

        let fresh = s.layouts.join("k2");
        put(&fresh.join(FRESH), "").unwrap();
        s.place_layout(&fresh).unwrap();
        assert!(!s.config.join(LAYOUT_FILES[0]).exists());
        s.copy_layout(&saved, &fresh).unwrap();
        assert!(!fresh.join(FRESH).exists(), "saving real files ends the fresh mark");
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn unknown_layout_gets_kept_first() {
        let s = store("ensure");
        fs::write(s.config.join(LAYOUT_FILES[0]), "mine").unwrap();
        let key = s.ensure_layout().unwrap();
        assert_eq!(fs::read_to_string(s.layouts.join(&key).join(LAYOUT_FILES[0])).unwrap(), "mine");
        assert_eq!(s.ensure_layout().unwrap(), key);
        assert_eq!(s.base(), Some(key));
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn old_moods_get_the_first_layout() {
        let s = store("base");
        fs::create_dir_all(s.layouts.join("orig")).unwrap();
        put(&s.st("layout"), "orig").unwrap();
        assert_eq!(s.base_layout().unwrap().as_deref(), Some("orig"));
        put(&s.layouts.join("new").join(FRESH), "").unwrap();
        put(&s.st("layout"), "new").unwrap();
        assert_eq!(s.base_layout().unwrap().as_deref(), Some("orig"), "a fresh start does not move it");
        fs::remove_file(s.st("base")).unwrap();
        assert_eq!(s.base_layout().unwrap(), None, "a fresh layout never becomes the base");
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn copy_layout_files() {
        let s = store("copy");
        fs::write(s.config.join(LAYOUT_FILES[0]), "[Containments][1]\n").unwrap();
        s.copy_layout(&s.config, &s.layouts.join("k")).unwrap();
        assert!(s.layouts.join("k").join(LAYOUT_FILES[0]).exists());
        assert!(!s.layouts.join("k").join(LAYOUT_FILES[1]).exists());
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn blank_look_and_override() {
        let s = store("blank");
        let b = s.blank().unwrap();
        assert_eq!(b.wallpaper.unwrap().plugin, "org.kde.color");
        assert_eq!(b.kde.colors.as_deref(), Some("BreezeDark"));
        write(&s.config.join("omg/blank.toml"), &mood("Etcher")).unwrap();
        assert_eq!(s.blank().unwrap(), mood("Etcher"));
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn store_keeps_preview_and_finds_exact_match() {
        let s = store("match");
        let mut m = mood("A");
        m.preview = Some("/p.png".into());
        write(&s.path("a").unwrap(), &m).unwrap();
        s.store("a", mood("B")).unwrap();
        let back = s.load("a").unwrap();
        assert_eq!(back.preview.as_deref(), Some("/p.png"));
        assert_eq!(back.kde.colors.as_deref(), Some("B"));
        assert_eq!(s.matching(&mood("B")).as_deref(), Some("a"));
        let mut more = mood("B");
        more.kde.icons = Some("breeze".into());
        assert_eq!(s.matching(&more), None);
        assert_eq!(s.unique("a"), "a 2");
        assert!(s.path("x\ty").is_err());
        fs::remove_dir_all(&s.config).unwrap();
    }

    #[test]
    fn keys_are_unique() {
        let a = new_key();
        thread::sleep(Duration::from_millis(2));
        assert_ne!(a, new_key());
    }
}
