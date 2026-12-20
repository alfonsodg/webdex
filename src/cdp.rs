//! Minimal Chrome DevTools Protocol client: one WebSocket, request and response.

use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Value, json};
use tungstenite::Message;
use tungstenite::stream::MaybeTlsStream;

use crate::error::Error;

/// A synchronous CDP connection to a page or browser endpoint.
pub struct CdpClient {
    socket: tungstenite::WebSocket<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    session_id: Option<String>,
}

impl CdpClient {
    /// Connects to a `ws://` endpoint on loopback and applies `timeout` to every read.
    pub fn connect(ws_url: &str, timeout: Duration) -> Result<CdpClient, Error> {
        let (socket, _response) = tungstenite::connect(ws_url)
            .map_err(|error| Error::Cdp(format!("cannot connect to {ws_url}: {error}")))?;
        if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
            stream
                .set_read_timeout(Some(timeout))
                .map_err(|error| Error::Cdp(format!("cannot set the read timeout: {error}")))?;
            stream
                .set_write_timeout(Some(timeout))
                .map_err(|error| Error::Cdp(format!("cannot set the write timeout: {error}")))?;
        }
        Ok(CdpClient {
            socket,
            next_id: 0,
            session_id: None,
        })
    }

    /// Sends every further command to one target attached in flat mode, as
    /// `Target.attachToTarget` answers it.
    pub fn with_session(mut self, session_id: impl Into<String>) -> CdpClient {
        self.session_id = Some(session_id.into());
        self
    }

    /// Sends a command and returns its `result`, or an error when the peer answers with one.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        self.next_id += 1;
        let id = self.next_id;
        let mut request = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = &self.session_id {
            request["sessionId"] = json!(session);
        }
        self.socket
            .send(Message::Text(request.to_string().into()))
            .map_err(|error| Error::Cdp(format!("cannot send {method}: {error}")))?;

        loop {
            let message = self.socket.read().map_err(|error| {
                Error::Cdp(format!("cannot read the answer to {method}: {error}"))
            })?;
            let text = match message {
                Message::Text(text) => text.as_str().to_string(),
                Message::Close(_) => {
                    return Err(Error::Cdp(format!(
                        "the peer closed the connection during {method}"
                    )));
                }
                _ => continue,
            };
            let value: Value = serde_json::from_str(&text)
                .map_err(|error| Error::Cdp(format!("invalid answer to {method}: {error}")))?;
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = value.get("error") {
                return Err(Error::Cdp(format!("{method} failed: {error}")));
            }
            return Ok(value.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    /// Evaluates a JavaScript expression and returns its string value.
    pub fn evaluate_string(&mut self, expression: &str) -> Result<String, Error> {
        let result = self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true, "awaitPromise": false }),
        )?;
        result
            .get("result")
            .and_then(|value| value.get("value"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Error::Cdp(format!("{expression} did not return a string: {result}")))
    }
}
