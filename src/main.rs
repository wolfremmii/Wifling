//! Wifling sends files between a computer and a phone over Wi-Fi. It starts a small web server
//! and shows a QR code with its address; the phone needs only a browser.

mod locale;
mod names;
mod network;
mod server;
mod share;

use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use locale::{Text, fill};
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

    /// Language of the window and the pages [default: the language of each device]
    #[arg(long, value_enum)]
    lang: Option<locale::Language>,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    let text = locale::text(args.lang);
    let result = run(args, text).await;
    if let Err(message) = &result {
        eprintln!("\n  {message}\n");
        wait_before_closing(text);
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run(args: Args, text: &'static Text) -> Result<(), String> {
    let mut sources = Vec::new();
    for path in &args.files {
        if !path.exists() {
            return Err(fill(text.no_such_file, &[&path.display()]));
        }
        sources.push(std::path::absolute(path).map_err(|error| error.to_string())?);
    }

    let inbox = if args.send_only {
        None
    } else {
        Some(inbox(args.inbox, text)?)
    };
    if let Some(inbox) = &inbox {
        server::remove_stale_uploads(inbox);
    }

    let mut addresses =
        network::candidates().map_err(|error| fill(text.network_unreadable, &[&error]))?;
    let ip = match args.ip {
        Some(ip) => ip,
        None if addresses.is_empty() => {
            return Err(text.no_network.to_owned());
        }
        None => addresses[0].ip,
    };
    addresses.retain(|candidate| candidate.ip != ip);

    let listener = listen(ip, args.port, text).await?;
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
    greet(text, &url, in_browser, &inbox, sources.len(), &addresses);

    let router = server::router(server::Settings {
        token,
        text,
        phone_language: args.lang.map_or("", |_| text.code),
        computer: computer_name(),
        address: url,
        code: code.render::<svg::Color>().build(),
        shared: share::Shared::new(sources),
        inbox,
    });

    // Returning from here drops unfinished uploads, and they delete their temporary files.
    tokio::select! {
        result = axum::serve(listener, router) => {
            result.map_err(|error| fill(text.server_stopped, &[&error]))
        }
        _ = tokio::signal::ctrl_c() => {
            println!("\n  {}", text.stopped);
            Ok(())
        }
    }
}

fn inbox(chosen: Option<PathBuf>, text: &Text) -> Result<PathBuf, String> {
    let folder = match chosen {
        Some(folder) => folder,
        None => dirs::download_dir()
            .ok_or(text.no_downloads)?
            .join("Wifling"),
    };
    if folder.exists() && !folder.is_dir() {
        return Err(fill(text.not_a_folder, &[&folder.display()]));
    }
    std::path::absolute(folder).map_err(|error| error.to_string())
}

/// Listens only on the chosen address, so the server is not visible in other networks.
async fn listen(ip: Ipv4Addr, port: Option<u16>, text: &Text) -> Result<TcpListener, String> {
    let first = TcpListener::bind((ip, port.unwrap_or(DEFAULT_PORT))).await;
    let result = match (first, port) {
        (Err(_), None) => TcpListener::bind((ip, 0)).await,
        (result, _) => result,
    };
    result.map_err(|error| match port {
        Some(port) => fill(text.address_unusable, &[&format!("{ip}:{port}"), &error]),
        None => fill(text.address_unusable, &[&ip, &error]),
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
    text: &Text,
    url: &str,
    in_browser: bool,
    inbox: &Option<PathBuf>,
    shared: usize,
    others: &[network::Candidate],
) {
    if in_browser {
        println!("\n  {}", text.scan_in_browser);
        let page = format!("{url}computer");
        println!("  {}", fill(text.if_not_opened, &[&page]));
    } else {
        println!("\n  {}", fill(text.scan_here, &[&url]));
    }
    println!("  {}\n", text.same_wifi);
    if shared > 0 {
        locale::row(text.sharing, &(text.items)(shared));
    }
    if let Some(inbox) = inbox {
        locale::row(text.saving_to, &inbox.display());
    }
    if !others.is_empty() {
        let list: Vec<_> = others.iter().map(|other| other.ip.to_string()).collect();
        println!("  {}", fill(text.other_addresses, &[&list.join(", ")]));
    }
    locale::row(text.to_stop, &text.how_to_stop);
    println!();
}

/// Empty when the name is unknown; the page then says just "the computer".
fn computer_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default()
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
fn wait_before_closing(text: &Text) {
    if owns_console() {
        eprintln!("  {}", text.press_enter);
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
