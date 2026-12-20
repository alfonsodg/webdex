# webdex

A router for headless browsers: give it a URL and it picks the lightest engine
that can actually read the page, under a memory cap.

Instead of launching Chromium for every page (hundreds of megabytes each),
webdex looks at the page and chooses among four engines, from lightest to
heaviest:

| Engine | Role | Typical peak |
| --- | --- | --- |
| [tinybrowser](https://github.com/tinybrowser-dev/tinybrowser) | smallest footprint, static pages | 60–80 MiB |
| [Lightpanda](https://github.com/lightpanda-io/browser) | JavaScript without rendering | 15–55 MiB |
| [Obscura](https://github.com/h4ckf0r0day/obscura) | real JavaScript, bot-protected pages | 20–60 MiB |
| Chrome headless shell | last resort for APIs the light engines lack | 400+ MiB |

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

The full rules are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); the engines,
their versions and their limits are in [docs/ENGINES.md](docs/ENGINES.md); how a
page that does not load is diagnosed and resolved is in
[docs/FAILURE_STRATEGY.md](docs/FAILURE_STRATEGY.md).

## Build

```bash
cargo build --release
```

The engines are separate programs that webdex launches as child processes; it
does not link or redistribute their code. Install them next to each other and
point webdex at them with the environment variables below.

## Use

```bash
# read a page as text; the metadata goes to stderr
webdex read https://example.com

# markdown, or everything as one JSON object
webdex read https://example.com --format markdown
webdex read https://example.com --format json

# force an engine and raise the budget
webdex read https://example.com --engine chrome --max-memory-mb 512

# which engines are installed
webdex engines
```

The JSON output carries the content, the engine used, every attempt with its
reason and status, peak memory, elapsed time and what the probe saw.

### As an MCP server

```bash
webdex mcp
```

It speaks the Model Context Protocol over stdin and stdout and exposes one
tool, `read_page`, with the same parameters (`url`, `engine`, `format`,
`max_memory_mb`). The result has two blocks: the page content and a JSON block
with the metadata.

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

Every value has a default and an environment override.

| Variable | Default | Meaning |
| --- | --- | --- |
| `WEBDEX_TINYBROWSER_BIN` | `tinybrowser` | program for the tinybrowser engine |
| `WEBDEX_LIGHTPANDA_BIN` | `lightpanda` | program for the Lightpanda engine |
| `WEBDEX_OBSCURA_BIN` | `obscura` | program for the Obscura engine |
| `WEBDEX_CHROME_BIN` | `chrome-headless-shell` | program for Chrome headless shell |
| `WEBDEX_MAX_MEMORY_MB` | `256` | memory budget for one attempt |
| `WEBDEX_TIMEOUT_SECS` | `30` | time limit for one attempt |
| `WEBDEX_PROBE_TIMEOUT_SECS` | `10` | time limit for the HTTP probe |
| `WEBDEX_USER_AGENT` | a desktop Chrome string | User-Agent of the probe |
| `WEBDEX_ALLOW_PRIVATE_NETWORK` | `false` | let engines reach loopback and private networks |
| `WEBDEX_CHROME_ARGS` | empty | extra arguments for Chrome |
| `WEBDEX_TMPDIR` | system temporary directory | where throwaway profiles go |

A bare program name is looked up in `PATH`; a value with a slash is used as is.

### Chrome and the sandbox

Chrome headless shell refuses to start on hosts that disable unprivileged user
namespaces, which is the default on recent Ubuntu releases. Set
`WEBDEX_CHROME_ARGS=--no-sandbox` there. That removes Chrome's own sandbox, so
only use it on a host you treat as disposable or already isolated.

Chrome also needs more memory than the default budget: expect 400 MiB or more,
so pass `--max-memory-mb 512` when a page really needs it.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The test suite never reaches the internet: it serves local fixture pages and
drives fake engines.

## Status

Early. The first milestone is a command line tool and an MCP server that read
one page and report which engine was used, how much memory it cost and how long
it took. Open work is tracked in the issues.

## License

MIT. See [LICENSE](LICENSE).

webdex drives other projects as separate processes; each engine keeps its own
license (tinybrowser MIT, Obscura Apache-2.0, Lightpanda AGPL-3.0, Chrome BSD).
