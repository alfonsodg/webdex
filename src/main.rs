//! Command line entry point.

use clap::{Parser, Subcommand};

use webdex::config::Config;

#[derive(Debug, Parser)]
#[command(
    name = "webdex",
    version,
    about = "Read a page with the lightest headless engine that can handle it"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Read one page and print its content.
    Read {
        /// Page to read, with an http or https scheme.
        url: String,
        /// Force one engine: tinybrowser, lightpanda, obscura or chrome.
        #[arg(long)]
        engine: Option<String>,
        /// Content shape: text, markdown or json.
        #[arg(long, default_value = "text")]
        format: String,
        /// Memory budget for this page, in megabytes.
        #[arg(long)]
        max_memory_mb: Option<u64>,
    },
    /// Serve the MCP protocol over stdin and stdout.
    Mcp,
    /// List the engines and whether their programs are installed.
    Engines {
        /// Print the list as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let cfg = Config::from_env();
    let _ = (cli.command, cfg);
    unimplemented!("TODO: dispatch read, mcp and engines")
}
