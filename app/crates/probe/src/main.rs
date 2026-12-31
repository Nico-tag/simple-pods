//! `bud-probe`, handed out as "Simple-pods Lab": run it, follow the text, send back the log.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod guide;
#[cfg(windows)]
mod log;
#[cfg(any(windows, test))]
#[cfg(windows)]
mod pair;
#[cfg(any(windows, test))]
mod trace;

#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    // Handed out under the name "... ears.exe" it goes straight to that part: one double click.
    let name = std::env::current_exe().ok().and_then(|p| Some(p.file_stem()?.to_string_lossy().to_lowercase()));
    let ears = name.is_some_and(|n| n.ends_with("ears")).then(|| "e".to_owned());
    guide::run(args.iter().any(|a| a == "--demo"), args.into_iter().find(|a| !a.starts_with("--")).or(ears));
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The probe only does something on Windows.");
}
