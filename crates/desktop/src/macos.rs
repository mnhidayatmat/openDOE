use crate::desktop::Action;
use muda::accelerator::{Accelerator, CMD_OR_CTRL, Code};
use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem as Item, Submenu};
use std::os::unix::process::CommandExt;
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;

/// Starts the app again through a login shell, because apps started from the Finder don't get the PATH that has the user's solvers.
pub fn use_login_shell() {
    const MARK: &str = "OPENDOE_LOGIN_SHELL";
    let Ok(exe) = std::env::current_exe() else { return };
    if std::env::var_os(MARK).is_some() || !exe.to_string_lossy().contains(".app/Contents/MacOS/") {
        return;
    }
    let log = r#"mkdir -p "$HOME/Library/Logs"; exec "$0" >"$HOME/Library/Logs/openDOE.log" 2>&1"#;
    let home = dirs::home_dir().unwrap_or_else(|| "/".into());
    // Only returns if the shell could not start. Then the app goes on without it.
    let e = std::process::Command::new("/bin/zsh").args(["-lc", log]).arg(exe).env(MARK, "1").current_dir(home).exec();
    eprintln!("The login shell could not start: {e}");
}

/// Without an Edit menu, macOS gives the pages no copy and paste keys.
pub fn menu(proxy: &EventLoopProxy<Action>) -> anyhow::Result<Menu> {
    let key = |c| Some(Accelerator::new(CMD_OR_CTRL, c));
    let own = |id: &str, text: &str, c| MenuItem::with_id(id, text, true, key(c));
    let about = AboutMetadata { name: Some("openDOE".into()), version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
    let line = Item::separator;
    let menu = Menu::with_items(&[
        &Submenu::with_items("openDOE", true, &[
            &Item::about(Some("About openDOE"), Some(about)),
            &line(),
            &Item::services(None),
            &line(),
            &Item::hide(Some("Hide openDOE")),
            &Item::hide_others(None),
            &Item::show_all(None),
            &line(),
            &own("close", "Quit openDOE", Code::KeyQ),
        ])?,
        &Submenu::with_items("Edit", true, &[&Item::undo(None), &Item::redo(None), &line(), &Item::cut(None), &Item::copy(None), &Item::paste(None), &Item::select_all(None)])?,
        &Submenu::with_items("View", true, &[
            &own("zoom-reset", "Actual Size", Code::Digit0),
            &own("zoom-in", "Zoom In", Code::Equal),
            &own("zoom-out", "Zoom Out", Code::Minus),
            &line(),
            &Item::fullscreen(None),
        ])?,
        &Submenu::with_items("Window", true, &[&Item::minimize(None), &Item::maximize(None), &line(), &own("close-window", "Close Window", Code::KeyW)])?,
    ])?;
    menu.init_for_nsapp();
    let proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let action = match e.id().as_ref() {
            "close" | "close-window" => Action::Close,
            "zoom-reset" => Action::Zoom(None),
            "zoom-in" => Action::Zoom(Some(1.1)),
            "zoom-out" => Action::Zoom(Some(1.0 / 1.1)),
            _ => return,
        };
        let _ = proxy.send_event(action);
    })));
    Ok(menu)
}
