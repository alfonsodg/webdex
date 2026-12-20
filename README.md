# webdex

<div align="center">
  <img src="docs/images/logo.svg" alt="webdex" width="320">
  <br><br>
  <a href="https://github.com/alfonsodg/webdex/actions/workflows/ci.yml"><img src="https://github.com/alfonsodg/webdex/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/alfonsodg/webdex/actions/workflows/container.yml"><img src="https://github.com/alfonsodg/webdex/actions/workflows/container.yml/badge.svg" alt="Container image"></a>
  <a href="https://github.com/alfonsodg/webdex/releases"><img src="https://img.shields.io/github/v/release/alfonsodg/webdex?label=release" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1-orange.svg" alt="Rust 1.100.1">
</div>

**Read a web page with the lightest headless engine that can actually read it, and know exactly what the attempt cost.**

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-19 |
| **Updated** | 2026-12-20 10:09 |
| **Author** | Alfonso de la Guardia Reyes |
| **Location** | `README.md` |

A headless Chromium spends 400 to 600 MiB on every page it opens. Most pages do
not need one. webdex looks at the page first, picks the lightest engine that can
read it, measures the whole process tree while it works, and hands the page to
the next heavier engine once if that engine fails or goes over the budget. A
static page costs about 59 MiB; the metadata of every attempt comes back with
the content.

## Why webdex

- **One ladder, four engines.** tinybrowser, Lightpanda, Obscura and Chrome
  headless shell, from lightest to heaviest; the router picks the first one that
  fits the signals of the page.
- **Every attempt is measured.** Peak memory of the engine's whole process tree,
  elapsed time, and the reason an engine was chosen, dropped or replaced.
- **It escalates once, not forever.** An engine that fails, returns an unusable
  page or goes over the budget is stopped, and the page is retried on the next
  heavier engine.
- **It speaks MCP.** An agent calls one tool, `read_page`, and gets the page
  plus the same metadata a person sees on the command line.
- **It measures itself.** A corpus harness compares an engine with Chrome on
  real pages, and a probe shows which engines can act on a page and not only
  read it.

