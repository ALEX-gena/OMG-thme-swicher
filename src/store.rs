use crate::kde;
use crate::mood::Mood;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Store {
    pub config: PathBuf,
    moods: PathBuf,
    last: PathBuf,
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}

impl Store {
    pub fn new() -> Store {
        let config = xdg("XDG_CONFIG_HOME", ".config");
        Store {
            moods: config.join("omg/moods"),
            last: xdg("XDG_STATE_HOME", ".local/state").join("omg/last.toml"),
            config,
        }
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        if name.is_empty() || name.starts_with('.') || name.contains('/') {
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

    pub fn save(&self, name: &str) -> Result<(), String> {
        let path = self.path(name)?;
        let mut m = kde::capture(&self.config);
        // a hand-picked preview survives saving over the mood
        m.preview = read(&path).ok().and_then(|old| old.preview);
        write(&path, &m)
    }

    pub fn current(&self) -> Mood {
        kde::capture(&self.config)
    }

    // Applies only what differs from the screen and keeps the old values for
    // undo. Ok carries the number of changes and anything that was skipped.
    pub fn apply(&self, want: &Mood) -> Result<(usize, Option<String>), String> {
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
        let mut undo = ch.mask(&cur);
        let failed = self.last.with_extension("failed");
        if failed.exists()
            && let Ok(older) = read(&self.last)
        {
            undo.keep_older(&older);
        }
        write(&self.last, &undo)?;
        let errs = kde::run(&kde::plan(&ch, &self.config));
        if errs.is_empty() {
            let _ = fs::remove_file(&failed);
            Ok((ch.count(), note))
        } else {
            let _ = fs::write(&failed, "");
            Err(errs.join("\n"))
        }
    }

    pub fn undo(&self) -> Result<(usize, Option<String>), String> {
        let m = read(&self.last).map_err(|_| "nothing to undo".to_string())?;
        self.apply(&m)
    }

    fn kitty_included(&self) -> bool {
        fs::read_to_string(self.config.join("kitty/kitty.conf"))
            .is_ok_and(|s| s.lines().any(|l| l.trim() == kde::KITTY_INCLUDE))
    }
}

fn read(path: &Path) -> Result<Mood, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, m: &Mood) -> Result<(), String> {
    let text = toml::to_string(m).map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}
