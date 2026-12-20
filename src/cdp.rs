//! Minimal Chrome DevTools Protocol client: one WebSocket, request and response.

use std::time::Duration;

use serde_json::Value;

use crate::error::Error;

/// A synchronous CDP connection to a page or browser endpoint.
pub struct CdpClient {
    _private: (),
}

impl CdpClient {
    /// Connects to a `ws://` endpoint on loopback and applies `timeout` to every read.
    pub fn connect(ws_url: &str, timeout: Duration) -> Result<CdpClient, Error> {
        unimplemented!("TODO: tungstenite connect and read timeout")
    }

    /// Sends a command and returns its `result`, or an error when the peer answers with one.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        unimplemented!("TODO: request/response over the socket")
    }

    /// Evaluates a JavaScript expression and returns its string value.
    pub fn evaluate_string(&mut self, expression: &str) -> Result<String, Error> {
        unimplemented!("TODO: Runtime.evaluate with returnByValue")
    }
}
