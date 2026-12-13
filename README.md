# OMG Theme Switcher

Switches the wallpaper, KDE Plasma 6 look and kitty colors together. Each set
is a "mood" saved from what is on screen, and picking one changes only what
differs, with the steps run in parallel.

## Build

    cargo build --release
    install -Dm755 target/release/omg ~/.local/bin/omg
    sed "s|^Exec=omg|Exec=$HOME/.local/bin/omg|" omg.desktop > ~/.local/share/applications/omg.desktop

The sed is only needed when `~/.local/bin` is not in the session's PATH.

Needs `qml6` (qt6-declarative) for the window and the usual Plasma tools
(`plasma-apply-*`, `kwriteconfig6`, `qdbus6`).

For kitty colors, add this as the last line of `~/.config/kitty/kitty.conf`:

    include omg.conf

## Usage

    omg              open the picker, or close it when it is open
    omg save night   save what is on screen as "night"
    omg apply night
    omg undo         go back to before the last apply
    omg list
    omg current      print what is on screen
    omg reset        keep this look and start over from KDE's defaults
    omg rename OLD NEW
    omg delete NAME

In the picker:

    Left/Right, h/l, wheel   choose
    Enter, click             apply and close
    Space                    apply and keep it open
    Ctrl+Z                   undo
    Ctrl+S                   save what is on screen
    F2                       rename
    Delete twice             delete
    Esc                      close

The "+" card at the end does the same as `omg reset`.

To open it with a key, add the application in System Settings > Keyboard >
Shortcuts > Add New > Application and set e.g. Ctrl+Meta+O.

Moods live in `~/.config/omg/moods/NAME.toml` and can be edited by hand. Any
part may be left out and is then not touched:

    preview = "/path/to/thumbnail.png"

    [wallpaper]
    plugin = "org.kde.image"
    [wallpaper.config]
    Image = "file:///home/me/Pictures/night.png"

    [kde]
    colors = "BreezeDark"
    accent = "#3daee9"
    plasma = "breeze-dark"
    decoration = "org.kde.breeze"
    decoration_theme = "Breeze"
    icons = "breeze-dark"
    cursor = "breeze_cursors"
    font = "Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"

    [kitty]
    opacity = 0.9
    [kitty.colors]
    background = "#141618"
    foreground = "#fcfcfc"

`[wallpaper]` works with any wallpaper plugin; `config` is that plugin's
General group. `accent = ""` means the color scheme's own accent. A mood
saved by omg also has `layout = "..."`, the key of its saved panel layout;
leave it as it is or remove it.

## Starting over

`omg reset` (or "+") first saves what is on screen, panels and widgets
included, under the mood it matches or a new "自動 ..." one. Then plasmashell
is stopped, its layout files are moved aside and it is started again, so KDE
builds its default panels and desktop; the blank look goes on top: dark
Breeze and a plain color wallpaper. Put a mood in `~/.config/omg/blank.toml`
to start from something else. The new start is saved as "まっさら ...".

A mood saved by omg knows its panel layout (kept in `~/.config/omg/layouts/`).
Picking a mood with another layout restarts plasmashell with that layout,
which takes a few seconds; moods with the same layout switch at once. Changes
made to the panels are kept for the layout that was on screen. Undo right
after a reset brings the old panels back. Moods without `layout` (saved by
older versions, or written by hand) get the first layout omg saved, whose key
is in `~/.local/state/omg/base`. Saved
layouts are never deleted, not even with their mood.

In the picker "+" asks for a second Enter before it starts over.

## Schedule

`~/.config/omg/schedule.toml`:

    [times]
    "07:00" = "day"
    "19:30" = "night"

The latest time that has passed wins. `omg timer` writes a systemd timer for
these times, which runs `omg tick` only then:

    cp dist/omg-tick.service ~/.config/systemd/user/
    omg timer
    systemctl --user daemon-reload
    systemctl --user enable --now omg-tick.timer

Run `omg timer` again after changing the times. The schedule changes the
look only, never the panels.

## Limits

- The wallpaper is read from the first screen and written to every screen.
- Undo cannot remove a wallpaper key that was not set before the apply.
