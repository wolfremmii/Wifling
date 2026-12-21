//! The HTTP server the phone talks to.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, put};
use futures_util::StreamExt;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncWriteExt, BufWriter};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::locale::{self, Text};
use crate::names;
use crate::share::{Entry, Shared};

/// An upload is dropped when the phone sends nothing for this long.
const STALL_LIMIT: Duration = Duration::from_secs(120);

const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
     img-src 'self' blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Characters that may stay as they are in the `filename*` parameter (RFC 8187).
const HEADER_NAME: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_');

pub struct Settings {
    /// The secret part of the address. Every page and file is behind it.
    pub token: String,
    /// Texts of the program window.
    pub text: &'static Text,
    /// The language of the phone page. Empty means the language of the phone.
    pub phone_language: &'static str,
    pub computer: String,
    /// The address of the phone page and its QR code as an SVG picture.
    pub address: String,
    pub code: String,
    pub shared: Shared,
    /// Where files from the phone go. `None` turns receiving off.
    pub inbox: Option<PathBuf>,
}

type App = State<Arc<Settings>>;

pub fn router(settings: Settings) -> Router {
    let root = format!("/{}", settings.token);
    let at = |path: &str| format!("{root}/{path}");

    Router::new()
        .route(&at(""), get(phone_page))
        .route(
            &at("text.js"),
            get(|| asset("text/javascript", include_str!("../web/text.js"))),
        )
        .route(
            &at("app.js"),
            get(|| asset("text/javascript", include_str!("../web/app.js"))),
        )
        .route(
            &at("style.css"),
            get(|| asset("text/css", include_str!("../web/style.css"))),
        )
        .route(
            &at("icon.svg"),
            get(|| asset("image/svg+xml", include_str!("../web/icon.svg"))),
        )
        .route(&at("computer"), get(computer_page))
        .route(&at("qr.svg"), get(code))
        .route(&at("api/files"), get(list))
        .route(&at("api/upload"), put(upload))
        .route(&at("files/{id}"), get(download))
        .layer(middleware::from_fn(protect))
        .with_state(Arc::new(settings))
}

async fn asset(kind: &'static str, text: &'static str) -> Response {
    (
        [(header::CONTENT_TYPE, format!("{kind}; charset=utf-8"))],
        text,
    )
        .into_response()
}

async fn phone_page(State(app): App) -> Html<String> {
    Html(include_str!("../web/index.html").replace("{{language}}", app.phone_language))
}

/// The page the computer opens for itself: a QR code to scan with the phone. It uses the same
/// language as the program window.
async fn computer_page(State(app): App) -> Html<String> {
    Html(
        include_str!("../web/computer.html")
            .replace("{{language}}", app.text.code)
            .replace("{{address}}", &app.address),
    )
}

async fn code(State(app): App) -> Response {
    ([(header::CONTENT_TYPE, "image/svg+xml")], app.code.clone()).into_response()
}

/// Headers that keep the secret address and the files inside this page.
async fn protect(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, CONTENT_POLICY),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

#[derive(Serialize)]
struct Listing {
    computer: String,
    receives: bool,
    files: Vec<Entry>,
}

async fn list(State(app): App) -> Result<Json<Listing>, Failure> {
    let shared = app.clone();
    let files = blocking(move || Ok(shared.shared.entries())).await?;
    Ok(Json(Listing {
        computer: app.computer.clone(),
        receives: app.inbox.is_some(),
        files,
    }))
}

async fn download(
    State(app): App,
    UrlPath(id): UrlPath<String>,
    request: Request,
) -> Result<Response, Failure> {
    let text = app.text;
    let entry = blocking(move || Ok(app.shared.find(&id)))
        .await?
        .ok_or(Failure::NotFound)?;

    // A paused download continues with a later range and should not be reported again.
    let from_start = request
        .headers()
        .get(header::RANGE)
        .is_none_or(|range| range.as_bytes().starts_with(b"bytes=0-"));

    // ServeFile streams from disk and supports ranges, so big files and pauses work.
    let Ok(served) = ServeFile::new(&entry.path).oneshot(request).await;
    let mut response = served.map(Body::new);
    if response.status().is_success() {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, attachment(&entry.name));
        if from_start {
            let line = format!("{} ({})", entry.name, text.size(entry.size));
            locale::row(text.to_phone, &line);
        }
    }
    Ok(response)
}

/// `attachment` makes the browser save the file instead of opening it as a page.
fn attachment(name: &str) -> HeaderValue {
    let encoded = utf8_percent_encode(name, HEADER_NAME);
    HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{encoded}"))
        .unwrap_or(HeaderValue::from_static("attachment"))
}

