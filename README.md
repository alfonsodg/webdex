# webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-19 |
| **Updated** | 2026-12-20 06:30 |
| **Author** | Alfonso de la Guardia Reyes |
| **Location** | `README.md` |

A router for headless browsers: give it a URL and it picks the lightest engine
that can actually read the page, under a memory cap.

Instead of launching Chromium for every page (hundreds of megabytes each),
webdex looks at the page and chooses among four engines, from lightest to
heaviest:

| Engine | Role | Measured peak |
| --- | --- | --- |
| [tinybrowser](https://github.com/tinybrowser-dev/tinybrowser) | smallest footprint, static pages | 58 MiB |
| [Lightpanda](https://github.com/lightpanda-io/browser) | JavaScript without rendering | 24 MiB |
| [Obscura](https://github.com/h4ckf0r0day/obscura) | real JavaScript, bot-protected pages | 46 MiB |
| Chrome headless shell | last resort for APIs the light engines lack | 472 MiB |

The peaks were measured on the test host while each engine carried out the
eleven steps of the actions probe; the other figures and the conditions of the
measurement are in [docs/ENGINES.md](docs/ENGINES.md).

Every attempt is measured: webdex watches the whole process tree, reports peak
memory and elapsed time, and stops an engine that goes over the budget
(256 MiB by default) and retries once on the next heavier engine.

## How it decides

1. It fetches the URL with a plain HTTP request and looks for signals: visible
   text, script weight, single-page-application shells, bot walls and APIs the
   light engines do not implement.
2. It picks the first engine of the ladder that fits those signals.
3. If the engine fails, returns an unusable page or goes over the budget, it
   stops it and retries once with the next heavier engine.

The full rules are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); how a page
that does not load is diagnosed and resolved is in
[docs/FAILURE_STRATEGY.md](docs/FAILURE_STRATEGY.md).

## Build

```bash
cargo build --release
```

webdex is a Rust program for Linux, built with Rust 1.100.1. The engines are
separate programs that webdex launches as child processes; it does not link or
redistribute their code. Install them next to each other and point webdex at
them with the environment variables below; the download and verification
commands are in [docs/INSTALL.md](docs/INSTALL.md).

## Use

```bash
# read a page as text; the metadata goes to stderr
webdex read https://example.com

# serve the same reading ability to an agent, over stdin and stdout
webdex mcp

# which engines are installed
webdex engines --json

# compare a light engine with Chrome on a list of pages
webdex corpus --file corpus/urls.txt --engine obscura --reference chrome

# find out which engines can act on a page, not only read it
webdex actions --all
```

`read` prints the content and, on the error stream, a JSON object with the
engine used, every attempt with its reason and status, peak memory, elapsed
time and what the probe saw; `--format markdown` and `--format json` change the
shape of the content, `--engine` forces one engine and `--max-memory-mb` raises
the budget of that page. The five commands, their options and their exit codes
are described in [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

As an MCP server, `webdex mcp` exposes one tool, `read_page`, with the same
parameters (`url`, `engine`, `format`, `max_memory_mb`); the result has two
blocks, the page content and a JSON block with the metadata.

```json
{
  "mcpServers": {
    "webdex": {
      "command": "webdex",
      "args": ["mcp"]
    }
  }
}
```

## Configuration

Every value has a default and an environment override; the full reference, with
the parsing rules and the settings that deserve care, is in
[docs/CONFIGURATION.md](docs/CONFIGURATION.md).

| Variable | Default | Meaning |
| --- | --- | --- |
| `WEBDEX_TINYBROWSER_BIN` | `tinybrowser` | program for the tinybrowser engine |
| `WEBDEX_LIGHTPANDA_BIN` | `lightpanda` | program for the Lightpanda engine |
| `WEBDEX_OBSCURA_BIN` | `obscura` | program for the Obscura engine |
| `WEBDEX_CHROME_BIN` | `chrome-headless-shell` | program for Chrome headless shell |
| `WEBDEX_MAX_MEMORY_MB` | `256` | memory budget for one attempt |
| `WEBDEX_TIMEOUT_SECS` | `30` | time limit for one attempt |
| `WEBDEX_PROBE_TIMEOUT_SECS` | `10` | time limit for the HTTP probe |
| `WEBDEX_CHROME_VIRTUAL_TIME_MS` | `5000` | virtual time Chrome advances before it dumps the DOM |
| `WEBDEX_USER_AGENT` | a desktop Chrome string | User-Agent of the probe |
| `WEBDEX_ALLOW_PRIVATE_NETWORK` | `false` | let engines reach loopback and private networks |
| `WEBDEX_CHROME_ARGS` | empty | extra arguments for Chrome |
| `WEBDEX_TMPDIR` | system temporary directory | where throwaway profiles go |
| `WEBDEX_E2E` | unset | runs the end-to-end suite; read only by the tests, never by the binary |

Chrome headless shell refuses to start on hosts that disable unprivileged user
namespaces and needs more memory than the default budget; both fixes are in the
troubleshooting table of [docs/INSTALL.md](docs/INSTALL.md).

## Tests

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The default suite never reaches the internet and needs no engine installed: it
serves local fixture pages and drives fake engines.

The end-to-end suite drives the real binary against the real engines. It runs
only when asked for, and only on the test host:

```bash
WEBDEX_E2E=1 cargo test --test e2e
```

The testing approach, the coverage requirement and the validation commands are
in [docs/STANDARDS.md](docs/STANDARDS.md).

## Container image

Continuous integration builds a container image when a tag is pushed: a labeled
build tag (`<type>-<issue>-<n>`, for example `feat-2-1`) or a release tag
(`v*`). The image is scanned with Trivy without blocking the build, and it is
never published and never deployed. Its default command is `webdex mcp` and its
healthcheck runs `webdex engines --json`. The details are in
[docs/INSTALL.md](docs/INSTALL.md).

## Status

Early. The first milestone delivered a command line tool and an MCP server that
read one page and report which engine was used, how much memory it cost and how
long it took. The second delivered the corpus harness, the actions probe, the
end-to-end suite and the container image. What remains open is listed in
[docs/PRODUCT_VIEW.md](docs/PRODUCT_VIEW.md); the changes of both milestones are
in [CHANGELOG.md](CHANGELOG.md).

## Documentation

| Document | What it holds |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | the read flow, the judge, the measurement rules, the corpus harness, the actions probe |
| [docs/DIAGRAMS.md](docs/DIAGRAMS.md) | the Mermaid diagrams of those flows |
| [docs/ENGINES.md](docs/ENGINES.md) | the engines, their versions, their limits and the figures measured on the test host |
| [docs/FAILURE_STRATEGY.md](docs/FAILURE_STRATEGY.md) | how a page that does not load is identified, classified and resolved |
| [docs/INSTALL.md](docs/INSTALL.md) | prerequisites, build, engines, verification, container image, troubleshooting |
| [docs/CONFIGURATION.md](docs/CONFIGURATION.md) | every environment variable, its default and its parsing rules |
| [docs/USER_GUIDE.md](docs/USER_GUIDE.md) | the five subcommands, the MCP server, the workflows and the exit codes |
| [docs/STANDARDS.md](docs/STANDARDS.md) | language, dependencies, linters, patterns, tests, naming and file structure |
| [docs/PRODUCT_VIEW.md](docs/PRODUCT_VIEW.md) | what the product must do end to end, the closed and the open milestones |
| [CHANGELOG.md](CHANGELOG.md) | the externally meaningful changes |

## License

MIT. See [LICENSE](LICENSE).

webdex drives other projects as separate processes; each engine keeps its own
license (tinybrowser MIT, Obscura Apache-2.0, Lightpanda AGPL-3.0, Chrome BSD).
