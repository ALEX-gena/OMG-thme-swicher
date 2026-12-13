use crate::ini::Ini;
use crate::mood::{Kde, Kitty, Mood, Wallpaper};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

const KITTY_KEYS: &[&str] = &[
    "foreground",
    "background",
    "selection_foreground",
    "selection_background",
    "cursor",
    "cursor_text_color",
    "url_color",
    "active_tab_foreground",
    "active_tab_background",
    "inactive_tab_foreground",
    "inactive_tab_background",
    "tab_bar_background",
    "active_border_color",
    "inactive_border_color",
];

pub const KITTY_INCLUDE: &str = "include omg.conf";
pub const DEFAULT_FONT: &str = "Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1";

pub fn capture(config: &Path) -> Mood {
    let globals = Ini::load_kde(config, "kdeglobals");
    let kwin = Ini::load_kde(config, "kwinrc");
    let plasma = Ini::load_kde(config, "plasmarc");
    let input = Ini::load_kde(config, "kcminputrc");
    let applets = Ini::load(&config.join("plasma-org.kde.plasma.desktop-appletsrc"));

    // missing keys mean the KDE default, which is what is on screen
    let get = |ini: &Ini, g: &str, k: &str, def: &str| Some(ini.get(g, k).unwrap_or(def).to_string());
    let kde = Kde {
        colors: globals.get("[General]", "ColorScheme").map(String::from).or_else(current_scheme),
        // "" is the scheme's own accent
        accent: Some(globals.get("[General]", "AccentColor").map(hex).unwrap_or_default()),
        plasma: get(&plasma, "[Theme]", "name", "default"),
        decoration: get(&kwin, "[org.kde.kdecoration2]", "library", "org.kde.breeze"),
        decoration_theme: get(&kwin, "[org.kde.kdecoration2]", "theme", "Breeze"),
        icons: get(&globals, "[Icons]", "Theme", "breeze"),
        cursor: get(&input, "[Mouse]", "cursorTheme", "breeze_cursors"),
        font: get(&globals, "[General]", "font", DEFAULT_FONT),
    };
    // plasmashell writes appletsrc some seconds after a change, so a file read
    // right after an apply would see the old wallpaper
    let live = if cfg!(test) { None } else { wallpaper_live() };
    Mood {
        preview: None,
        wallpaper: live.or_else(|| wallpaper(&applets)),
        kde,
        kitty: kitty(&config.join("kitty")),
        layout: None,
    }
}

fn current_scheme() -> Option<String> {
    let out = Command::new("plasma-apply-colorscheme").arg("--list-schemes").output().ok()?;
    parse_current(&String::from_utf8_lossy(&out.stdout))
}

// The current entry is the only one followed by a "(...)" note.
fn parse_current(list: &str) -> Option<String> {
    list.lines().find_map(|l| {
        let (name, _) = l.trim().strip_prefix("* ")?.split_once(" (")?;
        Some(name.to_string())
    })
}

// "236,236,238" -> "#ececee"
pub fn hex(v: &str) -> String {
    let parts: Vec<u8> = v.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    match parts[..] {
        [r, g, b] | [r, g, b, _] => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => v.to_string(),
    }
}

const READ_WALLPAPER: &str = "const d = desktops().find(d => d.screen === 0) || desktops()[0]; \
    d.currentConfigGroup = ['Wallpaper', d.wallpaperPlugin, 'General']; const c = {}; \
    for (const k of d.configKeys) c[k] = String(d.readConfig(k)); \
    print(JSON.stringify({plugin: d.wallpaperPlugin, config: c}))";

fn wallpaper_live() -> Option<Wallpaper> {
    let out = Command::new("qdbus6")
        .args(["org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell.evaluateScript", READ_WALLPAPER])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(String::from_utf8_lossy(&out.stdout).trim().as_bytes()).ok()
}

