//! The page the actions probe acts on, served from loopback by the probe itself.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use crate::error::Error;

/// The fixture: a text input, a checkbox, a select, a button and a form. Every
/// action the page receives leaves a trace, so a step that follows can read
/// what the engine really did: the input event sets `data-typed`, the button
/// appends `#done`, and the form sends the field to `/submit`.
pub const PAGE: &str = concat!(
    "<!doctype html><html><head><title>webdex actions fixture</title></head><body>",
    "<h1 id=\"title\">Actions fixture</h1>",
    "<form id=\"form\" action=\"/submit\" method=\"get\">",
    "<input id=\"name\" name=\"name\" type=\"text\" value=\"\" autocomplete=\"off\">",
    "<input id=\"agree\" type=\"checkbox\">",
    "<select id=\"choice\" name=\"choice\">",
    "<option value=\"a\">A</option><option value=\"b\">B</option></select>",
    "<button id=\"go\" type=\"button\">Go</button>",
    "<button id=\"send\" type=\"submit\">Send</button>",
    "</form><p id=\"result\"></p><script>",
    "var field=document.getElementById('name');",
    "var agree=document.getElementById('agree');",
    "var choice=document.getElementById('choice');",
    "field.addEventListener('input',function(){field.setAttribute('data-typed',field.value);});",
    "document.getElementById('go').addEventListener('click',function(){",
    "var done=document.createElement('span');done.id='done';",
    "done.textContent='clicked:'+field.value+' agree:'+agree.checked+' choice:'+choice.value;",
    "document.getElementById('result').appendChild(done);});",
    "</script></body></html>"
);

/// What the form's action answers. The query the form sent is echoed back, so
/// a step can read what the submit carried.
pub const SUBMIT_PAGE: &str = concat!(
    "<!doctype html><html><head><title>webdex actions fixture</title></head><body>",
    "<p id=\"sent\">submitted</p><script>",
    "document.getElementById('sent').textContent='submitted'+location.search;",
    "</script></body></html>"
);

/// A loopback HTTP server that serves the fixture page.
pub struct Fixture {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Fixture {
    /// Starts the server on a free port.
    pub fn start() -> Result<Fixture, Error> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                thread::spawn(move || serve_once(stream));
            }
        });
        Ok(Fixture {
            port,
            stop,
            handle: Some(handle),
        })
    }

    /// URL of the fixture page, on the loopback address the server binds.
    pub fn url(&self) -> String {
        format!("http://{}:{}/", Ipv4Addr::LOCALHOST, self.port)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wakes the accept loop so it notices the stop flag.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Answers one request with the fixture page, or with the submit page.
fn serve_once(mut stream: TcpStream) {
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .to_string();
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 2 {
        line.clear();
    }
    let body = if path.starts_with("/submit") {
        SUBMIT_PAGE
    } else {
        PAGE
    };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}
