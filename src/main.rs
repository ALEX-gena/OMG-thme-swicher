mod desk;
mod ini;
mod kde;
mod mood;
mod sched;
mod store;
mod ui;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::exit;
use std::time::Instant;
use store::{Done, Store};

const USAGE: &str = "usage: omg [ui | list | current | apply NAME | save NAME | undo | new | delete NAME | rename OLD NEW | desk | tick | timer]";

fn report(name: &str, (n, note): Done, t: Instant) {
    if let Some(note) = note {
        eprintln!("omg: {note}");
    }
    if n == 0 {
        println!("{name}: already on screen");
    } else {
        println!("{name}: {n} changed in {} ms", t.elapsed().as_millis());
    }
}

fn warn(note: Option<String>) {
    if let Some(n) = note {
        eprintln!("omg: {n}");
    }
}

// Writes the timer for schedule.toml next to the other user units.
fn timer(store: &Store) -> Result<(), String> {
    let times = store.schedule().times;
    if times.is_empty() {
        return Err("no times in ~/.config/omg/schedule.toml".into());
    }
    let dir = store.config.join("systemd/user");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path: PathBuf = dir.join("omg-tick.timer");
    fs::write(&path, sched::timer(&times)).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("wrote {}\nnow run: systemctl --user daemon-reload && systemctl --user enable --now omg-tick.timer", path.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let store = Store::new();
    let t = Instant::now();
    let res = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["ui"] => ui::run(&store),
        ["list"] => {
            store.names().iter().for_each(|n| println!("{n}"));
            Ok(())
        }
        ["current"] => toml::to_string(&store.current()).map(|s| print!("{s}")).map_err(|e| e.to_string()),
        ["apply", name] => store.apply_named(name).map(|d| report(name, d, t)),
        ["save", name] => store.save(name).map(|_| println!("saved {name}")),
        ["undo"] => store.undo().map(|d| report("undo", d, t)),
        ["new"] => store.new_desktop().map(|n| println!("new desktop with {n}")),
        ["delete", name] => store.delete(name).map(warn),
        ["rename", old, new] => store.rename(old, new).map(warn),
        ["desk"] => store.desk().map(|d| report("desk", d, t)),
        ["tick"] => store.tick().map(|d| report("tick", d, t)),
        ["timer"] => timer(&store),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = res {
        eprintln!("omg: {e}");
        exit(1);
    }
}
