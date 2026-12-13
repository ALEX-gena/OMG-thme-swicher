use crate::mood::{Kde, Mood, Wallpaper};
use crate::{desk, kde, sched};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

pub struct Store {
    pub config: PathBuf,
    moods: PathBuf,
    state: PathBuf,
}

// desktop id -> mood name
#[derive(Serialize, Deserialize, Default)]
struct Binds {
    #[serde(default)]
    desktops: BTreeMap<String, String>,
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

impl Store {
    pub fn new() -> Store {
        let config = xdg("XDG_CONFIG_HOME", ".config");
        Store {
            moods: config.join("omg/moods"),
            state: xdg("XDG_STATE_HOME", ".local/state").join("omg"),
            config,
        }
    }

    fn st(&self, name: &str) -> PathBuf {
        self.state.join(name)
    }

    // Everything that changes moods or the screen takes this, so a desktop
    // switch and the picker never run at the same time.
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

    pub fn save(&self, name: &str) -> Result<(), String> {
        let _l = self.lock()?;
        self.store(name, self.current())
    }

    pub fn current(&self) -> Mood {
        kde::capture(&self.config)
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
        io(&path, fs::remove_file(&path))?;
        let mut b = self.binds()?;
        b.desktops.retain(|_, m| m != name);
        self.write_binds(&b)?;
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
        let mut b = self.binds()?;
        for m in b.desktops.values_mut().filter(|m| *m == old) {
            *m = new.to_string();
        }
        self.write_binds(&b)?;
        Ok(self.scheduled_note(old))
    }

