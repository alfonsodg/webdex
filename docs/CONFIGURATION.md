# Configuration — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 06:30 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/CONFIGURATION.md` |

webdex has no configuration file. Every setting is an environment variable with
a default, and three commands also accept a memory budget on the command line.
This document is the full reference: what each variable means, what it defaults
to, what a wrong value does, and which settings are sensitive. How to install
webdex and the engines is in [INSTALL.md](./INSTALL.md); how to use the commands
is in [USER_GUIDE.md](./USER_GUIDE.md).

## Environment variables

In plain words: every variable below changes one thing, and leaving all of them
unset gives a working installation as long as the four engines are in your
`PATH`. A variable that cannot be understood is ignored, so a typo never breaks
a run — it just leaves the default in place.

| Variable | Type | Default | Meaning |
| --- | --- | --- | --- |
| `WEBDEX_TINYBROWSER_BIN` | string | `tinybrowser` | program for the tinybrowser engine |
| `WEBDEX_LIGHTPANDA_BIN` | string | `lightpanda` | program for the Lightpanda engine |
| `WEBDEX_OBSCURA_BIN` | string | `obscura` | program for the Obscura engine |
| `WEBDEX_CHROME_BIN` | string | `chrome-headless-shell` | program for Chrome headless shell |
| `WEBDEX_MAX_MEMORY_MB` | integer (MiB) | `256` | memory budget for one attempt of `webdex read` |
| `WEBDEX_TIMEOUT_SECS` | integer (seconds) | `30` | time limit for one attempt; also passed to Obscura as `--timeout` |
| `WEBDEX_PROBE_TIMEOUT_SECS` | integer (seconds) | `10` | time limit for the HTTP probe |
| `WEBDEX_CHROME_VIRTUAL_TIME_MS` | integer (milliseconds) | `5000` | how much virtual time Chrome advances before it dumps the DOM |
| `WEBDEX_USER_AGENT` | string | a desktop Chrome string | User-Agent the probe sends |
| `WEBDEX_ALLOW_PRIVATE_NETWORK` | flag | `false` | let engines reach loopback and private networks |
| `WEBDEX_CHROME_ARGS` | string | empty | extra arguments appended to the Chrome command line |
| `WEBDEX_TMPDIR` | path | the system temporary directory | where throwaway engine profiles go |
| `WEBDEX_E2E` | test switch | unset | runs the end-to-end suite; read only by `tests/e2e.rs`, never by the binary |

The default User-Agent is:

```text
Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36
```

### How a value is read

In plain words: webdex reads the environment once, when it starts. It is strict
about what it accepts and forgiving about what it ignores, so a broken value
falls back to the default instead of stopping the run.

- **Read once.** Every variable is read at startup (`Config::from_env` in
  `src/config.rs`); changing it later has no effect on a running process.
- **Empty values are ignored.** A variable that is unset, empty or only
  whitespace leaves the default in place.
- **Numbers must parse.** A value that is not a whole number is ignored and the
  default stays. A value is never rounded or guessed.
- **Flags are words.** `WEBDEX_ALLOW_PRIVATE_NETWORK` is true for `1`, `true`,
  `yes` and `on`, in any letter case; every other value, including an empty one,
  is false.
- **Chrome arguments are split on whitespace.** `WEBDEX_CHROME_ARGS` becomes as
  many arguments as it has words, so an argument that contains a space cannot be
  expressed this way.
- **Programs are resolved by name or by path.** A bare program name is looked up
  in `PATH`; a value that contains a slash is used as it is and only counts when
  it is a file. `webdex engines` shows what was resolved.

### Budgets and their ranges

In plain words: the memory budget is the ceiling webdex enforces on an engine;
when the engine's process tree goes over it, webdex kills the engine and the
attempt is recorded as `budget_exceeded`. The default is enough for the three
light engines and too small for Chrome.

