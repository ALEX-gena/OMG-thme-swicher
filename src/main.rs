mod ini;
mod kde;
mod mood;
mod store;
mod ui;

use std::env;
use std::process::exit;
use std::time::Instant;
use store::Store;

const USAGE: &str = "usage: omg [ui | list | current | apply NAME | save NAME | undo]";

fn report(name: &str, (n, note): (usize, Option<String>), t: Instant) {
    if let Some(note) = note {
        eprintln!("omg: {note}");
    }
    if n == 0 {
        println!("{name}: already on screen");
    } else {
        println!("{name}: {n} changed in {} ms", t.elapsed().as_millis());
    }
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
        ["apply", name] => store.load(name).and_then(|m| store.apply(&m)).map(|n| report(name, n, t)),
        ["save", name] => store.save(name).map(|_| println!("saved {name}")),
        ["undo"] => store.undo().map(|n| report("undo", n, t)),
        _ => Err(USAGE.to_string()),
    };
    if let Err(e) = res {
        eprintln!("omg: {e}");
        exit(1);
    }
}