    fn binds(&self) -> Result<Binds, String> {
        let path = self.config.join("omg/desktops.toml");
        match fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).map_err(|e| format!("{}: {e}", path.display())),
            Err(_) => Ok(Binds::default()),
        }
    }

    fn write_binds(&self, b: &Binds) -> Result<(), String> {
        put(&self.config.join("omg/desktops.toml"), &toml::to_string(b).map_err(|e| e.to_string())?)
    }

    pub fn schedule(&self) -> Schedule {
        let path = self.config.join("omg/schedule.toml");
        fs::read_to_string(path).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }

    // mood name -> names of the desktops it belongs to
    pub fn desk_names(&self) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let Ok(b) = self.binds() else { return out };
        if b.desktops.is_empty() {
            return out;
        }
        for d in desk::list().unwrap_or_default() {
            if let Some(m) = b.desktops.get(&d.id) {
                let name = if d.name.chars().all(|c| c.is_ascii_digit()) { format!("デスクトップ {}", d.name) } else { d.name };
                out.entry(m.clone()).or_default().push(name);
            }
        }
        out
    }

    fn matching(&self, look: &Mood) -> Option<String> {
        self.names().into_iter().find(|n| self.load(n).is_ok_and(|m| m.same_look(look)))
    }

    fn unique(&self, base: &str) -> String {
        let names = self.names();
        (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| !names.contains(n)).unwrap_or_default()
    }

    // Applies only what differs from the screen. With remember, the old values
    // are kept for undo. Ok carries the number of changes and anything skipped.
    fn apply(&self, want: &Mood, remember: bool) -> Result<Done, String> {
        let cur = self.current();
        let mut ch = want.changes(&cur);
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
            let mut undo = ch.mask(&cur);
            if failed.exists()
                && let Ok(older) = read(&last)
            {
                undo.keep_older(&older);
            }
            write(&last, &undo)?;
        }
        let errs = kde::run(&kde::plan(&ch, &self.config));
        if errs.is_empty() {
            let _ = fs::remove_file(&failed);
            Ok((ch.count(), note))
        } else {
            if remember {
                let _ = fs::write(&failed, "");
            }
            Err(errs.join("\n"))
        }
    }

    // A desktop whose screen did not end up as its mood (an apply failed) is
    // not saved when it is left.
    fn taint(&self, id: &str) {
        let _ = put(&self.st("tainted"), id);
    }

    // On a desktop that has a mood, picking another one moves the desktop to it.
    pub fn apply_named(&self, name: &str) -> Result<Done, String> {
        let m = self.load(name)?;
        let _l = self.lock()?;
        self.settle()?;
        let mut b = self.binds()?;
        let here = if b.desktops.is_empty() { None } else { desk::current().ok() };
        let done = match self.apply(&m, true) {
            Ok(d) => d,
            Err(e) => {
                if let Some(h) = here.as_deref().filter(|h| b.desktops.contains_key(*h)) {
                    self.taint(h);
                }
                return Err(e);
            }
        };
        if let Some(h) = here
            && let Some(bound) = b.desktops.get_mut(&h)
        {
            let _ = fs::remove_file(self.st("tainted"));
            if bound != name {
                put(&self.st("last.bind"), &format!("{h}\t{bound}"))?;
                *bound = name.to_string();
                self.write_binds(&b)?;
            }
        }
        Ok(done)
    }

    pub fn undo(&self) -> Result<Done, String> {
        let _l = self.lock()?;
        self.settle()?;
        let m = read(&self.st("last.toml")).map_err(|_| "nothing to undo".to_string())?;
        let done = self.apply(&m, true)?;
        // put the desktop back on the mood it had, and remember the other for a redo
        let bind = self.st("last.bind");
        if let Some((id, name)) = read_state(&bind).split_once('\t').map(|(a, b)| (a.to_string(), b.to_string())) {
            let mut b = self.binds()?;
            if let Some(bound) = b.desktops.get_mut(&id) {
                put(&bind, &format!("{id}\t{bound}"))?;
                *bound = name;
                self.write_binds(&b)?;
            }
        }
        Ok(done)
    }

    // What a new desktop starts from: ~/.config/omg/blank.toml, or a plain
    // dark Breeze with a single color wallpaper.
    fn blank(&self) -> Result<Mood, String> {
        let path = self.config.join("omg/blank.toml");
        if path.exists() {
            return read(&path);
        }
        let s = |v: &str| Some(v.to_string());
        let m = Mood {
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
        };
        Ok(m)
    }

    // Keeps what is on screen (under the desktop's mood, the mood it is
    // exactly, or a new "auto" one), then opens a new desktop that starts
    // from the blank look.
    pub fn new_desktop(&self) -> Result<String, String> {
        let _l = self.lock()?;
        self.settle()?;
        let fresh = self.blank()?;
        let look = self.current();
        let here = desk::current()?;
        let mut b = self.binds()?;
        match b.desktops.entry(here) {
            Entry::Occupied(slot) => {
                let name = slot.get();
                if let Ok(old) = self.load(name) {
                    self.store(name, old.refresh(&look, self.kitty_included()))?;
                }
            }
            Entry::Vacant(slot) => {
                let name = match self.matching(&look) {
                    Some(n) => n,
                    None => {
                        let n = self.unique(&format!("自動 {}", sched::now("%m-%d %H:%M")));
                        self.store(&n, look)?;
                        n
                    }
                };
                slot.insert(name);
            }
        }
        let count = desk::list()?.len();
        let id = desk::create(&(count + 1).to_string())?;
        let name = self.unique(&format!("デスクトップ {}", count + 1));
        self.store(&name, fresh.clone())?;
        b.desktops.insert(id.clone(), name.clone());
        self.write_binds(&b)?;
        desk::switch(&id)?;
        // the old desktop is saved above, so "omg desk" has nothing left to do
        put(&self.st("desk"), &id)?;
        let _ = fs::remove_file(self.st("last.toml"));
        let _ = fs::remove_file(self.st("last.bind"));
        self.apply(&fresh, false).inspect_err(|_| self.taint(&id))?;
        Ok(name)
    }

    pub fn desk(&self) -> Result<Done, String> {
        let _l = self.lock()?;
        self.settle()
    }

    // Catches up with desktop switches: the desktop left keeps what was on
    // screen, the one entered gets its mood back (or the scheduled one).
    // Loops until KWin's current desktop stops moving, so a quick run of
    // switches ends on the right one. Called with the lock held, and first in
    // everything else that holds it, so nothing lands on the wrong desktop.
    fn settle(&self) -> Result<Done, String> {
        let seen = self.st("desk");
        let mut total = (0, None);
        for _ in 0..8 {
            let Ok(cur) = desk::current() else { break };
            let last = read_state(&seen);
            if cur == last {
                break;
            }
            let b = self.binds()?;
            if let Some(name) = b.desktops.get(&last)
                && read_state(&self.st("tainted")) != last
                && let Ok(old) = self.load(name)
            {
                self.store(name, old.refresh(&self.current(), self.kitty_included()))?;
            }
            put(&seen, &cur)?;
            let _ = fs::remove_file(self.st("tainted"));
            // undo is per visit, it must not bring another desktop's look here
            let _ = fs::remove_file(self.st("last.toml"));
            let _ = fs::remove_file(self.st("last.bind"));
            let want = match b.desktops.get(&cur) {
                Some(name) => match self.load(name) {
                    Ok(m) => Some(m),
                    Err(e) => {
                        self.taint(&cur);
                        return Err(e);
                    }
                },
                None => self.scheduled(),
            };
            if let Some(m) = want {
                total = self.apply(&m, false).inspect_err(|_| self.taint(&cur))?;
            }
        }
        Ok(total)
    }

    fn scheduled(&self) -> Option<Mood> {
        let s = self.schedule();
        let name = sched::pick(&s.times, &sched::now("%H:%M"))?;
        self.load(name).ok()
    }

    // Run by the timer. Desktops with their own mood are left alone.
    pub fn tick(&self) -> Result<Done, String> {
        let _l = self.lock()?;
        self.settle()?;
        let Some(m) = self.scheduled() else {
            return Ok((0, None));
        };
        let b = self.binds()?;
        if !b.desktops.is_empty() && desk::current().is_ok_and(|c| b.desktops.contains_key(&c)) {
            return Ok((0, None));
        }
        self.apply(&m, false)
    }

    fn kitty_included(&self) -> bool {
        fs::read_to_string(self.config.join("kitty/kitty.conf"))
            .is_ok_and(|s| s.lines().any(|l| l.trim() == kde::KITTY_INCLUDE))
    }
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
        Store { moods: root.join("omg/moods"), state: root.join("state"), config: root }
    }

    fn mood(colors: &str) -> Mood {
        let mut m = Mood::default();
        m.kde.colors = Some(colors.into());
        m
    }

    #[test]
    fn delete_and_rename_follow_binds() {
        let s = store("binds");
        s.store("a", mood("A")).unwrap();
        s.store("b", mood("B")).unwrap();
        let mut b = Binds::default();
        b.desktops.insert("d1".into(), "a".into());
        b.desktops.insert("d2".into(), "b".into());
        s.write_binds(&b).unwrap();
        put(&s.config.join("omg/schedule.toml"), "[times]\n\"07:00\" = \"a\"\n").unwrap();

        assert!(s.rename("a", "night").unwrap().is_some());
        assert_eq!(s.binds().unwrap().desktops["d1"], "night");
        assert!(s.rename("night", "b").is_err());
        assert!(s.delete("b").unwrap().is_none());
        assert!(!s.binds().unwrap().desktops.contains_key("d2"));
        assert_eq!(s.names(), vec!["night"]);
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
    fn broken_binds_are_an_error() {
        let s = store("broken");
        put(&s.config.join("omg/desktops.toml"), "desktops = [").unwrap();
        assert!(s.binds().is_err());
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
}
