use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;

// Enough of KConfig's format to read values back: groups are kept as the raw
// header ("[A][B]"), "[$e]" values get $HOME expanded and escapes decoded.
#[derive(Default)]
pub struct Ini(HashMap<String, HashMap<String, String>>);

impl Ini {
    pub fn load(path: &Path) -> Ini {
        let mut ini = Ini::default();
        ini.add_file(path);
        ini
    }

    // ~/.config/kdedefaults holds what the global theme set; the user's own
    // file wins over it.
    pub fn load_kde(config: &Path, name: &str) -> Ini {
        let mut ini = Ini::default();
        ini.add_file(&config.join("kdedefaults").join(name));
        ini.add_file(&config.join(name));
        ini
    }

    fn add_file(&mut self, path: &Path) {
        if let Ok(text) = fs::read_to_string(path) {
            self.add(&text);
        }
    }

    #[cfg(test)]
    pub fn parse(text: &str) -> Ini {
        let mut ini = Ini::default();
        ini.add(text);
        ini
    }

    fn add(&mut self, text: &str) {
        let mut group = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                group = line.to_string();
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let (key, flags) = k.split_once("[$").unwrap_or((k, ""));
                let mut v = unescape(v.trim());
                if flags.contains('e') {
                    v = expand(&v);
                }
                self.0.entry(group.clone()).or_default().insert(key.trim().to_string(), v);
            }
        }
    }

    pub fn get(&self, group: &str, key: &str) -> Option<&str> {
        self.0.get(group)?.get(key).map(String::as_str)
    }

    pub fn group(&self, group: &str) -> Option<&HashMap<String, String>> {
        self.0.get(group)
    }

    pub fn groups(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

fn expand(v: &str) -> String {
    let home = env::var("HOME").unwrap_or_default();
    v.replace("${HOME}", &home).replace("$HOME", &home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_flags() {
        let ini = Ini::parse("[General]\nfont=Noto Sans,10\n\n[A][B]\nImage[$e]=file:///x.png\n# c\n");
        assert_eq!(ini.get("[General]", "font"), Some("Noto Sans,10"));
        assert_eq!(ini.get("[A][B]", "Image"), Some("file:///x.png"));
        assert_eq!(ini.get("[A][B]", "font"), None);
    }

    #[test]
    fn escapes_and_home() {
        let home = env::var("HOME").unwrap_or_default();
        let ini = Ini::parse("[G]\na=\\sx\\\\y\nb[$e]=$HOME/p.png\nc=$HOME\n");
        assert_eq!(ini.get("[G]", "a"), Some(" x\\y"));
        assert_eq!(ini.get("[G]", "b"), Some(format!("{home}/p.png").as_str()));
        assert_eq!(ini.get("[G]", "c"), Some("$HOME"));
    }

    #[test]
    fn user_file_over_defaults() {
        let dir = env::temp_dir().join(format!("omg-ini-{}", std::process::id()));
        fs::create_dir_all(dir.join("kdedefaults")).unwrap();
        fs::write(dir.join("kdedefaults/kdeglobals"), "[Icons]\nTheme=breeze-dark\n[General]\nColorScheme=BreezeDark\n").unwrap();
        fs::write(dir.join("kdeglobals"), "[General]\nColorScheme=Etcher\n").unwrap();
        let ini = Ini::load_kde(&dir, "kdeglobals");
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(ini.get("[Icons]", "Theme"), Some("breeze-dark"));
        assert_eq!(ini.get("[General]", "ColorScheme"), Some("Etcher"));
    }
}