| Command | Budget | Default | Override |
| --- | --- | --- | --- |
| `webdex read` | one attempt | 256 MiB (`WEBDEX_MAX_MEMORY_MB`) | `--max-memory-mb` |
| `webdex corpus` | one page, each side | 1024 MiB | `--max-memory-mb` |
| `webdex actions` | one engine | 1024 MiB | `--max-memory-mb` |

The budget is a whole number of mebibytes and is multiplied by 1 048 576. Chrome
headless shell needs 400 MiB or more, so a page that reaches Chrome needs a
bigger budget than the default. The Obscura adapter derives its V8 old-space cap
from the budget: half of it, clamped between 64 and 4096 MiB.

### Settings that deserve care

In plain words: three settings change what the engines are allowed to reach or
how they are isolated, and one changes the identity webdex presents to sites.
Change them deliberately.

| Setting | Why it matters |
| --- | --- |
| `WEBDEX_ALLOW_PRIVATE_NETWORK` | lets the engines open pages on loopback and private networks. It is off by default so that a page cannot make an engine read a service that is only reachable from your machine. Turn it on only for local fixtures and tests. |
| `WEBDEX_CHROME_ARGS` | appends arguments to Chrome. `--no-sandbox` removes Chrome's own sandbox; it is needed on hosts that disable unprivileged user namespaces, and it should only be used on a host you treat as disposable or already isolated. |
| `WEBDEX_USER_AGENT` | the identity the probe presents. Sites may answer differently to a different string, so a measurement is only comparable when the value stays the same. |
| `WEBDEX_TMPDIR` | where Chrome and tinybrowser write their throwaway profiles, which can hold page data. Point it at a directory you are willing to clean. |

## Examples

In plain words: these are the situations a normal installation runs into. Each
one is a small set of variables, not a file.

**The engines live in one directory.**

```bash
export WEBDEX_TINYBROWSER_BIN=/opt/engines/tinybrowser
export WEBDEX_LIGHTPANDA_BIN=/opt/engines/lightpanda
export WEBDEX_OBSCURA_BIN=/opt/engines/obscura
export WEBDEX_CHROME_BIN=/opt/engines/chrome-headless-shell
export WEBDEX_TMPDIR="$HOME/.cache/webdex"
```

**Chrome refuses to start on this host** (recent Ubuntu releases disable
unprivileged user namespaces):

```bash
export WEBDEX_CHROME_ARGS=--no-sandbox
```

**A page is served from the same machine** (a local fixture, a test server):

```bash
export WEBDEX_ALLOW_PRIVATE_NETWORK=1
```

**A heavy page needs more time and more memory.** The budget is a command-line
option, not an environment variable, because it belongs to that one page:

```bash
webdex read https://example.com --engine chrome --max-memory-mb 512
WEBDEX_TIMEOUT_SECS=90 WEBDEX_CHROME_VIRTUAL_TIME_MS=15000 webdex read https://example.com
```

**The end-to-end suite on the test host.** The suite reads the same engine
variables as the binary, plus its own switch:

```bash
WEBDEX_E2E=1 cargo test --test e2e
```

## Glossary

| Term | Definition |
| --- | --- |
| Environment variable | A named value the shell passes to a program when it starts; webdex's only way of being configured |
| Default | The value webdex uses when a variable is unset, empty or cannot be parsed |
| Flag | A variable that is only true or false; here `1`, `true`, `yes` or `on` mean true |
| Memory budget | The ceiling on the resident memory of an engine's whole process tree; going over it kills the engine |
| Mebibyte (MiB) | 1 048 576 bytes; every memory figure of webdex uses it |
| Virtual time budget | How much time Chrome is allowed to advance on its own clock before it dumps the DOM |
| Probe | The plain HTTP request webdex makes before choosing an engine; it uses `WEBDEX_USER_AGENT` and `WEBDEX_PROBE_TIMEOUT_SECS` |
| Process tree | The engine and every process it starts; the budget and the peak apply to all of them |
| Throwaway profile | The temporary browser profile an engine writes for one attempt, under `WEBDEX_TMPDIR` |
| Sandbox | The isolation Chrome puts around a page; `--no-sandbox` turns it off |
