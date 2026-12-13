use std::process::Command;

const DEST: &[&str] = &["--session", "--dest", "org.kde.KWin", "--object-path", "/VirtualDesktopManager"];
const IFACE: &str = "org.kde.KWin.VirtualDesktopManager";

pub struct Desktop {
    pub id: String,
    pub name: String,
}

fn gdbus(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gdbus")
        .arg("call")
        .args(DEST)
        .args(args)
        .output()
        .map_err(|e| format!("gdbus: {e}"))?;
    if !out.status.success() {
        return Err(format!("gdbus: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn get(prop: &str) -> Result<String, String> {
    gdbus(&["--method", "org.freedesktop.DBus.Properties.Get", IFACE, prop])
}

// The strings of a GVariant text dump, in order. GLib quotes with ' unless
// the string has a ' in it, then with ".
fn quoted(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<(char, String)> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match &mut cur {
            None if c == '\'' || c == '"' => cur = Some((c, String::new())),
            None => {}
            Some((q, _)) if c == *q => out.extend(cur.take().map(|(_, s)| s)),
            Some((_, buf)) if c == '\\' => buf.extend(chars.next()),
            Some((_, buf)) => buf.push(c),
        }
    }
    out
}

pub fn current() -> Result<String, String> {
    quoted(&get("current")?).into_iter().next().ok_or_else(|| "no current desktop".into())
}

pub fn list() -> Result<Vec<Desktop>, String> {
    Ok(parse_list(&get("desktops")?))
}

fn parse_list(text: &str) -> Vec<Desktop> {
    let q = quoted(text);
    q.as_chunks::<2>()
        .0
        .iter()
        .map(|[id, name]| Desktop { id: id.clone(), name: name.clone() })
        .collect()
}

// Adds a desktop at the end and returns its id.
pub fn create(name: &str) -> Result<String, String> {
    let before = list()?;
    gdbus(&["--method", &format!("{IFACE}.createDesktop"), &before.len().to_string(), name])?;
    list()?
        .into_iter()
        .find(|d| !before.iter().any(|b| b.id == d.id))
        .map(|d| d.id)
        .ok_or_else(|| "KWin did not add a desktop".into())
}

pub fn switch(id: &str) -> Result<(), String> {
    // ids are uuids, nothing in them needs escaping
    gdbus(&["--method", "org.freedesktop.DBus.Properties.Set", IFACE, "current", &format!("<'{id}'>")]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktops_from_gvariant() {
        let text = "(<[(uint32 0, '32e1-a', 'デスクトップ 1'), (1, '507c-b', \"it's 2\")]>,)\n";
        let d = parse_list(text);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].id, "32e1-a");
        assert_eq!(d[0].name, "デスクトップ 1");
        assert_eq!(d[1].name, "it's 2");
        assert_eq!(quoted("(<'abc'>,)"), vec!["abc"]);
    }
}