| Engine | Role | Measured peak |
| --- | --- | --- |
| [tinybrowser](https://github.com/tinybrowser-dev/tinybrowser) | smallest footprint, static pages | 59 MiB |
| [Lightpanda](https://github.com/lightpanda-io/browser) | JavaScript without rendering | 25 MiB |
| [Obscura](https://github.com/h4ckf0r0day/obscura) | real JavaScript, bot-protected pages | 46 MiB |
| Chrome headless shell | last resort for APIs the light engines lack | 469 MiB |

The peaks were measured on the test host while each engine carried out the
eleven steps of the actions probe; the conditions of the measurement are in
[docs/ENGINES.md](docs/ENGINES.md).

## How it decides

1. It fetches the URL with a plain HTTP request and looks for signals: visible
   text, script weight, single-page-application shells, bot walls and APIs the
   light engines do not implement.
2. It picks the first engine of the ladder that fits those signals.
3. If the engine fails, returns an unusable page or goes over the budget
   (256 MiB by default), it stops it and retries once with the next heavier
   engine.

The full rules are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); the diagrams
of the flows are in [docs/DIAGRAMS.md](docs/DIAGRAMS.md); how a page that does
not load is diagnosed and resolved is in
[docs/FAILURE_STRATEGY.md](docs/FAILURE_STRATEGY.md).

## Install

From a release package (a static Linux binary for `x86_64`):

```bash
# Debian and derivatives
sudo dpkg -i webdex_0.1.0-1_amd64.deb

# Fedora, RHEL and derivatives
sudo rpm -i webdex-0.1.0-1.x86_64.rpm

# anywhere: the tarball, verified with its checksum
tar -xzf webdex-0.1.0-x86_64-unknown-linux-musl.tar.gz
sha256sum -c webdex-0.1.0-x86_64-unknown-linux-musl.tar.gz.sha256

# Arch Linux, from the AUR
yay -S webdex-bin
```

Or from the sources:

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

The five commands, their options and their exit codes are described in
[docs/USER_GUIDE.md](docs/USER_GUIDE.md).

## Examples

Every output below was produced on the test host by the released build; the
captures are screenshots of those runs.

### Reading one page

![webdex read: the text of the page and the metadata of the attempt](docs/images/read.png)

The content goes to standard output and the metadata to standard error, so a
script can keep one and inspect the other:

```text
$ webdex read https://example.com
This domain is for use in documentation examples without needing permission. This is not a service;
avoid relying on it for testing and monitoring purposes.
…
```

```json
{
  "attempts": [
    {
      "detail": null,
      "duration_ms": 672,
      "engine": "tinybrowser",
      "peak_rss_bytes": 65081344,
      "reason": "static",
      "status": "ok"
    }
  ],
  "budget_bytes": 268435456,
  "duration_ms": 784,
  "engine": "tinybrowser",
  "final_url": "https://example.com/",
  "peak_rss_bytes": 65081344,
  "probe": { "ok": true, "status": 200, "signals": { "text_len": 186, "needs_javascript": false } },
  "title": "Example Domain",
  "url": "https://example.com"
}
```

### Which engines are installed

```text
$ webdex engines --json
[
  { "engine": "tinybrowser", "installed": true, "program": "/…/tinybrowser" },
  { "engine": "lightpanda",  "installed": true, "program": "/…/lightpanda" },
  { "engine": "obscura",     "installed": true, "program": "/…/obscura" },
  { "engine": "chrome",      "installed": true, "program": "/…/chrome-headless-shell" }
]
```

The real output prints each entry on several lines and repeats the path; here
the entries are on one line each and the paths are shortened.

### Comparing an engine with Chrome

![webdex corpus on three pages](docs/images/corpus.png)

The capture is a three-page run. The run of the general list on 2026-12-20
printed:

```text
$ webdex corpus --file corpus/urls.txt --engine obscura --reference chrome
webdex: corpus runs both engines with TZ=UTC
webdex: 167 pages, 149 compared, 102 passed, 47 failed, 18 excluded, pass rate 68.5%
```

A page the reference engine could not read is excluded, never counted against
the engine under test. One pass is noisy, so a change only counts after two
runs agree.

### Which engines can act on a page

![webdex actions: the eleven steps per engine](docs/images/actions.png)

```text
tinybrowser: acts (11/11 steps, peak 59 MiB, 0.9 s)
lightpanda: acts (11/11 steps, peak 25 MiB, 0.7 s)
obscura: acts (11/11 steps, peak 46 MiB, 0.8 s)
chrome: acts (11/11 steps, peak 469 MiB, 1.1 s)
```

### As an MCP server

`webdex mcp` exposes one tool, `read_page`, with the same parameters (`url`,
`engine`, `format`, `max_memory_mb`); the result has two blocks, the page
content and a JSON block with the metadata.

```text
$ printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"demo","version":"1"}}}' | webdex mcp
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"webdex","version":"0.1.0"},"instructions":"Read a web page with the lightest headless engine that can handle it. …"}}
```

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

## Packages and releases

Pushing a tag that starts with `v` builds the static binary and publishes a
GitHub Release with three packages and a checksum: a `.tar.gz` for any Linux
`x86_64`, a `.deb` and an `.rpm`. The same tag builds the container image.
Nothing is deployed. The workflow is `.github/workflows/release.yml`, and
[docs/INSTALL.md](docs/INSTALL.md) explains how to install and verify a package.

Arch users install `webdex-bin` from the AUR; its `PKGBUILD` is in
`packaging/aur/webdex-bin/`, and `.github/workflows/aur.yml` pushes it to the
AUR, with the generated `.SRCINFO`, on every release once the maintainer's
deploy key is configured.

```bash
git tag v0.1.0 && git push origin v0.1.0
```

## Container image

Every tag builds a container image and publishes it to the GitHub Container
Registry; the image is scanned with Trivy and never deployed.

```bash
# the image of the current release
docker pull ghcr.io/alfonsodg/webdex:v0.1.0

# serve the reading ability to an agent over stdin and stdout
docker run --rm -i ghcr.io/alfonsodg/webdex:v0.1.0

# what the image knows about its engines (none: it carries only the binary)
docker run --rm ghcr.io/alfonsodg/webdex:v0.1.0 engines --json
```

The image carries the static binary, the trust store and a temporary directory,
and nothing else: no engine is inside it. To read pages from a container, mount
the engines and point webdex at them with the `WEBDEX_*` variables; the details
are in [docs/INSTALL.md](docs/INSTALL.md).

## Status

The first release, `0.1.0`, delivers the command line tool, the MCP server, the
corpus harness, the actions probe, the end-to-end suite, the container image and
the release packages. On the general list of 167 real pages, Obscura reads
68.5% to 71.1% of the compared pages the way Chrome does; the gaps are engine
defects tracked in the fork's issue tracker. What remains open is listed in
[docs/PRODUCT_VIEW.md](docs/PRODUCT_VIEW.md); the changes are in
[CHANGELOG.md](CHANGELOG.md).

## Documentation

| Document | What it holds |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | the read flow, the judge, the measurement rules, the corpus harness, the actions probe |
| [docs/DIAGRAMS.md](docs/DIAGRAMS.md) | the Mermaid diagrams of those flows, the failure workflow and the release |
| [docs/ENGINES.md](docs/ENGINES.md) | the engines, their versions, their limits and the figures measured on the test host |
| [docs/FAILURE_STRATEGY.md](docs/FAILURE_STRATEGY.md) | how a page that does not load is identified, classified and resolved |
| [docs/INSTALL.md](docs/INSTALL.md) | packages, prerequisites, build, engines, verification, container image, troubleshooting |
| [docs/CONFIGURATION.md](docs/CONFIGURATION.md) | every environment variable, its default and its parsing rules |
| [docs/USER_GUIDE.md](docs/USER_GUIDE.md) | the five subcommands, the MCP server, the workflows and the exit codes |
| [docs/STANDARDS.md](docs/STANDARDS.md) | language, dependencies, linters, patterns, tests, naming and file structure |
| [docs/PRODUCT_VIEW.md](docs/PRODUCT_VIEW.md) | what the product must do end to end, the closed and the open milestones |
| [CHANGELOG.md](CHANGELOG.md) | the externally meaningful changes |

## License

MIT. See [LICENSE](LICENSE).

webdex drives other projects as separate processes; each engine keeps its own
license (tinybrowser MIT, Obscura Apache-2.0, Lightpanda AGPL-3.0, Chrome BSD).