fn wallpaper(applets: &Ini) -> Option<Wallpaper> {
    let mut desks: Vec<(bool, u32, &str, &str)> = applets
        .groups()
        .filter(|g| g.starts_with("[Containments][") && g.matches('[').count() == 2)
        .filter_map(|g| {
            let kind = applets.get(g, "plugin")?;
            if kind != "org.kde.plasma.folder" && kind != "org.kde.desktopcontainment" {
                return None;
            }
            let id = g.trim_start_matches("[Containments][").trim_end_matches(']').parse().ok()?;
            let off = applets.get(g, "lastScreen") != Some("0");
            Some((off, id, g, applets.get(g, "wallpaperplugin")?))
        })
        .collect();
    desks.sort();
    let &(_, _, g, plugin) = desks.first()?;
    let config = applets
        .group(&format!("{g}[Wallpaper][{plugin}][General]"))
        .map(|c| c.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    Some(Wallpaper { plugin: plugin.to_string(), config })
}

fn kitty(dir: &Path) -> Option<Kitty> {
    let base = fs::read_to_string(dir.join("kitty.conf")).ok()?;
    let mut k = Kitty::default();
    read_kitty(&base, &mut k);
    if base.lines().any(|l| l.trim() == KITTY_INCLUDE)
        && let Ok(ours) = fs::read_to_string(dir.join("omg.conf"))
    {
        read_kitty(&ours, &mut k);
    }
    Some(k)
}

fn read_kitty(text: &str, k: &mut Kitty) {
    for line in text.lines() {
        let Some((key, val)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let val = val.trim();
        if key == "background_opacity" {
            k.opacity = val.parse().ok().or(k.opacity);
        } else if KITTY_KEYS.contains(&key)
            || key.strip_prefix("color").is_some_and(|n| n.parse::<u8>().is_ok())
        {
            k.colors.insert(key.to_string(), val.to_string());
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Run(Vec<String>),
    // failure is fine, e.g. no kitty running
    Try(Vec<String>),
    Write(PathBuf, String),
}

fn cmd(args: &[&str]) -> Step {
    Step::Run(args.iter().map(|s| s.to_string()).collect())
}

// Groups run in parallel, steps inside a group in order. Everything that
// writes kdeglobals shares a group so the writes cannot race.
pub fn plan(m: &Mood, config: &Path) -> Vec<Vec<Step>> {
    let k = &m.kde;
    let mut globals = Vec::new();
    // the accent tints the scheme's colors when it is applied, so dropping it
    // has to come first
    if k.accent.as_deref() == Some("") {
        globals.push(cmd(&["kwriteconfig6", "--file", "kdeglobals", "--group", "General", "--key", "AccentColor", "--delete", "--notify"]));
    }
    if let Some(c) = &k.colors {
        globals.push(cmd(&["plasma-apply-colorscheme", c]));
    }
    if let Some(a) = k.accent.as_deref().filter(|a| !a.is_empty()) {
        globals.push(cmd(&["plasma-apply-colorscheme", "--accent-color", a]));
    }
    if let Some(i) = &k.icons {
        globals.push(cmd(&["/usr/lib/plasma-changeicons", i]));
    }
    if let Some(f) = &k.font {
        globals.push(cmd(&["kwriteconfig6", "--file", "kdeglobals", "--group", "General", "--key", "font", "--notify", f]));
    }

    let mut deco = Vec::new();
    for (key, val) in [("library", &k.decoration), ("theme", &k.decoration_theme)] {
        if let Some(v) = val {
            deco.push(cmd(&["kwriteconfig6", "--file", "kwinrc", "--group", "org.kde.kdecoration2", "--key", key, v]));
        }
    }
    if !deco.is_empty() {
        deco.push(cmd(&["qdbus6", "org.kde.KWin", "/KWin", "reconfigure"]));
    }

    let mut groups = vec![globals, deco];
    if let Some(p) = &k.plasma {
        groups.push(vec![cmd(&["plasma-apply-desktoptheme", p])]);
    }
    if let Some(c) = &k.cursor {
        groups.push(vec![cmd(&["plasma-apply-cursortheme", c])]);
    }
    if let Some(w) = &m.wallpaper {
        groups.push(vec![cmd(&["qdbus6", "org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell.evaluateScript", &wallpaper_js(w)])]);
    }
    if let Some(kt) = &m.kitty {
        // keys the mood leaves out keep what the last mood wrote
        let path = config.join("kitty/omg.conf");
        let mut merged = Kitty::default();
        read_kitty(&fs::read_to_string(&path).unwrap_or_default(), &mut merged);
        merged.opacity = kt.opacity.or(merged.opacity);
        merged.colors.extend(kt.colors.iter().map(|(k, v)| (k.clone(), v.clone())));
        groups.push(vec![
            Step::Write(path, kitty_conf(&merged)),
            Step::Try(vec!["pkill".into(), "-USR1".into(), "-x".into(), "kitty".into()]),
        ]);
    }
    groups.retain(|g| !g.is_empty());
    groups
}

fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

fn wallpaper_js(w: &Wallpaper) -> String {
    let p = js(&w.plugin);
    let mut s = format!("for (const d of desktops()) {{ d.wallpaperPlugin = {p}; d.currentConfigGroup = [\"Wallpaper\", {p}, \"General\"];");
    for (k, v) in &w.config {
        s += &format!(" d.writeConfig({}, {});", js(k), js(v));
    }
    s += " d.reloadConfig(); }";
    s
}

fn kitty_conf(k: &Kitty) -> String {
    let mut s = String::from("# written by omg, changes are overwritten\n");
    if let Some(o) = k.opacity {
        s += &format!("background_opacity {o}\n");
    }
    for (key, val) in &k.colors {
        s += &format!("{key} {val}\n");
    }
    s
}

fn exec(step: &Step) -> Result<(), String> {
    let (args, must) = match step {
        Step::Write(path, text) => return fs::write(path, text).map_err(|e| format!("{}: {e}", path.display())),
        Step::Run(a) => (a, true),
        Step::Try(a) => (a, false),
    };
    let out = Command::new(&args[0]).args(&args[1..]).output().map_err(|e| format!("{}: {e}", args[0]))?;
    if must && !out.status.success() {
        let text = format!("{}{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
        // plasma-apply-* refuse to set what is already set
        if text.contains("already set") {
            return Ok(());
        }
        let msg = text.lines().next().unwrap_or("failed").trim().to_string();
        return Err(format!("{}: {msg}", args[0]));
    }
    Ok(())
}

pub fn run(groups: &[Vec<Step>]) -> Vec<String> {
    thread::scope(|s| {
        let handles: Vec<_> = groups
            .iter()
            .map(|g| s.spawn(move || g.iter().filter_map(|st| exec(st).err()).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|_| vec!["panicked".into()])).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_scheme_line() {
        let list = "Schemes:\n * BreezeDark (current color scheme)\n * BreezeLight\n";
        assert_eq!(parse_current(list).as_deref(), Some("BreezeDark"));
        assert_eq!(parse_current(" * A\n * B\n"), None);
    }

    #[test]
    fn rgb_to_hex() {
        assert_eq!(hex("236,236,238"), "#ececee");
        assert_eq!(hex("#3daee9"), "#3daee9");
    }

    #[test]
    fn reads_files() {
        let dir = std::env::temp_dir().join(format!("omg-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("kitty")).unwrap();
        fs::write(dir.join("kdeglobals"), "[General]\nColorScheme=Etcher\nAccentColor=61,174,233\n").unwrap();
        fs::write(
            dir.join("plasma-org.kde.plasma.desktop-appletsrc"),
            "[Containments][2]\nplugin=org.kde.panel\nwallpaperplugin=org.kde.image\n\n\
             [Containments][7]\nplugin=org.kde.plasma.folder\nlastScreen=0\nwallpaperplugin=org.kde.image\n\n\
             [Containments][7][Applets][9]\nplugin=org.kde.plasma.folder\n\n\
             [Containments][7][Wallpaper][org.kde.image][General]\nImage=file:///w.png\n",
        )
        .unwrap();
        fs::write(dir.join("kitty/kitty.conf"), "background_opacity 0.45\ncolor0 #232627\nfont_size 9\ninclude omg.conf\n").unwrap();
        fs::write(dir.join("kitty/omg.conf"), "color0 #000000\nbackground #101010\n").unwrap();

        let m = capture(&dir);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(m.kde.colors.as_deref(), Some("Etcher"));
        assert_eq!(m.kde.accent.as_deref(), Some("#3daee9"));
        assert_eq!(m.kde.cursor.as_deref(), Some("breeze_cursors"));
        let w = m.wallpaper.unwrap();
        assert_eq!(w.plugin, "org.kde.image");
        assert_eq!(w.config["Image"], "file:///w.png");
        let k = m.kitty.unwrap();
        assert_eq!(k.opacity, Some(0.45));
        assert_eq!(k.colors["color0"], "#000000");
        assert_eq!(k.colors["background"], "#101010");
        assert!(!k.colors.contains_key("font_size"));
    }

    #[test]
    fn plan_groups() {
        let mut m = Mood::default();
        m.kde.colors = Some("Etcher".into());
        m.kde.font = Some("Noto Sans,11".into());
        m.kde.decoration_theme = Some("Breeze".into());
        m.wallpaper = Some(Wallpaper { plugin: "holy.ripple".into(), config: [("Clock".into(), "true".into())].into() });
        let p = plan(&m, Path::new("/c"));
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].len(), 2);
        assert_eq!(p[0][0], cmd(&["plasma-apply-colorscheme", "Etcher"]));
        assert_eq!(p[1].last(), Some(&cmd(&["qdbus6", "org.kde.KWin", "/KWin", "reconfigure"])));
        let Step::Run(a) = &p[2][0] else { panic!() };
        assert!(a[4].contains(r#"d.wallpaperPlugin = "holy.ripple""#));
        assert!(a[4].contains(r#"d.writeConfig("Clock", "true")"#));
    }

    #[test]
    fn accent_drop_before_scheme() {
        let mut m = Mood::default();
        m.kde.colors = Some("BreezeDark".into());
        m.kde.accent = Some(String::new());
        let p = plan(&m, Path::new("/c"));
        let Step::Run(a) = &p[0][0] else { panic!() };
        assert!(a.contains(&"--delete".to_string()));
        assert_eq!(p[0][1], cmd(&["plasma-apply-colorscheme", "BreezeDark"]));
        assert_eq!(p[0].len(), 2);
    }

    #[test]
    fn kitty_file() {
        let k = Kitty { opacity: Some(0.9), colors: [("background".into(), "#000000".into())].into() };
        let p = plan(&Mood { kitty: Some(k), ..Default::default() }, Path::new("/c"));
        let Step::Write(path, text) = &p[0][0] else { panic!() };
        assert_eq!(path, Path::new("/c/kitty/omg.conf"));
        assert!(text.contains("background_opacity 0.9\nbackground #000000\n"));
    }
}
