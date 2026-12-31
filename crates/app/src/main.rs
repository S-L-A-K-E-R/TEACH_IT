#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    teach_it::windows::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "{} runs on Windows for now. Linux and macOS will come later.",
        teach_it::brand::NAME
    );
}
