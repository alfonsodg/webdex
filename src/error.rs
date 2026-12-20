//! Error type shared by every module.

use std::fmt;

/// Everything that can go wrong while reading a page.
#[derive(Debug)]
pub enum Error {
    /// Invalid configuration or request (bad URL, unknown engine, bad value).
    Config(String),
    /// The HTTP probe could not be completed. The router keeps going.
    Probe(String),
    /// An engine could not be launched or driven.
    Engine { engine: String, message: String },
    /// A Chrome DevTools Protocol exchange failed.
    Cdp(String),
    /// An I/O failure.
    Io(std::io::Error),
    /// A JSON payload could not be parsed or built.
    Json(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(f, "configuration error: {message}"),
            Self::Probe(message) => write!(f, "probe failed: {message}"),
            Self::Engine { engine, message } => write!(f, "engine {engine} failed: {message}"),
            Self::Cdp(message) => write!(f, "CDP error: {message}"),
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Json(error) => write!(f, "JSON error: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
