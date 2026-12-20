//! MCP server: exposes `read_page` over stdio.

use std::sync::Arc;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ErrorData};
use rmcp::{ServerHandler, tool, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::config::Config;
use crate::error::Error;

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

#[tool_router(server_handler)]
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
        let _ = (&self.cfg, &args, ContentBlock::text(String::new()));
        unimplemented!("TODO: run the router in spawn_blocking and build the result")
    }
}

/// Serves the MCP protocol over stdin and stdout until the client closes them.
pub async fn serve_stdio(cfg: Config) -> Result<(), Error> {
    let _ = WebdexServer::new(cfg);
    unimplemented!("TODO: serve(stdio()) and wait")
}
