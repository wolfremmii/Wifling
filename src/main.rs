//! Wifling sends files between a computer and a phone over Wi-Fi. It starts a small web server
//! and shows a QR code with its address; the phone needs only a browser.

mod names;
mod network;
mod server;
mod share;
mod size;

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use qrcode::render::{svg, unicode::Dense1x2};
use qrcode::{EcLevel, QrCode};
use tokio::net::TcpListener;

const DEFAULT_PORT: u16 = 8787;

/// Send files between this computer and a phone over Wi-Fi.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Files and folders to offer to the phone
    files: Vec<PathBuf>,

    /// Folder for files from the phone [default: Wifling in your Downloads]
    #[arg(short, long, value_name = "FOLDER", conflicts_with = "send_only")]
    inbox: Option<PathBuf>,

    /// Do not accept files from the phone
    #[arg(long, requires = "files")]
    send_only: bool,

    /// Port to listen on [default: 8787, or any free port if it is taken]
    #[arg(short, long)]
    port: Option<u16>,

    /// Address of this computer, if the wrong one was chosen
    #[arg(long, value_name = "ADDRESS")]
    ip: Option<Ipv4Addr>,

    /// Show the QR code in this window instead of the browser
    #[arg(long)]
    no_browser: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
    let result = run(Args::parse()).await;
    if let Err(message) = &result {
        eprintln!("\n  {message}\n");
        wait_before_closing();
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run(args: Args) -> Result<(), String> {
    let mut sources = Vec::new();
    for path in &args.files {
        if !path.exists() {
            return Err(format!(
                "There is no file or folder named {}.",
                path.display()
            ));
        }
        sources.push(std::path::absolute(path).map_err(|error| error.to_string())?);
    }

    let inbox = if args.send_only {
        None
    } else {
        Some(inbox(args.inbox)?)
    };
    if let Some(inbox) = &inbox {
        server::remove_stale_uploads(inbox);
    }

    let mut addresses = network::candidates()
        .map_err(|error| format!("Could not read the network settings: {error}"))?;
    let ip = match args.ip {
        Some(ip) => ip,
        None if addresses.is_empty() => {
            return Err("This computer is not connected to a network. \
                        Connect it to the same Wi-Fi as the phone."
                .to_owned());
        }
        None => addresses[0].ip,
    };
    addresses.retain(|candidate| candidate.ip != ip);

    let listener = listen(ip, args.port).await?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let token = random_code().map_err(|error| error.to_string())?;
    let url = format!("http://{ip}:{port}/{token}/");

    let code =
        QrCode::with_error_correction_level(&url, EcLevel::M).map_err(|error| error.to_string())?;

    // The listener is already open, so the browser can connect before the server starts.
    let in_browser = !args.no_browser && open::that_detached(format!("{url}computer")).is_ok();
    if !in_browser {
        print_code(&code);
    }
    greet(&url, in_browser, &inbox, sources.len(), &addresses);

    let router = server::router(server::Settings {
        token,
        computer: computer_name(),
        address: url,
        code: code.render::<svg::Color>().build(),
        shared: share::Shared::new(sources),
        inbox,
    });

    // Returning from here drops unfinished uploads, and they delete their temporary files.
    tokio::select! {
        result = axum::serve(listener, router) => {
            result.map_err(|error| format!("The server stopped: {error}"))
        }
        _ = tokio::signal::ctrl_c() => {
            println!("\n  Stopped. The address no longer works.");
            Ok(())
        }
    }
}

fn inbox(chosen: Option<PathBuf>) -> Result<PathBuf, String> {
    let folder = match chosen {
        Some(folder) => folder,
        None => dirs::download_dir()
            .ok_or("Could not find your Downloads folder. Choose one with --inbox.")?
            .join("Wifling"),
    };
    if folder.exists() && !folder.is_dir() {
        return Err(format!("{} is not a folder.", folder.display()));
    }
    std::path::absolute(folder).map_err(|error| error.to_string())
}

/// Listens only on the chosen address, so the server is not visible in other networks.
async fn listen(ip: Ipv4Addr, port: Option<u16>) -> Result<TcpListener, String> {
    let first = TcpListener::bind((ip, port.unwrap_or(DEFAULT_PORT))).await;
    let result = match (first, port) {
        (Err(_), None) => TcpListener::bind((ip, 0)).await,
        (result, _) => result,
    };
    result.map_err(|error| match port {
        Some(port) => format!("Could not use {ip}:{port}: {error}"),
        None => format!("Could not use the address {ip}: {error}"),
    })
}

/// Draws the code with characters. How square it looks depends on the font of the terminal.
fn print_code(code: &QrCode) {
    let picture = code
        .render::<Dense1x2>()
        // Terminals are usually dark, so the light squares are the ones that get drawn.
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .build();
    println!("\n{picture}");
}

fn greet(
    url: &str,
    in_browser: bool,
    inbox: &Option<PathBuf>,
    shared: usize,
    others: &[network::Candidate],
) {
    if in_browser {
        println!("\n  Scan the QR code in your browser with your phone's camera.");
        println!("  If it did not open, go to {url}computer");
    } else {
        println!("\n  Scan the code with your phone's camera, or open {url}");
    }
    println!("  The phone must be on the same Wi-Fi.\n");
    if shared > 0 {
        println!(
            "  Sharing     {shared} {}",
            if shared == 1 { "item" } else { "items" }
        );
    }
    if let Some(inbox) = inbox {
        println!("  Saving to   {}", inbox.display());
    }
    if !others.is_empty() {
        let list: Vec<_> = others.iter().map(|other| other.ip.to_string()).collect();
        println!("  Page does not open? Try --ip with {}", list.join(" or "));
    }
    println!("  To stop     press Ctrl+C or close this window\n");
}

fn computer_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_else(|| "your computer".to_owned())
}

/// 16 characters, 80 random bits. Look-alike characters are left out in case someone types it.
fn random_code() -> io::Result<String> {
    const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(byte % 32)]))
        .collect())
}

/// When the program was started from Explorer, its window closes together with it, and nobody
/// would see the error.
fn wait_before_closing() {
    if owns_console() {
        eprintln!("  Press Enter to close this window.");
        let _ = io::stdin().read_line(&mut String::new());
    }
}

#[cfg(windows)]
fn owns_console() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleProcessList(processes: *mut u32, capacity: u32) -> u32;
    }
    let mut processes = [0; 2];
    // SAFETY: the pointer and the capacity describe the same array.
    let count = unsafe { GetConsoleProcessList(processes.as_mut_ptr(), 2) };
    count == 1
}

#[cfg(not(windows))]
fn owns_console() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_consistent() {
        use clap::CommandFactory;
        Args::command().debug_assert();
        assert!(Args::try_parse_from(["wifling", "--send-only"]).is_err());
        assert!(Args::try_parse_from(["wifling", "a.txt", "--send-only"]).is_ok());
    }

    #[test]
    fn codes_are_long_and_different() {
        let codes: std::collections::HashSet<_> =
            (0..100).map(|_| random_code().unwrap()).collect();
        assert_eq!(codes.len(), 100);
        assert!(codes.iter().all(|code| code.len() == 16));
    }
}
