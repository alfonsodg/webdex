//! Command line entry point.

use clap::{Parser, Subcommand};
use serde_json::{Value, json};

use webdex::actions;
use webdex::classify::Engine;
use webdex::config::Config;
use webdex::corpus::{self, CorpusOptions};
use webdex::engines;
use webdex::router::{self, OutputFormat, ReadRequest, RealReader};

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
    /// Probe which engines can act on a page, not only read it.
    Actions {
        /// Force one engine: tinybrowser, lightpanda, obscura or chrome.
        #[arg(long)]
        engine: Option<String>,
        /// Probe every engine.
        #[arg(long)]
        all: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
        /// Memory budget per engine, in megabytes.
        #[arg(long)]
        max_memory_mb: Option<u64>,
    },
    /// List the engines and whether their programs are installed.
    Engines {
        /// Print the list as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Compare an engine with a reference engine on a list of pages.
    Corpus {
        /// File with one URL per line; `#` starts a comment.
        #[arg(long, default_value = "corpus/urls.txt")]
        file: String,
        /// Engine under test.
        #[arg(long, default_value = "obscura")]
        engine: String,
        /// Engine the pages are compared with.
        #[arg(long, default_value = "chrome")]
        reference: String,
        /// Similarity a page must reach to pass.
        #[arg(long, default_value_t = 0.95)]
        threshold: f64,
        /// Memory budget per page, in megabytes.
        #[arg(long)]
        max_memory_mb: Option<u64>,
        /// Where to write the JSON report; standard output when omitted.
        #[arg(long)]
        report: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();
    let cfg = Config::from_env();
    let code = match cli.command {
        Command::Read {
            url,
            engine,
            format,
            max_memory_mb,
        } => read_command(&cfg, url, engine, format, max_memory_mb),
        Command::Mcp => mcp_command(cfg),
        Command::Actions {
            engine,
            all,
            json,
            max_memory_mb,
        } => actions_command(&cfg, engine, all, json, max_memory_mb),
        Command::Engines { json } => engines_command(&cfg, json),
        Command::Corpus {
            file,
            engine,
            reference,
            threshold,
            max_memory_mb,
            report,
        } => corpus_command(
            &cfg,
            file,
            engine,
            reference,
            threshold,
            max_memory_mb,
            report,
        ),
    };
    std::process::exit(code);
}

fn read_command(
    cfg: &Config,
    url: String,
    engine: Option<String>,
    format: String,
    max_memory_mb: Option<u64>,
) -> i32 {
    let engine = match engine {
        Some(name) => match Engine::parse(&name) {
            Some(engine) => Some(engine),
            None => {
                eprintln!(
                    "webdex: unknown engine '{name}' (use tinybrowser, lightpanda, obscura or chrome)"
                );
                return 2;
            }
        },
        None => None,
    };
    let format = match OutputFormat::parse(&format) {
        Some(format) => format,
        None => {
            eprintln!("webdex: unknown format '{format}' (use text, markdown or json)");
            return 2;
        }
    };
    let request = ReadRequest {
        url,
        engine,
        format,
        max_memory_bytes: max_memory_mb.map(|mb| mb.saturating_mul(1024 * 1024)),
    };

    match webdex::read(&request, cfg) {
        Ok(result) => {
            if format == OutputFormat::Json {
                println!("{}", router::full_json(&result));
            } else {
                println!("{}", result.content.trim_end());
                eprintln!("{}", router::metadata_json(&result));
            }
            0
        }
        Err(failure) => {
            eprintln!("{}", router::failure_json(&failure));
            1
        }
    }
}

fn mcp_command(cfg: Config) -> i32 {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("webdex: cannot start the async runtime: {error}");
            return 1;
        }
    };
    match runtime.block_on(webdex::mcp::serve_stdio(cfg)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("webdex: {error}");
            1
        }
    }
}

