//! The window of the desktop app. The pages come from the openDOE server inside the same program.

use anyhow::{Context, bail};
use opendoe::{Runs, Server, Shell, listen, show_running, wanted_port};
use rfd::{AsyncFileDialog, AsyncMessageDialog, MessageButtons, MessageDialogResult, MessageLevel};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

type Saved = Result<Option<PathBuf>, String>;

pub enum Action {
    Show,
    Save { name: String, data: Vec<u8>, reply: oneshot::Sender<Saved> },
    /// The user wants to quit.
    #[cfg_attr(windows, allow(dead_code))]
    Close,
    /// The answer to "Quit?" while simulations run.
    Confirmed(bool),
    /// The page wrote its last changes (true) or failed to.
    Flushed(bool),
    #[cfg_attr(windows, allow(dead_code))]
    Zoom(Option<f64>),
    #[cfg_attr(windows, allow(dead_code))]
    Quit,
    ServerEnded(String),
}

struct Desktop(EventLoopProxy<Action>);

impl Shell for Desktop {
    fn show(&self) {
        let _ = self.0.send_event(Action::Show);
    }
    fn save(&self, name: String, data: Vec<u8>) -> oneshot::Receiver<Saved> {
        let (reply, receive) = oneshot::channel();
        let _ = self.0.send_event(Action::Save { name, data, reply });
        receive
    }
}

/// Tells the pages that saving goes through the app.
const SETUP: &str = "window.opendoeDesktop = true;";
const FLUSH: &str = "(async () => { let ok = true; try { if (window.opendoeFlush) ok = await window.opendoeFlush(); } catch { ok = false; } window.ipc.postMessage(ok ? 'flushed' : 'unsaved'); })();";

pub fn run() -> anyhow::Result<()> {
    let runtime = Runtime::new()?;
    let port = wanted_port();
    let listener = match runtime.block_on(listen(port)) {
        Ok(l) => l,
        Err(_) if show_running(port) => return Ok(()),
        // Two servers must not work on the same studies and simulations.
        Err(_) if opendoe::already_running(port) => bail!("openDOE is already running in a terminal or browser. Quit it, then start the app again."),
        // Another program has the port. The window finds the server under any number.
        Err(_) => runtime.block_on(listen(0)).context("No network port is free")?,
    };

    let event_loop = EventLoopBuilder::<Action>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let server = Server::new(listener, Some(Arc::new(Desktop(proxy.clone()))))?;
    let (url, runs) = (server.url.clone(), server.runs());
    let ended = proxy.clone();
    runtime.spawn(async move {
        let why = server.serve().await.err().map_or_else(|| "The server ended.".into(), |e| e.to_string());
        let _ = ended.send_event(Action::ServerEnded(why));
    });
    #[cfg(unix)]
    {
        let asked = proxy.clone();
        runtime.spawn(async move {
            opendoe::asked_to_close().await;
            let _ = asked.send_event(Action::Quit);
        });
    }

    #[cfg(target_os = "macos")]
    let _menu = crate::macos::menu(&proxy)?;
    // Leaves room for the title bar and the taskbar on small screens.
    let screen = event_loop.primary_monitor().map_or(LogicalSize::new(1440.0, 1000.0), |m| m.size().to_logical::<f64>(m.scale_factor()));
    let size = LogicalSize::new((screen.width - 40.0).clamp(760.0, 1280.0), (screen.height - 120.0).clamp(520.0, 840.0));
    let window = WindowBuilder::new().with_title("openDOE").with_inner_size(size).with_min_inner_size(LogicalSize::new(760.0, 520.0));
    #[cfg(windows)]
    let window = {
        use tao::platform::windows::IconExtWindows;
        window.with_window_icon(tao::window::Icon::from_resource(1, None).ok())
    };
    let window = window.build(&event_loop)?;
    #[cfg(windows)]
    if let Some(m) = window.current_monitor() {
        let (all, own) = (m.size(), window.outer_size());
        let middle = |all: u32, own: u32| all.saturating_sub(own) as i32 / 2;
        // A little above the middle, because of the taskbar.
        window.set_outer_position(tao::dpi::PhysicalPosition::new(m.position().x + middle(all.width, own.width), m.position().y + middle(all.height, own.height) / 2));
    }
    let mut context = WebContext::new(dirs::data_local_dir().map(|d| d.join("openDOE").join("webview")));
    let webview = open_page(&window, &mut context, &url, proxy.clone())?;
    let mut app = App { window, webview, runtime, runs, proxy, closing: None, asking: false, zoom: 1.0 };

    event_loop.run(move |event, _, flow| {
        // The page gets a few seconds to save. A page that hangs must not keep the app open.
        if app.closing.is_some_and(|t| t <= Instant::now()) {
            app.closing = None;
            *flow = ControlFlow::Exit;
            return;
        }
        *flow = app.closing.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
        match event {
            Event::NewEvents(StartCause::Init) => app.show(),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.close(),
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => app.show(),
            Event::UserEvent(action) => {
                if app.act(action) {
                    *flow = ControlFlow::Exit;
                } else if let Some(t) = app.closing {
                    *flow = ControlFlow::WaitUntil(t);
                }
            }
            // Also reached when the system asks the app to quit, for example from the Dock.
            Event::LoopDestroyed => app.runtime.block_on(app.runs.stop()),
            _ => {}
        }
    })
}

