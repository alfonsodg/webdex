# Standards — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 06:30 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/STANDARDS.md` |

This document says how webdex is written, checked and tested. It is the rulebook
a developer reads before touching the code: the language and the toolchain, the
dependencies, the linters, the patterns the code follows, the tests and the
names. The rules of the project that are not about code — branches, issues,
roles, environments — live in `AGENTS.md`, which is generated from
`project-rules.yml` and is never edited by hand.

## Language and runtime

In plain words: webdex is one program written in Rust that runs on Linux. There
is no service behind it and nothing to deploy; you build a single binary and run
it.

| Item | Value | Where it is fixed |
| --- | --- | --- |
| Language | Rust | `Cargo.toml` → `edition = "2024"` |
| Toolchain | `rustc` 1.100.1 | `Cargo.toml` → `rust-version`, `.github/workflows/ci.yml`, `Dockerfile` |
| Package manager | `cargo` 1.100.1 | same toolchain |
| Crate layout | one library (`src/lib.rs`) and one binary (`src/main.rs`, `webdex`) | `src/` |
| Platform | Linux | `src/memory.rs` reads `/proc`, `src/runner.rs` uses Unix process groups |

The toolchain is pinned in three places that must move together: the
`rust-version` field of `Cargo.toml` (the minimum supported Rust version), the
`dtolnay/rust-toolchain@1.100.1` step of the continuous integration workflow, and
the `rust:1.100.1-bookworm` builder image of the `Dockerfile`. The latest stable
release is the baseline of the project; a component that stays behind is a
recorded exception with a reason and a review date, never a habit.

The code is Unix-only on purpose: measuring an engine's memory means reading
`/proc/<pid>/status`, and stopping an engine that goes over the budget means
killing its process group. Neither exists on Windows, and the `/proc` layout
used here is the Linux one.

## Package manager and dependency policy

In plain words: every library webdex uses is written down with its exact version,
so a build today and a build next month use the same code. Nothing is downloaded
at build time beyond those pinned libraries, and the engines are not libraries at
all — they are separate programs webdex starts.

`cargo` resolves the dependencies and `Cargo.lock` is committed, so a build is
reproducible. Every direct dependency in `Cargo.toml` is pinned with an exact
version (`=X.Y.Z`); the word `latest` never appears in a manifest, a lock file,
a Dockerfile or a document.

| Dependency | Version | What it does |
| --- | --- | --- |
| `clap` | 4.6.10 (derive) | the command line and its five subcommands |
| `html2markdown` | 0.3.0 | the `markdown` output format |
| `html2text` | 0.17.4 | the visible text of a document |
| `libc` | 0.2.192 | killing the process group of an engine |
| `rmcp` | 3.16.0 (`base64`, `macros`, `server`, `transport-io`) | the MCP server over stdin and stdout |
| `schemars` | 1.2.3 | the JSON schema of the MCP tool arguments |
| `serde` | 1.0.230 (derive) | serializing the reports |
| `serde_json` | 1.0.157 | JSON output and CDP messages |
| `tokio` | 1.54.2 (`macros`, `rt-multi-thread`) | the async runtime of the MCP server only |
| `tungstenite` | 0.30.0 | the WebSocket of the Chrome DevTools Protocol client |
| `ureq` | 3.6.0 | the HTTP probe and the engine endpoints |
| `url` | 2.5.9 | validating that a page is `http` or `https` |

The four headless engines are **not** dependencies: webdex launches them as child
processes and never links or redistributes their code. Their versions and
licenses are in [ENGINES.md](./ENGINES.md).

Dependency policy, from `project-rules.yml`:

- **Baseline**: the latest stable release of each component.
- **Review cadence**: monthly, on the first Saturday.
- **Security patches**: within 7 days of the alert; no user approval needed.
- **Major upgrades**: only inside the window from 2027-01-05 to 2027-01-19.
- **Change path**: an issue first, then the change; a version is never edited by
  hand in a manifest without that issue.

## Linters and formatters

In plain words: three tools decide whether the code is acceptable — one formats
Rust, one hunts for Rust mistakes, one checks the Markdown documents. All three
must be silent before a change is considered done.

| Tool | Command | Configuration |
| --- | --- | --- |
| rustfmt | `cargo fmt --check` | `rustfmt.toml` (`edition = "2024"`) |
| clippy | `cargo clippy --all-targets -- -D warnings` | warnings are errors |
| markdownlint | `markdownlint <file>` | `.markdownlint.json` |

`markdownlint` runs with the repository configuration, which turns off
`MD013` (line length), `MD033` (inline HTML), `MD040` (fenced code language),
`MD041` (first line heading), `MD046` (code block style), `MD060`, and keeps
`MD024` limited to sibling headings. Every document in the repository must pass
it.

Size limits from `project-rules.yml`: a file has a **soft** limit of 300 lines
and a **hard** limit of 500. The largest source file today is `src/main.rs` with
350 lines and the largest test file is `tests/corpus.rs` with 492, so nothing
crosses the hard limit; a file that grows past the soft limit is a signal to
split it, not a failure.