#[derive(Deserialize)]
struct UploadQuery {
    name: String,
}

#[derive(Serialize)]
struct Received {
    name: String,
    size: u64,
}

async fn upload(
    State(app): App,
    Query(query): Query<UploadQuery>,
    body: Body,
) -> Result<Json<Received>, Failure> {
    let inbox = app.inbox.clone().ok_or(Failure::ReceivingOff)?;
    let name = names::sanitize(&query.name);
    tokio::fs::create_dir_all(&inbox).await?;

    // The file gets its real name only when it is complete.
    let partial = Partial::new(&inbox)?;
    let file = tokio::fs::File::create_new(&partial.path).await?;
    let mut file = BufWriter::with_capacity(256 * 1024, file);
    let mut size = 0;
    let mut chunks = body.into_data_stream();
    while let Some(chunk) = tokio::time::timeout(STALL_LIMIT, chunks.next())
        .await
        .map_err(|_| Failure::Interrupted)?
    {
        let chunk = chunk.map_err(|_| Failure::Interrupted)?;
        file.write_all(&chunk).await?;
        size += chunk.len() as u64;
    }
    file.flush().await?;
    drop(file);

    let saved = blocking(move || partial.finish(&inbox, &name)).await?;
    let line = format!("{saved} ({})", app.text.size(size));
    locale::row(app.text.from_phone, &line);
    Ok(Json(Received { name: saved, size }))
}

const PARTIAL_PREFIX: &str = ".wifling-";
const PARTIAL_SUFFIX: &str = ".part";

/// An unfinished upload. The file is deleted unless the upload completes.
struct Partial {
    path: PathBuf,
    finished: bool,
}

impl Partial {
    fn new(inbox: &Path) -> io::Result<Self> {
        let id = crate::random_code()?;
        Ok(Self {
            path: inbox.join(format!("{PARTIAL_PREFIX}{id}{PARTIAL_SUFFIX}")),
            finished: false,
        })
    }