fn open_page(window: &Window, context: &mut WebContext, url: &str, proxy: EventLoopProxy<Action>) -> anyhow::Result<WebView> {
    let own = format!("{url}/");
    let page = WebViewBuilder::new_with_web_context(context)
        .with_url(&own)
        .with_initialization_script(SETUP)
        .with_hotkeys_zoom(true)
        .with_ipc_handler(move |r| {
            let _ = match r.body().as_str() {
                "flushed" => proxy.send_event(Action::Flushed(true)),
                "unsaved" => proxy.send_event(Action::Flushed(false)),
                _ => Ok(()),
            };
        })
        .with_navigation_handler(move |to| to.starts_with(&own) || to == "about:blank")
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build(window);
    if cfg!(windows) { page.context("The page could not be shown. Install the Microsoft Edge WebView2 Runtime from https://developer.microsoft.com/microsoft-edge/webview2 and try again") } else { page.context("The page could not be shown") }
}

struct App {
    window: Window,
    webview: WebView,
    runtime: Runtime,
    runs: Runs,
    proxy: EventLoopProxy<Action>,
    /// When to quit even if the page doesn't answer.
    closing: Option<Instant>,
    /// A question about quitting is on the screen.
    asking: bool,
    zoom: f64,
}

impl App {
    fn show(&self) {
        self.window.set_minimized(false);
        self.window.set_visible(true);
        self.window.set_focus();
        let _ = self.webview.focus();
    }

    fn close(&mut self) {
        if self.asking || self.closing.is_some() {
            return;
        }
        if self.runs.busy() {
            self.ask("Simulations are still running", "Quit and stop them? Finished cases are kept.", "Keep running", Action::Confirmed);
        } else {
            self.flush();
        }
    }

    fn flush(&mut self) {
        self.closing = Some(Instant::now() + Duration::from_secs(5));
        if self.webview.evaluate_script(FLUSH).is_err() {
            let _ = self.proxy.send_event(Action::Flushed(true));
        }
    }

    /// Asks whether to quit, and sends the answer back as an action.
    fn ask(&mut self, title: &str, text: &str, stay: &str, answer: fn(bool) -> Action) {
        self.asking = true;
        self.show();
        let dialog = AsyncMessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title(title)
            .set_description(text)
            .set_buttons(MessageButtons::OkCancelCustom("Quit".into(), stay.into()))
            .set_parent(&self.window)
            .show();
        let proxy = self.proxy.clone();
        self.runtime.spawn(async move {
            let quit = match dialog.await {
                MessageDialogResult::Ok => true,
                MessageDialogResult::Custom(b) => b == "Quit",
                _ => false,
            };
            let _ = proxy.send_event(answer(quit));
        });
    }

    fn save(&self, name: String, data: Vec<u8>, reply: oneshot::Sender<Saved>) {
        let mut dialog = AsyncFileDialog::new().set_parent(&self.window).set_file_name(&name);
        if let Some((_, ext)) = name.rsplit_once('.') {
            dialog = dialog.add_filter(ext.to_uppercase(), &[ext]);
        }
        let chosen = dialog.save_file();
        self.runtime.spawn(async move {
            let saved = match chosen.await {
                None => Ok(None),
                Some(file) => {
                    let path = file.path().to_path_buf();
                    let to = path.clone();
                    match tokio::task::spawn_blocking(move || std::fs::write(to, data)).await {
                        Ok(Ok(())) => Ok(Some(path)),
                        Ok(Err(e)) => Err(format!("{} could not be saved: {e}", path.display())),
                        Err(_) => Err("The file could not be saved.".into()),
                    }
                }
            };
            let _ = reply.send(saved);
        });
    }

    /// Returns true when the app has to end.
    fn act(&mut self, action: Action) -> bool {
        match action {
            Action::Show => self.show(),
            Action::Save { name, data, reply } => self.save(name, data, reply),
            Action::Close => self.close(),
            Action::Confirmed(quit) => {
                self.asking = false;
                if quit {
                    self.flush();
                }
            }
            Action::Flushed(true) => return self.closing.is_some(),
            Action::Flushed(false) => {
                if self.closing.take().is_some() {
                    self.ask("The last changes could not be saved", "Quit anyway? They will be lost.", "Keep openDOE open", |quit| if quit { Action::Quit } else { Action::Confirmed(false) });
                }
            }
            Action::Zoom(step) => {
                self.zoom = step.map_or(1.0, |s| (self.zoom * s).clamp(0.5, 3.0));
                let _ = self.webview.zoom(self.zoom);
            }
            Action::Quit => return true,
            Action::ServerEnded(why) => {
                eprintln!("{why}");
                rfd::MessageDialog::new().set_level(MessageLevel::Error).set_title("openDOE stopped").set_description(why).show();
                return true;
            }
        }
        false
    }
}