Continuous integration (`.github/workflows/ci.yml`) runs the same three checks on
every push to `main` and on every pull request: the `fmt`, `clippy` and `test`
jobs. Green means those three jobs are green on the commit.

## Code patterns

In plain words: the code is organised so that every engine is a small adapter
that returns plain data, and so that the parts that decide things (the router,
the corpus, the actions probe) can be tested without starting a real browser.

- **One module per concern, documented at the top.** Every module in `src/`
  opens with a `//!` comment that says what it owns, and its constants are
  declared first with a doc comment that says what the number means.
- **Adapters return data, never decisions.** An engine adapter turns "read this
  URL" into a child process and returns an `AttemptOutput` (`src/engines/mod.rs`):
  the document, the peak memory, the duration, the exit code, the last lines of
  the engine's diagnostics and, when the engine failed after it started, the
  reason. Deciding whether that is a usable page is the judge's job.
- **Child processes go through one path.** `CommandSpec` describes a command and
  `Monitored` (`src/runner.rs`) spawns it in its own process group, samples the
  memory of the whole tree, enforces the budget and the time limit, and collects
  the output. No module spawns a process directly.
- **Inversion of control for the reader.** The router and the corpus take a
  `&dyn PageReader` (`src/router.rs`). The binary passes `RealReader`, which
  calls the real adapters; the tests pass a scripted reader, so the decision
  logic is tested without an engine.
- **Synchronous core, async only at the edge.** Everything that reads a page is
  synchronous. Only `src/mcp.rs` is async: it runs on a Tokio multi-thread
  runtime and moves the router to a blocking worker with
  `tokio::task::spawn_blocking`.
- **One error type.** `Error` (`src/error.rs`) covers configuration, probe,
  engine, CDP, I/O and JSON failures, with `From` conversions for the two
  library errors. A page that cannot be read is not an error string: the router
  returns a `ReadFailure` that carries every attempt.
- **Reports are serializable structs.** Every report (`ReadResult`,
  `CorpusReport`, `EngineReport`) derives `Serialize` with `snake_case` field
  names, so the JSON the command line prints is the structure itself.
- **Unsafe is rare and justified.** The only `unsafe` blocks are the
  `libc::killpg` calls that stop a process group and the `std::env::set_var`
  that pins the time zone of a corpus run; each carries a `// SAFETY:` comment.

## Testing approach and commands

In plain words: the normal test run needs no browser and no internet — it serves
its own pages from the machine and drives fake engines. A second suite drives the
real binary against the real engines, and it only runs when you ask for it, on
the test host.

### The default suite

```bash
cargo test
```

There are no `#[cfg(test)]` modules inside `src/`: every test is an integration
test under `tests/`. They share `tests/common/mod.rs`, which provides a loopback
HTTP fixture server, a fake Chrome DevTools Protocol server, throwaway shell
scripts that stand in for engines, and a temporary directory that removes itself.
Nothing in the suite leaves the machine or needs an engine installed.

| File | What it pins |
| --- | --- |
| `tests/classify.rs` | which engine goes first for each kind of page |
| `tests/router.rs` | choose, attempt, escalate once, report |
| `tests/judge.rs` | which rendered documents count as a usable page |
| `tests/engines_cli.rs` | the one-shot adapters (Lightpanda, Obscura, Chrome) |
| `tests/tinybrowser.rs` | the tinybrowser adapter against a fake daemon and a fake CDP server |
| `tests/runner.rs` | running a child process under a memory budget and a time limit |
| `tests/memory.rs` | memory sampling and the budget kill |
| `tests/corpus.rs` | the corpus harness: statuses, similarity, reasons, summary |
| `tests/actions.rs` | the actions probe: step parsing, per-step results, failure path |
| `tests/mcp.rs` | the MCP server over stdin and stdout, driven as a child process |

### The end-to-end suite

```bash
WEBDEX_E2E=1 cargo test --test e2e
```

`tests/e2e.rs` drives the real `webdex` binary against the real engines. Every
test returns early unless `WEBDEX_E2E` is exactly `1`, and a test whose engine is
not installed skips itself with a message instead of failing, so the default
`cargo test` stays fast and needs nothing installed. The pages are served from
loopback; the suite never reaches the internet. It covers a read in every format
with each engine, the engine list, a corpus run on three local pages, an actions
probe and a full MCP session.

This suite runs **only on the test host** recorded in `INFRA.md`, with the
engines installed and pointed at by the `WEBDEX_*` variables. It is never run on
a developer workstation without the user's explicit authorization.

### Coverage

The project requires at least **70%** of lines covered (`project-rules.yml` →
`code_policy.coverage_minimum`). The measurement of this milestone, taken on the
test host, is **74–75%** of lines, above the minimum. That figure is the default
suite alone: the end-to-end suite needs the engines installed and was not part
of the run. The repository pins no coverage tool and configures none, so the
command is the one the test host provides for line coverage; the figure, not the
tool, is what the project records.

### The validation set

A change is validated with the three commands the project declares, in this
order:

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

## Naming conventions

In plain words: names follow the habits of the Rust world, and the names that
appear outside the code — engines, settings, files, commits — are spelled the
same way everywhere so that a command, a JSON field and a document agree.

