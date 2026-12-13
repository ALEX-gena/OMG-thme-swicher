// Nothing of omg stays running: systemd starts a short-lived "omg desk" for
// each switch. A unique instance name keeps a quick second switch from being
// merged into the run already going.
workspace.currentDesktopChanged.connect(() => {
    callDBus("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager",
             "StartUnit", "omg-desk@" + Date.now() + ".service", "replace");
});
