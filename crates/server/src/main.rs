use opendoe::{Server, already_running, asked_to_close, listen, wanted_port};

fn open_browser(url: &str) -> anyhow::Result<()> {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("cmd", &["/C", "start", "", url])
    } else if cfg!(target_os = "macos") {
        ("/usr/bin/open", &[url])
    } else {
        ("xdg-open", &[url])
    };
    let status = std::process::Command::new(program).args(args).status()?;
    anyhow::ensure!(status.success(), "{program} ended with {status}");
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let port = wanted_port();
    let open = std::env::args().any(|a| a == "--open");
    let listener = match listen(port).await {
        Ok(l) => l,
        Err(_) if open && already_running(port) => return open_browser(&format!("http://localhost:{port}")),
        Err(e) => anyhow::bail!("Port {port} could not be used: {e}. Close the program that uses it, or set OPENDOE_PORT to another number."),
    };
    let server = Server::new(listener, None)?;
    println!("openDOE is running at {}", server.url);
    println!("Studies are saved in {}", server.db.display());
    if open && let Err(e) = open_browser(&server.url) {
        eprintln!("The browser could not be opened: {e}");
    }
    let runs = server.runs();
    tokio::select! {
        r = server.serve() => r?,
        () = asked_to_close() => {}
    }
    runs.stop().await;
    Ok(())
}