fn actions_command(
    cfg: &Config,
    engine: Option<String>,
    all: bool,
    as_json: bool,
    max_memory_mb: Option<u64>,
) -> i32 {
    let engine = match engine {
        Some(name) => match Engine::parse(&name) {
            Some(engine) => Some(engine),
            None => {
                eprintln!(
                    "webdex: unknown engine '{name}' (use tinybrowser, lightpanda, obscura or chrome)"
                );
                return 2;
            }
        },
        None => None,
    };
    if engine.is_none() && !all {
        eprintln!("webdex: actions needs --engine <name> or --all");
        return 2;
    }
    let budget = max_memory_mb
        .map(|megabytes| megabytes.saturating_mul(1024 * 1024))
        .unwrap_or(actions::DEFAULT_BUDGET_MB * 1024 * 1024);

    let reports = match engine {
        Some(engine) => actions::probe(engine, cfg, budget).map(|report| vec![report]),
        None => actions::probe_all(cfg, budget),
    };
    let reports = match reports {
        Ok(reports) => reports,
        Err(error) => {
            eprintln!("webdex: {error}");
            return 1;
        }
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&reports).unwrap_or_default()
        );
    } else {
        print!("{}", actions::matrix(&reports));
    }
    0
}

fn engines_command(cfg: &Config, as_json: bool) -> i32 {
    let entries: Vec<Value> = Engine::ALL
        .iter()
        .map(|engine| {
            let resolved = engines::resolve_binary(cfg, *engine);
            json!({
                "engine": engine.name(),
                "program": cfg.binary_for(*engine),
                "installed": resolved.is_some(),
                "path": resolved.as_ref().map(|path| path.display().to_string()),
            })
        })
        .collect();

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&entries).unwrap_or_default()
        );
    } else {
        for entry in &entries {
            let state = if entry["installed"] == json!(true) {
                "installed"
            } else {
                "not found"
            };
            let engine = entry["engine"].as_str().unwrap_or_default();
            let location = entry["path"]
                .as_str()
                .unwrap_or_else(|| entry["program"].as_str().unwrap_or_default());
            println!("{engine:<12} {state:<10} {location}");
        }
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn corpus_command(
    cfg: &Config,
    file: String,
    engine: String,
    reference: String,
    threshold: f64,
    max_memory_mb: Option<u64>,
    report: Option<String>,
) -> i32 {
    let Some(engine) = Engine::parse(&engine) else {
        eprintln!("webdex: unknown engine '{engine}'");
        return 2;
    };
    let Some(reference) = Engine::parse(&reference) else {
        eprintln!("webdex: unknown reference engine '{reference}'");
        return 2;
    };
    let content = match std::fs::read_to_string(&file) {
        Ok(content) => content,
        Err(error) => {
            eprintln!("webdex: cannot read {file}: {error}");
            return 2;
        }
    };
    let urls = corpus::read_urls(&content);
    if urls.is_empty() {
        eprintln!("webdex: {file} has no URLs");
        return 2;
    }

    let options = CorpusOptions {
        engine,
        reference,
        threshold,
        budget_bytes: max_memory_mb
            .map(|megabytes| megabytes.saturating_mul(1024 * 1024))
            .unwrap_or(corpus::DEFAULT_BUDGET_MB * 1024 * 1024),
    };
    if let Some(zone) = corpus::timezone_to_pin(std::env::var_os("TZ").as_deref()) {
        // SAFETY: the engines are child processes spawned later by the run, and
        // no other thread exists at this point.
        unsafe {
            std::env::set_var("TZ", zone);
        }
        eprintln!("webdex: corpus runs both engines with TZ={zone}");
    }

    let result = corpus::run(&urls, &options, cfg, &RealReader);
    eprintln!(
        "webdex: {} pages, {} compared, {} passed, {} failed, {} excluded, pass rate {:.1}%",
        result.pages,
        result.compared,
        result.passed,
        result.failed,
        result.excluded,
        result.pass_rate * 100.0
    );

    let json = serde_json::to_string_pretty(&result).unwrap_or_default();
    match report {
        Some(path) => {
            if let Err(error) = std::fs::write(&path, &json) {
                eprintln!("webdex: cannot write {path}: {error}");
                return 1;
            }
        }
        None => println!("{json}"),
    }
    0
}
