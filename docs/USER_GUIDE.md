# User guide — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 06:30 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/USER_GUIDE.md` |

webdex reads a web page for you and tells you what it cost. It has five
commands: one reads a page, one answers questions about the engines, one
compares an engine with another on a list of pages, one checks whether the
engines can act on a page, and one serves the same reading ability to an AI
agent. This guide shows each command with an example and answers the questions
people ask first. Installing webdex is in [INSTALL.md](./INSTALL.md); every
setting is in [CONFIGURATION.md](./CONFIGURATION.md).

## Getting started

In plain words: build the program, make sure the engines are found, and read a
page. If the last command prints text, everything works.

```bash
cargo build --release
export PATH="$PWD/target/release:$PATH"
webdex engines
webdex read https://example.com
```

`webdex engines` prints one line per engine and says `installed` or `not found`.
`webdex read` prints the text of the page on your screen and a block of
information about the attempt on the error stream, so you can redirect the text
into a file and still see what happened:

```bash
webdex read https://example.com > page.txt
```

## The five commands

### `webdex read` — read one page

In plain words: give it a page and it picks the lightest engine that can read
it, prints the content, and tells you which engine it used, how much memory it
took and how long it took.

```bash
webdex read https://example.com --format markdown --max-memory-mb 512
```

| Option | Values | Default | What it does |
| --- | --- | --- | --- |
| `<url>` | an `http` or `https` page | required | the page to read |
| `--engine` | `tinybrowser`, `lightpanda`, `obscura`, `chrome` | chosen automatically | forces one engine and turns off the retry |
| `--format` | `text`, `markdown`, `json` | `text` | the shape of the content |
| `--max-memory-mb` | a whole number of MiB | 256 | the memory ceiling for this page |

With `text` and `markdown`, the content goes to standard output and the
metadata — the engine, every attempt with its reason and status, the peak
memory, the elapsed time and what the probe saw — goes to standard error as one
JSON object. With `json`, everything, content included, goes to standard output
as a single JSON object.

If no engine can read the page, the command prints the report of every attempt
on standard error and exits with status 1.

### `webdex engines` — which engines are installed

In plain words: it tells you, engine by engine, whether the program was found
and where.

```bash
webdex engines --json
```

Without `--json` it prints one line per engine: the name, `installed` or
`not found`, and the path or the program name it looked for. With `--json` it
prints an array with one object per engine, carrying `engine`, `program`,
`installed` and `path`. The same JSON is what the container image runs as its
healthcheck.

### `webdex corpus` — compare an engine with a reference on a list of pages

In plain words: it reads every page of a list twice — once with the engine you
are testing and once with a reference engine — and reports how many pages came
back with the same words.

```bash
webdex corpus --file corpus/urls.txt --engine obscura --reference chrome --report report.json
```

| Option | Default | What it does |
| --- | --- | --- |
| `--file` | `corpus/urls.txt` | the list of pages, one URL per line; `#` starts a comment |
| `--engine` | `obscura` | the engine under test |
| `--reference` | `chrome` | the engine the pages are compared with |
| `--threshold` | `0.95` | how similar the words must be for a page to pass |
| `--max-memory-mb` | 1024 | the memory ceiling for one page, on both sides |
| `--report` | standard output | where to write the JSON report |

The command prints one summary line on standard error:

```text
webdex: 200 pages, 150 compared, 105 passed, 45 failed, 50 excluded, pass rate 70.0%
```

and the full report as JSON, either on standard output or in the file given by
`--report`. A page the reference engine could not read is excluded and never
counted against the engine under test. The measured results of the project's own
lists are in [ENGINES.md](./ENGINES.md); what to do with a page that does not
load is in [FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md).

### `webdex actions` — which engines can act on a page, not only read it

In plain words: it starts an engine, gives it a small page of its own, and asks
it to do eleven things a person would do — type into a field, tick a box, click
a button, wait for something to appear, read the result. It then tells you which
steps the engine really carried out.

```bash
webdex actions --all
```

| Option | Values | Default | What it does |
| --- | --- | --- | --- |
| `--engine` | one engine name | — | probes only that engine |
| `--all` | — | — | probes every engine |
| `--json` | — | off | prints the reports as JSON instead of the matrix |
| `--max-memory-mb` | a whole number of MiB | 1024 | the memory ceiling for each engine |

You must pass `--engine` or `--all`; without either the command stops with
status 2. The default output is a matrix: one row per step, one column per
engine, and a summary line per engine with the verdict (`acts`, `partial` or
`unsupported`), the number of steps that ran, the peak memory and the time.

