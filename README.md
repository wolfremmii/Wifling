# Wifling

Send files between a computer and a phone over Wi-Fi. Run one small program, scan the QR code, and
the phone's browser does the rest: no app, no account, no cloud.

![Rust 2024](https://img.shields.io/badge/rust-2024-b7410e)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

<p align="center">
  <img src="assets/phone.jpg" width="320" alt="Wifling page on a phone: a photo is being sent, with its preview and a progress bar, above the list of files on the computer">
</p>

## Features

- **Both directions.** Send photos from the phone, save files from the computer.
- **Nothing to install on the phone.** Any modern browser works.
- **Big files.** Files are streamed, not loaded into memory. Interrupted downloads can be resumed.
- **Clear progress.** The page shows a preview of the photo being sent and how much is left.
- **Nothing is overwritten.** A second `photo.jpg` is saved as `photo (2).jpg`, and an interrupted
  upload does not leave half a file.
- **English and Russian.** The language is chosen by the settings of the phone and the computer.
- **One file.** The program is a single executable of about 3 MB.

## Installation

There is nothing to install. Download `wifling-<version>-win64.zip` from the
[Releases](../../releases) page, extract it and run `wifling.exe`. Windows 10 or 11 is required.

The program is not signed, so Windows may warn about an unknown publisher the first time. Choose
*More info*, then *Run anyway*, or [build it yourself](#building).

## Usage

Start Wifling. A page with a QR code opens in the computer's browser: scan it with the phone's
camera. Both devices must be on the same Wi-Fi. When Windows Firewall asks, allow access for private
networks.

**From the phone:** tap *Send files*. They are saved to `Downloads\Wifling`.

**From the computer:** drag files or folders onto `wifling.exe`, or pass them on the command line:

```
wifling photo.jpg "Trip plan.pdf"
wifling D:\Photos --inbox D:\FromPhone
```

A shared folder shows the files directly inside it. Files you add later appear on the page by
themselves.

| Option | Meaning |
|---|---|
| `--inbox <FOLDER>` | Where to save files from the phone |
| `--send-only` | Do not accept files from the phone |
| `--port <PORT>` | Use this port instead of 8787 |
| `--ip <ADDRESS>` | Use another address of this computer |
| `--no-browser` | Show the QR code in the terminal instead of the browser |
| `--lang <en\|ru>` | Use this language in the window and on both pages |

## If the page does not open

- Check that the phone is on the same Wi-Fi and is not using mobile data or a VPN.
- Check that the firewall allows Wifling on this network.
- If the computer has several networks, Wifling may have picked the wrong one. It prints the other
  addresses; try one with `--ip`.
- Guest and public networks often forbid devices to see each other.

## Security

- The address contains a random 80-bit code that changes on every start. Without it the server
  answers only "not found".
- The phone sees only the files you passed. It asks for them by id and never sends a path.
- Names of received files are cleaned, so a file cannot be saved outside the inbox folder.
- **The connection is not encrypted.** Wifling uses plain HTTP, so someone who can intercept traffic
  in the same network could read the files. Use it on a network you trust.

## Building

Install [Rust](https://rust-lang.org/tools/install), then:

```
cargo build --release
```

The program appears in `target/release`. It is developed and tested on Windows 10.
`.\build.ps1` also packs the archive for a release into `dist`.

Run the checks with `cargo test` and `cargo clippy --all-targets`.

| Path | Contents |
|---|---|
| `src/main.rs` | Command line, QR code, startup |
| `src/server.rs` | HTTP server, uploads and downloads |
| `src/share.rs` | List of shared files |
| `src/names.rs` | Safe names for received files |
| `src/network.rs` | Choosing the Wi-Fi address |
| `src/locale.rs` | Texts of the program window in English and Russian |
| `web/text.js` | Texts of the pages in English and Russian |
| `web/` | The phone page and the page with the QR code, built into the program |

## License

[MIT](LICENSE)
