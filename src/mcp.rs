//! MCP server: exposes `read_page` over stdio.

use std::sync::Arc;

use rmcp::ServiceExt;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, ErrorData, Implementation, ServerCapabilities, ServerConfig,
};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::classify::Engine;
use crate::config::Config;
use crate::error::Error;
use crate::router::{self, OutputFormat, ReadRequest};

/// What a client sees when it connects.
const INSTRUCTIONS: &str =
    "Read a web page with the lightest headless engine that can handle it. Call read_page with the URL; the result carries the page content and a JSON block with the engine used, every attempt, peak memory and elapsed time.";

/// Arguments of the `read_page` tool.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ReadPageArgs {
    /// Page to read, with an http or https scheme.
    pub url: String,
    /// Force one engine: tinybrowser, lightpanda, obscura or chrome.
    #[serde(default)]
    pub engine: Option<String>,
    /// Content shape: text, markdown or json.
    #[serde(default)]
    pub format: Option<String>,
    /// Memory budget for this page, in megabytes.
    #[serde(default)]
    pub max_memory_mb: Option<u64>,
}

/// The MCP server.
#[derive(Debug, Clone)]
pub struct WebdexServer {
    cfg: Arc<Config>,
}

impl WebdexServer {
    /// Builds a server that reads pages with `cfg`.
    pub fn new(cfg: Config) -> Self {
        Self { cfg: Arc::new(cfg) }
    }
}

#[tool_router]
impl WebdexServer {
    /// Reads one page with the lightest engine that can handle it.
    #[tool(
        name = "read_page",
        description = "Read a web page with the lightest headless engine that can handle it. Returns the page content and a JSON block with the engine used, every attempt, peak memory and elapsed time."
    )]
    async fn read_page(
        &self,
        Parameters(args): Parameters<ReadPageArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let cfg = Arc::clone(&self.cfg);
        tokio::task::spawn_blocking(move || run_tool(&args, &cfg))
            .await
            .map_err(|error| {
                ErrorData::internal_error(format!("the page worker failed: {error}"), None)
            })
    }
}

#[tool_handler]
impl ServerHandler for WebdexServer {
    fn get_info(&self) -> ServerConfig {
        let mut config = ServerConfig::default();
        config.server_info = Implementation::new("webdex", env!("CARGO_PKG_VERSION"));
        config.capabilities = ServerCapabilities::builder().enable_tools().build();
        config.instructions = Some(INSTRUCTIONS.to_string());
        config
    }
}

/// Runs the router and turns its outcome into a tool result.
fn run_tool(args: &ReadPageArgs, cfg: &Config) -> CallToolResult {
    let engine = match args.engine.as_deref() {
        Some(name) => match Engine::parse(name) {
            Some(engine) => Some(engine),
            None => {
                return tool_error(&format!(
                    "unknown engine '{name}': use tinybrowser, lightpanda, obscura or chrome"
                ));
            }
        },
        None => None,
    };
    let format = match args.format.as_deref() {
        Some(name) => match OutputFormat::parse(name) {
            Some(format) => format,
            None => {
                return tool_error(&format!(
                    "unknown format '{name}': use text, markdown or json"
                ));
            }
        },
        None => OutputFormat::Text,
    };
    let request = ReadRequest {
        url: args.url.clone(),
        engine,
        format,
        max_memory_bytes: args.max_memory_mb.map(|mb| mb.saturating_mul(1024 * 1024)),
    };

    match router::read(&request, cfg) {
        Ok(result) => {
            let body = if format == OutputFormat::Json {
                router::full_json(&result)
            } else {
                result.content.clone()
            };
            CallToolResult::success(vec![
                ContentBlock::text(body),
                ContentBlock::text(router::metadata_json(&result)),
            ])
        }
        Err(failure) => tool_error(&router::failure_json(&failure)),
    }
}

/// A tool result the caller sees as a failure, with the reason in plain text.
fn tool_error(message: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.to_string())])
}

/// Serves the MCP protocol over stdin and stdout until the client closes them.
pub async fn serve_stdio(cfg: Config) -> Result<(), Error> {
    let service = WebdexServer::new(cfg)
        .serve(rmcp::transport::io::stdio())
        .await
        .map_err(|error| Error::Cdp(format!("the MCP server could not start: {error}")))?;
    service
        .waiting()
        .await
        .map_err(|error| Error::Cdp(format!("the MCP server stopped with an error: {error}")))?;
    Ok(())
}
