use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Mood {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wallpaper: Option<Wallpaper>,
    #[serde(skip_serializing_if = "Kde::is_empty")]
    pub kde: Kde,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kitty: Option<Kitty>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Wallpaper {
    pub plugin: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub config: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Kde {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plasma: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decoration: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decoration_theme: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icons: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Kitty {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, String>,
}

impl Kde {
    fn fields(&self) -> [&Option<String>; 8] {
        [
            &self.colors,
            &self.accent,
            &self.plasma,
            &self.decoration,
            &self.decoration_theme,
            &self.icons,
            &self.cursor,
            &self.font,
        ]
    }

    fn fields_mut(&mut self) -> [&mut Option<String>; 8] {
        [
            &mut self.colors,
            &mut self.accent,
            &mut self.plasma,
            &mut self.decoration,
            &mut self.decoration_theme,
            &mut self.icons,
            &mut self.cursor,
            &mut self.font,
        ]
    }

    pub fn is_empty(&self) -> bool {
        self.fields().iter().all(|f| f.is_none())
    }
}

impl Wallpaper {
    // Plasma keeps every key it ever wrote, so a mood that names fewer keys
    // still matches.
    fn within(&self, cur: &Wallpaper) -> bool {
        self.plugin == cur.plugin && self.config.iter().all(|(k, v)| cur.config.get(k) == Some(v))
    }
}

impl Mood {
    pub fn is_empty(&self) -> bool {
        self.wallpaper.is_none() && self.kde.is_empty() && self.kitty.is_none()
    }

    pub fn count(&self) -> usize {
        self.wallpaper.is_some() as usize
            + self.kitty.is_some() as usize
            + self.kde.fields().iter().filter(|f| f.is_some()).count()
    }

    // The part of self that differs from cur.
    pub fn changes(&self, cur: &Mood) -> Mood {
        let mut out = Mood::default();
        if let Some(w) = &self.wallpaper
            && !cur.wallpaper.as_ref().is_some_and(|c| w.within(c))
        {
            out.wallpaper = Some(w.clone());
        }
        for ((o, w), c) in out.kde.fields_mut().into_iter().zip(self.kde.fields()).zip(cur.kde.fields()) {
            if w.is_some() && w != c {
                o.clone_from(w);
            }
        }
        // The scheme and the accent always go together: applying a scheme
        // retints it with the accent, and dropping the accent needs the
        // scheme applied again. Undo then has both old values too.
        if out.kde.colors.is_some() || out.kde.accent.is_some() {
            out.kde.colors = self.kde.colors.clone().or_else(|| cur.kde.colors.clone());
            out.kde.accent = self.kde.accent.clone().or_else(|| cur.kde.accent.clone());
        }
        if let Some(k) = &self.kitty
            && cur.kitty.as_ref() != Some(k)
        {
            let c = cur.kitty.clone().unwrap_or_default();
            if k.opacity.is_some_and(|o| Some(o) != c.opacity)
                || k.colors.iter().any(|(n, v)| c.colors.get(n) != Some(v))
            {
                out.kitty = Some(k.clone());
            }
        }
        out
    }

    // cur, cut down to the fields self sets. Applying it undoes self.
    pub fn mask(&self, cur: &Mood) -> Mood {
        let mut out = Mood::default();
        if self.wallpaper.is_some() {
            out.wallpaper.clone_from(&cur.wallpaper);
        }
        for ((o, s), c) in out.kde.fields_mut().into_iter().zip(self.kde.fields()).zip(cur.kde.fields()) {
            if s.is_some() {
                o.clone_from(c);
            }
        }
        if self.kitty.is_some() {
            out.kitty.clone_from(&cur.kitty);
        }
        out
    }

    // self with the values on screen for the fields it already has. A hand
    // written mood that names three things stays at three things. kitty is
    // only taken when omg.conf is in use, otherwise look has kitty.conf's.
    pub fn refresh(&self, look: &Mood, kitty: bool) -> Mood {
        let mut out = self.clone();
        if out.wallpaper.is_some() {
            out.wallpaper.clone_from(&look.wallpaper);
        }
        for (o, l) in out.kde.fields_mut().into_iter().zip(look.kde.fields()) {
            if o.is_some() && l.is_some() {
                o.clone_from(l);
            }
        }
        if kitty && out.kitty.is_some() {
            out.kitty.clone_from(&look.kitty);
        }
        out
    }

    pub fn same_look(&self, other: &Mood) -> bool {
        let strip = |m: &Mood| Mood { preview: None, ..m.clone() };
        strip(self) == strip(other)
    }

    // Fields set in older replace ours. Used when an apply failed half way, so
    // retrying it does not lose the values from before the first try.
    pub fn keep_older(&mut self, older: &Mood) {
        if older.wallpaper.is_some() {
            self.wallpaper.clone_from(&older.wallpaper);
        }
        for (s, o) in self.kde.fields_mut().into_iter().zip(older.kde.fields()) {
            if o.is_some() {
                s.clone_from(o);
            }
        }
        if older.kitty.is_some() {
            self.kitty.clone_from(&older.kitty);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(plugin: &str, kv: &[(&str, &str)]) -> Option<Wallpaper> {
        Some(Wallpaper {
            plugin: plugin.into(),
            config: kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        })
    }

    #[test]
    fn only_differences() {
        let mut cur = Mood::default();
        cur.kde.colors = Some("BreezeDark".into());
        cur.kde.icons = Some("breeze".into());
        cur.wallpaper = wp("org.kde.image", &[("Image", "file:///a.png"), ("FillMode", "2")]);

        let mut want = Mood::default();
        want.kde.colors = Some("BreezeDark".into());
        want.kde.icons = Some("breeze-dark".into());
        want.wallpaper = wp("org.kde.image", &[("Image", "file:///a.png")]);

        let ch = want.changes(&cur);
        assert_eq!(ch.kde.icons.as_deref(), Some("breeze-dark"));
        assert!(ch.kde.colors.is_none());
        assert!(ch.wallpaper.is_none());
        assert_eq!(ch.count(), 1);
    }

    #[test]
    fn accent_follows_scheme() {
        let mut cur = Mood::default();
        cur.kde.colors = Some("BreezeDark".into());
        cur.kde.accent = Some("#3daee9".into());
        let mut want = Mood::default();
        want.kde.colors = Some("BreezeLight".into());
        want.kde.accent = Some("#3daee9".into());
        assert_eq!(want.changes(&cur).kde.accent.as_deref(), Some("#3daee9"));
    }

    #[test]
    fn accent_brings_scheme_and_undo_has_both() {
        let mut cur = Mood::default();
        cur.kde.colors = Some("BreezeDark".into());
        cur.kde.accent = Some(String::new());
        let mut want = Mood::default();
        want.kde.accent = Some("#e93d58".into());
        let ch = want.changes(&cur);
        assert_eq!(ch.kde.colors.as_deref(), Some("BreezeDark"));
        let undo = ch.mask(&cur);
        assert_eq!(undo.kde.accent.as_deref(), Some(""));
        assert_eq!(undo.kde.colors.as_deref(), Some("BreezeDark"));
    }

    #[test]
    fn refresh_keeps_shape() {
        let mut old = mood_with_colors("A");
        old.preview = Some("/p.png".into());
        old.kitty = Some(Kitty { opacity: Some(0.9), ..Default::default() });
        let mut look = mood_with_colors("B");
        look.kde.font = Some("Noto Sans,11".into());
        look.kitty = Some(Kitty { opacity: Some(0.45), ..Default::default() });
        let r = old.refresh(&look, false);
        assert_eq!(r.kde.colors.as_deref(), Some("B"));
        assert!(r.kde.font.is_none());
        assert_eq!(r.kitty.as_ref().unwrap().opacity, Some(0.9));
        assert_eq!(r.preview.as_deref(), Some("/p.png"));
        assert_eq!(old.refresh(&look, true).kitty.unwrap().opacity, Some(0.45));
        assert!(!old.same_look(&look));
        assert!(mood_with_colors("B").same_look(&Mood { preview: Some("/x".into()), ..mood_with_colors("B") }));
    }

    fn mood_with_colors(c: &str) -> Mood {
        let mut m = Mood::default();
        m.kde.colors = Some(c.into());
        m
    }

    #[test]
    fn older_values_win() {
        let mut first = Mood::default();
        first.kde.colors = Some("BreezeDark".into());
        first.kde.icons = Some("breeze-dark".into());
        let mut retry = Mood::default();
        retry.kde.colors = Some("Etcher".into());
        retry.wallpaper = wp("org.kde.image", &[]);
        retry.keep_older(&first);
        assert_eq!(retry.kde.colors.as_deref(), Some("BreezeDark"));
        assert_eq!(retry.kde.icons.as_deref(), Some("breeze-dark"));
        assert!(retry.wallpaper.is_some());
    }

    #[test]
    fn kitty_subset_matches() {
        let mut cur = Kitty { opacity: Some(0.45), ..Default::default() };
        cur.colors.insert("background".into(), "#141618".into());
        cur.colors.insert("foreground".into(), "#fcfcfc".into());
        let mut want = Kitty::default();
        want.colors.insert("background".into(), "#141618".into());
        let c = Mood { kitty: Some(cur), ..Default::default() };
        let w = Mood { kitty: Some(want), ..Default::default() };
        assert!(w.changes(&c).is_empty());
    }

    #[test]
    fn mask_keeps_set_fields() {
        let mut cur = Mood::default();
        cur.kde.cursor = Some("breeze_cursors".into());
        cur.kde.font = Some("Noto Sans,10".into());
        cur.wallpaper = wp("holy.wallpaper", &[]);
        let mut ch = Mood::default();
        ch.kde.cursor = Some("Oxygen_White".into());
        let undo = ch.mask(&cur);
        assert_eq!(undo.kde.cursor.as_deref(), Some("breeze_cursors"));
        assert!(undo.kde.font.is_none());
        assert!(undo.wallpaper.is_none());
    }

    #[test]
    fn toml_round_trip() {
        let mut m = Mood::default();
        m.kde.colors = Some("Etcher".into());
        m.wallpaper = wp("org.kde.image", &[("Image", "file:///x.png")]);
        m.kitty = Some(Kitty { opacity: Some(0.8), colors: [("color0".into(), "#000000".into())].into() });
        let text = toml::to_string(&m).unwrap();
        assert_eq!(toml::from_str::<Mood>(&text).unwrap(), m);
    }
}
