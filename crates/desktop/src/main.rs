#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "macos"))]
mod desktop;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    #[cfg(target_os = "macos")]
    macos::use_login_shell();
    if let Err(e) = desktop::run() {
        eprintln!("{e:#}");
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("openDOE could not start").set_description(format!("{e:#}")).show();
        std::process::exit(1);
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("The desktop app is for macOS and Windows. Start opendoe instead and open http://localhost:4870.");
    std::process::exit(1);
}