### `webdex mcp` — serve the reading ability to an agent

In plain words: the same page reading, offered as a tool to an AI agent that
speaks the Model Context Protocol. The command reads requests from its input
and writes answers to its output; you do not type anything into it yourself.

```bash
webdex mcp
```

It exposes one tool, `read_page`, with the same four inputs as `webdex read`:
`url`, `engine`, `format` and `max_memory_mb`. The answer has two blocks: the
page content, and the metadata as JSON. A page that cannot be read comes back
as a tool error whose text is the JSON report of every attempt.

A client is configured by pointing it at the command:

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

## Common workflows

In plain words: these are the things people do with webdex, in the order they
usually do them.

**Read a page and keep both the text and the record of the attempt.**

```bash
webdex read https://example.com > page.txt 2> page.json
```

**Read a page that only Chrome can read.** Chrome needs more memory than the
default budget, so raise it for that page:

```bash
webdex read https://example.com --engine chrome --max-memory-mb 512
```

**Find out which engine is missing before a run.**

```bash
webdex engines
```

**Compare a light engine with Chrome on your own list of pages** and keep the
report for later:

```bash
webdex corpus --file my-pages.txt --engine lightpanda --reference chrome --report lightpanda.json
```

**Check whether an engine can act on a page, not only read it**, and keep the
machine-readable answer:

```bash
webdex actions --engine obscura --json > actions-obscura.json
```

**Give an agent the tool.** Start `webdex mcp` from the client's configuration,
as shown above, and the agent calls `read_page`.

## Exit codes

In plain words: the number a command returns tells you whether it worked, and
whether the problem was the page or the way you called it.

| Code | Meaning |
| --- | --- |
| 0 | the command did what it was asked |
| 1 | the page could not be read, an engine could not be probed, the MCP server stopped with an error, or a report could not be written |
| 2 | the command was called wrongly: an unknown engine or format, `actions` without `--engine` or `--all`, an unknown corpus engine or reference, a corpus file that cannot be read or has no URLs |

## Frequently asked questions

**Which engine will it pick?** It looks at the page without a browser and picks
the lightest engine that fits what it saw; the rules are in
[ARCHITECTURE.md](./ARCHITECTURE.md). If the engine fails, returns an unusable
page or goes over the budget, webdex stops it and tries the next heavier engine
once.

**Why did my page come back empty?** An engine can answer and still give back
nothing useful — an empty document, a "prove you are human" page, or text that
collapsed to almost nothing. webdex treats all of those as unusable and says so
in the report; the classes and the next steps are in
[FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md).

**Why was the engine killed?** It went over the memory budget, or it hit the
time limit. Raise the budget with `--max-memory-mb` or the limit with
`WEBDEX_TIMEOUT_SECS`.

**Can I read a page served from my own machine?** Yes, with
`WEBDEX_ALLOW_PRIVATE_NETWORK=1`; it is off by default so that a page cannot
make an engine read a service that is only reachable from your machine.

**Does it leave anything behind?** Each attempt writes a throwaway profile under
`WEBDEX_TMPDIR` and removes it when the attempt ends. webdex keeps no history and
stores no page.

**Can it click or fill in a form?** Not with `webdex read`, which returns one
rendered page. `webdex actions` shows that the engines themselves can act on a
page, step by step.

**Does it run on macOS or Windows?** No. webdex measures memory from `/proc` and
stops engines by killing their process group, which is Linux behaviour.

## Glossary

| Term | Definition |
| --- | --- |
| Engine | One of the four headless browser programs webdex starts: tinybrowser, Lightpanda, Obscura, Chrome headless shell |
| Ladder | The engines in order from lightest to heaviest |
| Attempt | One run of one engine on one page, with its status, its peak memory and its duration |
| Peak memory | The most memory the engine's whole process tree used, in mebibytes |
| Budget | The memory ceiling webdex enforces on an attempt |
| Probe | The plain HTTP request webdex makes before choosing an engine |
| Reference engine | The engine a corpus run compares against; Chrome by default |
| Pass rate | The share of compared pages whose words are close enough to the reference's |
| Step | One thing the actions probe asks an engine to do on a page |
| Verdict | What the actions probe proved about an engine: `acts`, `partial` or `unsupported` |
| MCP | Model Context Protocol — the way an AI agent asks a program for a tool |
| Tool | What an MCP server offers; webdex offers one, `read_page` |
| Exit code | The number a command returns when it ends; 0 means success |
