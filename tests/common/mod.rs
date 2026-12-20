#![allow(dead_code)]
//! Shared helpers for the integration tests: a local HTTP server, a fake CDP
//! server and throwaway engine scripts. Nothing here touches the internet.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Answers `(method, path)` with `(status, content_type, body)`.
pub type Route = Arc<dyn Fn(&str, &str) -> (u16, &'static str, String) + Send + Sync>;

/// Answers `(method, params)` with the CDP `result` object.
pub type CdpHandler = Arc<dyn Fn(&str, &serde_json::Value) -> serde_json::Value + Send + Sync>;

/// Binds the loopback interface on both families with one port, so a client
/// that resolves `localhost` to either family reaches the server. The flag
/// says whether the IPv6 listener was bound too.
fn bind_loopback() -> (Vec<TcpListener>, u16, bool) {
    let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind loopback");
    let port = v4.local_addr().expect("loopback address").port();
    let mut listeners = vec![v4];
    let dual = match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
        Ok(v6) => {
            listeners.push(v6);
            true
        }
        Err(_) => false,
    };
    (listeners, port, dual)
}

/// Runs `serve` for every connection until `stop` is set.
fn accept_all<F>(listeners: Vec<TcpListener>, stop: Arc<AtomicBool>, serve: F)
where
    F: Fn(TcpStream) + Send + Sync + 'static,
{
    let serve = Arc::new(serve);
    let mut handles = Vec::new();
    for listener in listeners {
        let stop = Arc::clone(&stop);
        let serve = Arc::clone(&serve);
        handles.push(thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let serve = Arc::clone(&serve);
                thread::spawn(move || serve(stream));
            }
        }));
    }
    for handle in handles {
        let _ = handle.join();
    }
}

/// Wakes every listener so the accept loops notice the stop flag.
fn wake(port: u16, dual: bool) {
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
    if dual {
        let _ = TcpStream::connect((Ipv6Addr::LOCALHOST, port));
    }
}

/// A local HTTP server on loopback that answers every request from a route.
pub struct FixtureServer {
    port: u16,
    dual: bool,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FixtureServer {
    /// Serves `body` as HTML for every path.
    pub fn start(body: &'static str) -> Self {
        Self::with_routes(Arc::new(move |_method, _path| {
            (200, "text/html; charset=utf-8", body.to_string())
        }))
    }

    /// Serves answers produced by `route`.
    pub fn with_routes(route: Route) -> Self {
        let (listeners, port, dual) = bind_loopback();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            accept_all(listeners, flag, move |stream| {
                serve_once(stream, Arc::clone(&route));
            });
        });
        Self {
            port,
            dual,
            stop,
            handle: Some(handle),
        }
    }

    /// Port the server listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// URL of a path on this server.
    pub fn url(&self, path: &str) -> String {
        format!("http://localhost:{}{}", self.port, path)
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        wake(self.port, self.dual);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn serve_once(mut stream: TcpStream, route: Route) {
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 2 {
        line.clear();
    }
    let (status, content_type, body) = route(&method, &path);
    let response = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// A WebSocket server that answers CDP commands from a handler.
pub struct FakeCdpServer {
    port: u16,
    dual: bool,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FakeCdpServer {
    /// Starts the server on loopback.
    pub fn start(handler: CdpHandler) -> Self {
        let (listeners, port, dual) = bind_loopback();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            accept_all(listeners, flag, move |stream| {
                serve_cdp(stream, Arc::clone(&handler));
            });
        });
        Self {
            port,
            dual,
            stop,
            handle: Some(handle),
        }
    }

    /// Port the server listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// WebSocket URL of a page target.
    pub fn page_ws_url(&self, id: &str) -> String {
        format!("ws://localhost:{}/devtools/page/{id}", self.port)
    }
}

impl Drop for FakeCdpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        wake(self.port, self.dual);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn serve_cdp(stream: TcpStream, handler: CdpHandler) {
    let Ok(mut socket) = tungstenite::accept(stream) else {
        return;
    };
    loop {
        let message = match socket.read() {
            Ok(message) => message,
            Err(_) => return,
        };
        let text = match message {
            tungstenite::Message::Text(text) => text.as_str().to_string(),
            tungstenite::Message::Close(_) => return,
            _ => continue,
        };
        let Ok(request) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let Some(id) = request.get("id").and_then(serde_json::Value::as_u64) else {
            continue;
        };
        let method = request
            .get("method")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let params = request
            .get("params")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let result = handler(method, &params);
        let reply = match result.get("__error").and_then(serde_json::Value::as_str) {
            Some(message) => serde_json::json!({
                "id": id,
                "error": { "code": -32000, "message": message }
            }),
            None => serde_json::json!({ "id": id, "result": result }),
        };
        if socket
            .send(tungstenite::Message::Text(reply.to_string().into()))
            .is_err()
        {
            return;
        }
    }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A directory that is removed when it goes out of scope.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Creates a unique directory under the system temporary directory.
    pub fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("{prefix}-{}-{nanos}-{unique}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create temporary directory");
        Self { path }
    }

    /// Path of the directory.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Writes an executable shell script and returns its path.
pub fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("make script executable");
    }
    path
}

/// Whether a program can be started on this machine.
pub fn program_exists(program: &str) -> bool {
    std::process::Command::new(program)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// A page with enough visible text to look static.
pub const STATIC_PAGE: &str = "<!doctype html><html><head><title>Static fixture</title></head><body><h1>Static heading</h1><p>This paragraph carries enough visible text to look like an ordinary article to the classifier, so the page is treated as static and goes to the lightest engine without running any heavy work at all.</p><p>A second paragraph adds more ordinary words so the visible text is comfortably above two hundred characters.</p></body></html>";

/// A page whose content only appears after JavaScript runs.
pub const SPA_PAGE: &str = "<!doctype html><html><head><title>SPA fixture</title></head><body><div id=\"root\"></div><script src=\"/bundle.js\"></script><script>window.__NEXT_DATA__ = {};</script></body></html>";