| Thing | Convention | Example |
| --- | --- | --- |
| Modules, functions, variables | `snake_case` | `read_side`, `peak_rss_bytes` |
| Types and enum variants | `CamelCase` | `AttemptOutput`, `PageStatus::EngineError` |
| Constants | `SCREAMING_SNAKE_CASE` | `DEFAULT_MAX_MEMORY_MB` |
| Engine names (command line and JSON) | lowercase, one word | `tinybrowser`, `lightpanda`, `obscura`, `chrome` |
| JSON fields and enum values | `snake_case` | `engine_error`, `reference_peak_rss_bytes` |
| Environment variables | `WEBDEX_` prefix, uppercase | `WEBDEX_CHROME_VIRTUAL_TIME_MS` |
| Documents | UPPERCASE name, lowercase `.md` | `docs/FAILURE_STRATEGY.md` |
| Commits | Conventional Commits with the issue | `feat(corpus): carry the engine's diagnostics into the report (#2)` |
| Commit body | the issue reference | `Ref #2` |
| Branches | `<type>/<issue>-<slug>` | `feat/2-corpus-harness` |
| Build tags | `<type>-<issue>-<n>` or `v*` | `feat-2-1`, `v0.1.0` |

## File structure overview

In plain words: the repository is one crate. `src/` holds the program, `tests/`
holds the tests, `corpus/` holds the page lists, `docs/` holds the documents, and
`.github/workflows/` holds the two pipelines.

```text
webdex/
├── Cargo.toml                  manifest: exact dependency versions, edition, MSRV
├── Cargo.lock                  committed resolution of every dependency
├── Dockerfile                  multi-stage image: builder and non-root runtime
├── LICENSE                     MIT
├── README.md                   what the tool is and how to use it
├── CHANGELOG.md                externally meaningful changes
├── project-rules.yml           source of the generated AGENTS.md
├── rustfmt.toml                formatter configuration (edition 2024)
├── .markdownlint.json          Markdown linter configuration
├── .dockerignore               what the image build may see
├── .github/workflows/
│   ├── ci.yml                  fmt, clippy and test on main and on pull requests
│   └── container.yml           image build on a tag push, plus a non-blocking scan
├── corpus/
│   ├── urls.txt                200 public pages: the general baseline
│   └── peru.txt                55 Peruvian pages, kept apart from the baseline
├── docs/                       the documents of the project
├── src/
│   ├── lib.rs                  the library: every module is public
│   ├── main.rs                 the command line: five subcommands
│   ├── config.rs               defaults and environment overrides
│   ├── classify.rs             the engine ladder and the choice of the first engine
│   ├── probe.rs                plain HTTP request and the signals of a page
│   ├── router.rs               probe, choose, attempt, escalate once, report
│   ├── judge.rs                whether an attempt produced a usable page
│   ├── extract.rs              HTML to text, markdown and comparable words
│   ├── engines/
│   │   ├── mod.rs              the adapter contract and binary resolution
│   │   ├── cli.rs              Lightpanda, Obscura and Chrome (one-shot commands)
│   │   └── tinybrowser.rs      tinybrowser, driven as a daemon over CDP
│   ├── runner.rs               child process, memory watch, time limit
│   ├── memory.rs               resident memory of a process tree, from /proc
│   ├── cdp.rs                  a small synchronous CDP client
│   ├── corpus.rs               compare an engine with a reference on a list of pages
│   ├── actions.rs              the actions probe
│   ├── actions/
│   │   ├── fixture.rs          the page the probe acts on, served from loopback
│   │   ├── launch.rs           starting one engine in CDP mode
│   │   ├── steps.rs            the steps and what each one answered
│   │   └── drive.rs            running the steps over CDP
│   ├── mcp.rs                  the MCP server over stdin and stdout
│   └── error.rs                the error type shared by every module
└── tests/                      integration tests, the end-to-end suite and helpers
```

## Glossary

| Term | Definition |
| --- | --- |
| MSRV | Minimum Supported Rust Version — the oldest `rustc` that builds the crate, declared as `rust-version` in `Cargo.toml` |
| Edition | The Rust language edition the crate is compiled with; here `2024`, which also drives `rustfmt` |
| Pinned dependency | A dependency written with an exact version (`=4.6.10`), so a build never drifts to a newer release |
| Lock file | `Cargo.lock`, the committed resolution of every dependency of the build |
| Linter gate | A check that must be silent before a change is accepted: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `markdownlint` |
| Soft limit | The file length (300 lines) that signals a file should be split; the hard limit (500) may not be crossed |
| Integration test | A test under `tests/` that uses the crate as a library; every webdex test is one |
| End-to-end suite | `tests/e2e.rs`, which drives the real binary and the real engines and runs only with `WEBDEX_E2E=1` on the test host |
| Coverage | The share of lines executed by the tests; the project minimum is 70% |
| Conventional Commits | The commit message format `<type>(<scope>): <subject> (#issue)` |
| Build tag | The tag that makes continuous integration build a container image: `<type>-<issue>-<n>` or `v*` |
