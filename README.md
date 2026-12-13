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

In the picker:

    Left/Right, h/l, wheel   choose
    Enter, click             apply and close
    Space                    apply and keep it open
    Ctrl+Z                   undo
    Ctrl+S                   save what is on screen
    Esc                      close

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

## Limits

- The wallpaper is read from the first screen and written to every screen.
- Undo cannot remove a wallpaper key that was not set before the apply.
