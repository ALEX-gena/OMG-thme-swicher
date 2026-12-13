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
    omg new          keep this look and open a new desktop with a blank one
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

The "+" card at the end keeps what is on screen (under the mood it matches,
or a new "自動 ..." one) and opens a new virtual desktop that starts from a
blank look: dark Breeze and a plain color wallpaper. Put a mood in
`~/.config/omg/blank.toml` to start from something else.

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
General group. `accent = ""` means the color scheme's own accent.

## A look per desktop

A desktop picked up by "+" keeps its own mood: leaving it saves what is on
screen into that mood, entering it applies the mood again. Picking a mood in
the picker while on such a desktop moves the desktop to that mood. Desktops
without a mood are left alone, or follow the schedule.

Nothing stays running for this. A KWin script asks systemd to start a short
`omg desk` on every switch:

    cp dist/omg-desk@.service dist/omg-tick.service ~/.config/systemd/user/
    systemctl --user daemon-reload
    kpackagetool6 --type KWin/Script --install dist/kwin/omg-desk
    kwriteconfig6 --file kwinrc --group Plugins --key omg-deskEnabled true
    qdbus6 org.kde.KWin /KWin reconfigure

Desktops with different color schemes repaint every app on each switch, which
takes a moment; desktops that differ only in wallpaper switch quickly.

## Schedule

`~/.config/omg/schedule.toml`:

    [times]
    "07:00" = "day"
    "19:30" = "night"

The latest time that has passed wins. `omg timer` writes a systemd timer for
these times, which runs `omg tick` only then:

    omg timer
    systemctl --user daemon-reload
    systemctl --user enable --now omg-tick.timer

Run `omg timer` again after changing the times.

## Limits

- The wallpaper is read from the first screen and written to every screen.
- Undo cannot remove a wallpaper key that was not set before the apply.