    /// Moves the upload to the first free name and returns that name.
    fn finish(mut self, inbox: &Path, name: &str) -> io::Result<String> {
        for attempt in 1..10_000 {
            let target = names::numbered(inbox, name, attempt);
            // Renaming replaces an existing file, so the name is first claimed with an empty one.
            match std::fs::File::create_new(&target) {
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists || target.is_dir() => {
                    continue;
                }
                Err(error) => return Err(error),
            }
            if let Err(error) = std::fs::rename(&self.path, &target) {
                let _ = std::fs::remove_file(&target);
                return Err(error);
            }
            self.finished = true;
            let saved = target.file_name().unwrap_or_default();
            return Ok(saved.to_string_lossy().into_owned());
        }
        Err(io::Error::from(ErrorKind::AlreadyExists))
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        if !self.finished {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Deletes uploads left from a window that was closed in the middle of a transfer. Recent ones
/// are kept, because another running copy may still be writing them.
pub fn remove_stale_uploads(inbox: &Path) {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    let Ok(files) = std::fs::read_dir(inbox) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        let is_old = file
            .metadata()
            .and_then(|data| data.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > DAY));
        if is_old && name.starts_with(PARTIAL_PREFIX) && name.ends_with(PARTIAL_SUFFIX) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, Failure> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => Ok(result?),
        Err(error) => Err(Failure::Disk(io::Error::other(error))),
    }
}

#[derive(Debug)]
enum Failure {
    NotFound,
    ReceivingOff,
    Interrupted,
    Disk(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Disk(error)
    }
}

/// The page shows its own translated message for each status. These are for other clients.
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "This file is no longer shared."),
            Self::ReceivingOff => (StatusCode::FORBIDDEN, "This computer only sends files."),
            Self::Interrupted => (
                StatusCode::REQUEST_TIMEOUT,
                "The connection was interrupted.",
            ),
            Self::Disk(error) => {
                eprintln!("  ! {error}");
                if matches!(
                    error.kind(),
                    ErrorKind::StorageFull | ErrorKind::QuotaExceeded
                ) {
                    (
                        StatusCode::INSUFFICIENT_STORAGE,
                        "The computer's disk is full.",
                    )
                } else {
                    let message = "The computer could not read or save the file.";
                    (StatusCode::INTERNAL_SERVER_ERROR, message)
                }
            }
        };
        (status, message).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, Method};
    use http_body_util::BodyExt;
    use std::fs;
    use tempfile::TempDir;

    const TOKEN: &str = "testtoken";

    struct Setup {
        folder: TempDir,
        router: Router,
    }

    impl Setup {
        /// "out" holds shared files, "in" receives uploads and does not exist at first.
        fn new(receives: bool) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let out = folder.path().join("out");
            fs::create_dir(&out).unwrap();
            fs::write(out.join("Отчёт 1.txt"), "0123456789").unwrap();
            fs::write(folder.path().join("private.txt"), "private").unwrap();
            let router = router(Settings {
                token: TOKEN.to_owned(),
                text: locale::text(Some(locale::Language::Ru)),
                phone_language: "",
                computer: "TEST-PC".to_owned(),
                address: format!("http://192.168.1.2:8787/{TOKEN}/"),
                code: "<svg/>".to_owned(),
                shared: Shared::new(vec![out]),
                inbox: receives.then(|| folder.path().join("in")),
            });
            Self { folder, router }
        }

        async fn send(&self, request: Request) -> (StatusCode, HeaderMap, Vec<u8>) {
            let response = self.router.clone().oneshot(request).await.unwrap();
            let (parts, body) = response.into_parts();
            let bytes = body.collect().await.unwrap().to_bytes().to_vec();
            (parts.status, parts.headers, bytes)
        }

        async fn get(&self, path: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
            self.send(Request::get(path).body(Body::empty()).unwrap())
                .await
        }

        async fn put(&self, name: &str, body: Body) -> (StatusCode, Vec<u8>) {
            let name = utf8_percent_encode(name, NON_ALPHANUMERIC);
            let request = Request::builder()
                .method(Method::PUT)
                .uri(format!("/{TOKEN}/api/upload?name={name}"))
                .body(body)
                .unwrap();
            let (status, _, bytes) = self.send(request).await;
            (status, bytes)
        }

        async fn first_file_url(&self) -> String {
            let (_, _, body) = self.get(&format!("/{TOKEN}/api/files")).await;
            let listing: serde_json::Value = serde_json::from_slice(&body).unwrap();
            format!(
                "/{TOKEN}/files/{}",
                listing["files"][0]["id"].as_str().unwrap()
            )
        }

        fn received(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.folder.path().join("in"))
                .map(|files| {
                    files
                        .map(|file| file.unwrap().file_name().into_string().unwrap())
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            names
        }
    }

    #[tokio::test]
    async fn nothing_is_available_without_the_secret_code() {
        let setup = Setup::new(true);
        let file = setup.first_file_url().await.replace(TOKEN, "wrong");
        for path in [
            "/",
            "/wrong/",
            "/wrong/api/files",
            "/wrong/computer",
            "/wrong/qr.svg",
            "/computer",
            "/qr.svg",
            "/api/files",
            "/app.js",
            &file,
        ] {
            let (status, _, body) = setup.get(path).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert!(body.is_empty());
        }
    }

    #[tokio::test]
    async fn serves_the_page_with_protective_headers() {
        let setup = Setup::new(true);
        for path in [
            "",
            "app.js",
            "text.js",
            "style.css",
            "icon.svg",
            "computer",
            "qr.svg",
        ] {
            let (status, headers, body) = setup.get(&format!("/{TOKEN}/{path}")).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert!(!body.is_empty());
            assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));
        }
    }

    #[tokio::test]
    async fn the_computer_page_shows_the_address() {
        let setup = Setup::new(true);
        let (_, headers, body) = setup.get(&format!("/{TOKEN}/computer")).await;
        let page = String::from_utf8(body).unwrap();
        assert!(
            headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        assert!(page.contains(&format!("href=\"http://192.168.1.2:8787/{TOKEN}/\"")));
        assert!(page.contains("data-language=\"ru\""));
        assert!(!page.contains("{{"));

        // The phone page is left to the language of the phone.
        let (_, _, body) = setup.get(&format!("/{TOKEN}/")).await;
        let page = String::from_utf8(body).unwrap();
        assert!(page.contains("data-language=\"\""));
        assert!(!page.contains("{{"));
    }

    #[tokio::test]
    async fn lists_shared_files_without_their_paths() {
        let setup = Setup::new(true);
        let (status, _, body) = setup.get(&format!("/{TOKEN}/api/files")).await;
        assert_eq!(status, StatusCode::OK);
        let listing: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(listing["computer"], "TEST-PC");
        assert_eq!(listing["receives"], true);
        assert_eq!(listing["files"].as_array().unwrap().len(), 1);
        assert_eq!(listing["files"][0]["name"], "Отчёт 1.txt");
        assert_eq!(listing["files"][0]["size"], 10);
        assert!(listing["files"][0].get("path").is_none());
    }

    #[tokio::test]
    async fn downloads_a_whole_file_and_a_part_of_it() {
        let setup = Setup::new(true);
        let url = setup.first_file_url().await;

        let (status, headers, body) = setup.get(&url).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, b"0123456789");
        let disposition = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
        assert!(disposition.starts_with("attachment; filename*=UTF-8''%D0%9E"));
        assert!(disposition.ends_with("%201.txt"));

        let range = Request::get(&url)
            .header(header::RANGE, "bytes=4-")
            .body(Body::empty())
            .unwrap();
        let (status, _, body) = setup.send(range).await;
        assert_eq!(status, StatusCode::PARTIAL_CONTENT);
        assert_eq!(body, b"456789");
    }

    #[tokio::test]
    async fn does_not_download_files_outside_the_list() {
        let setup = Setup::new(true);
        for id in [
            "0000000000000000",
            "..%2Fprivate.txt",
            "..%5Cprivate.txt",
            "private.txt",
        ] {
            let (status, _, _) = setup.get(&format!("/{TOKEN}/files/{id}")).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{id}");
        }
    }

    #[tokio::test]
    async fn saves_uploads_and_never_overwrites() {
        let setup = Setup::new(true);
        for text in ["first", "second"] {
            let (status, _) = setup.put("Фото.jpg", Body::from(text)).await;
            assert_eq!(status, StatusCode::OK);
        }
        assert_eq!(setup.received(), ["Фото (2).jpg", "Фото.jpg"]);
        let inbox = setup.folder.path().join("in");
        assert_eq!(fs::read_to_string(inbox.join("Фото.jpg")).unwrap(), "first");
        assert_eq!(
            fs::read_to_string(inbox.join("Фото (2).jpg")).unwrap(),
            "second"
        );
    }

    #[tokio::test]
    async fn uploads_cannot_leave_the_inbox() {
        let setup = Setup::new(true);
        for name in ["../private.txt", r"..\private.txt", r"C:\private.txt"] {
            let (status, body) = setup.put(name, Body::from("new")).await;
            assert_eq!(status, StatusCode::OK);
            assert!(String::from_utf8(body).unwrap().contains("private"));
        }
        let outside = setup.folder.path().join("private.txt");
        assert_eq!(fs::read_to_string(outside).unwrap(), "private");
        assert_eq!(setup.received().len(), 3);
    }

    #[tokio::test]
    async fn accepts_empty_files_and_files_above_the_default_body_limit() {
        let setup = Setup::new(true);
        let (status, _) = setup.put("empty.txt", Body::empty()).await;
        assert_eq!(status, StatusCode::OK);

        let big = vec![7; 5 * 1024 * 1024];
        let (status, _) = setup.put("big.bin", Body::from(big.clone())).await;
        assert_eq!(status, StatusCode::OK);
        let saved = fs::read(setup.folder.path().join("in").join("big.bin")).unwrap();
        assert!(saved == big);
    }

    #[tokio::test]
    async fn interrupted_uploads_leave_nothing_behind() {
        let setup = Setup::new(true);
        let chunks = futures_util::stream::iter([
            Ok("part of the file"),
            Err(io::Error::from(ErrorKind::ConnectionReset)),
        ]);
        let (status, _) = setup.put("video.mp4", Body::from_stream(chunks)).await;
        assert_eq!(status, StatusCode::REQUEST_TIMEOUT);
        assert!(setup.received().is_empty());
    }

    #[tokio::test]
    async fn refuses_uploads_when_receiving_is_off() {
        let setup = Setup::new(false);
        let (status, _) = setup.put("a.txt", Body::from("a")).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(!setup.folder.path().join("in").exists());
    }

    #[test]
    fn cleans_only_old_unfinished_uploads() {
        let folder = tempfile::tempdir().unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(48 * 60 * 60);
        for (name, is_old) in [
            (".wifling-a.part", true),
            (".wifling-b.part", false),
            ("a.part", true),
        ] {
            let file = fs::File::create(folder.path().join(name)).unwrap();
            if is_old {
                file.set_modified(old).unwrap();
            }
        }
        remove_stale_uploads(folder.path());
        assert!(!folder.path().join(".wifling-a.part").exists());
        assert!(folder.path().join(".wifling-b.part").exists());
        assert!(folder.path().join("a.part").exists());
    }
}
