# Architecture

## The flow

```text
URL
 |
 |-- forced engine? --> attempt with that engine, no retry
 |
 |-- probe (plain HTTP, no browser)
 |     signals: text length, script weight, SPA shell, bot wall, exotic APIs
 |
 |-- choose the first engine of the ladder that fits
 |     tinybrowser -> lightpanda -> obscura -> chrome
 |
 |-- attempt: launch, read, measure, judge
 |     usable? --> return the page with its metadata
 |     failed / unusable / over budget --> retry once on the next heavier engine
 |
 `-- no engine could read it --> report every attempt and why
```

## Modules

| Module | Responsibility |
| --- | --- |
| `probe` | plain HTTP request and the signals extracted from the body |
| `classify` | the ladder, the reasons and the choice of the first engine |
| `memory` | resident memory of a process tree, sampled from `/proc` |
| `runner` | launching an engine, watching it, enforcing budget and time |
| `cdp` | a small synchronous Chrome DevTools Protocol client |
| `engines` | one adapter per engine |
| `judge` | deciding whether an attempt produced a usable page |
| `router` | probe, choose, attempt, escalate once, report |
| `mcp` | the MCP server over stdio |
| `config` | defaults and environment overrides |

## Classification

The probe fetches the URL once, without a browser, and computes:

- `text_len`: characters of visible text, with scripts, styles and comments
  removed
- `script_bytes` and `external_scripts`: the weight of the page's scripts
- `needs_javascript`: a framework shell (`id="root"`, `id="app"`, `__NEXT_DATA__`
  and similar) or more than 20 000 bytes of inline script, together with less
  than 800 characters of visible text
- `exotic_apis`: WebSocket, WebGL, service worker registration, WebRTC, `<video>`
  or `<canvas>`
- `bot_protection`: markers of a challenge page

The choice, from most demanding signal to least:

| Signal | Engine | Reason |
| --- | --- | --- |
| probe failed | obscura | `probe_failed` |
| exotic APIs | chrome | `exotic_apis` |
| bot protection | obscura | `bot_protected` |
| needs JavaScript | lightpanda | `needs_javascript` |
| anything else | tinybrowser | `static` |

A failed probe means the light engines will probably meet a wall or an error
page, so the most tolerant light engine goes first.

## Attempts and escalation

At most two attempts: the chosen engine, then the next heavier one. An attempt
ends with one status:

| Status | Meaning |
| --- | --- |
| `ok` | the page was read and is usable |
| `budget_exceeded` | the process tree went over the memory budget and was killed |
| `timed_out` | the engine hit the time limit and was killed |
| `failed` | the engine could not be started, exited with an error or reported a failure |
| `unusable` | the engine answered, but the page cannot be used |

A page is unusable when it is empty, when it has no visible text, when it is a
bot challenge, or when its visible text collapsed to less than a tenth of what
the probe saw (with at least 200 characters in the probe, so tiny pages are not
judged).

A forced engine (`--engine`) skips the probe and never escalates.

## Memory accounting

The budget applies to the whole process tree of the engine. While the engine
runs, webdex reads the kernel's high-water mark (`VmHWM`) of every process in
the tree and sums them.

- A short-lived engine that grows and exits between two samples is still
  measured correctly.
- Peaks of different processes may not coincide, so the sum is an upper bound
  of what the tree used at any one moment. For Chrome, which runs several
  processes, this makes the figure conservative.
- When the sum goes over the budget, the process group is killed with `SIGKILL`
  and the attempt is recorded as `budget_exceeded`.

## Engine adapters

Three engines read a page with a one-shot command and write the document to
standard output:

- Lightpanda: `lightpanda fetch <url> --dump html`
- Obscura: `obscura fetch <url> --dump html`, with a V8 heap cap derived from
  the budget and, when allowed, `--allow-private-network`
- Chrome headless shell: `--headless --dump-dom <url>` with a throwaway profile

tinybrowser has no one-shot command. Its adapter starts `tinybrowser daemon
serve` in its own process group with an isolated profile, opens the URL in a
new page target, connects to that page's DevTools WebSocket and evaluates
`document.readyState`, `location.href`, `document.title` and
`document.documentElement.outerHTML`. A navigation destroys the execution
context, so the adapter retries until the document is complete and is not the
blank page the target starts with.

Every adapter returns the peak memory, the duration, the exit code when there
is one, the last lines of the engine's diagnostics and, when the engine failed
after it had started, the reason. The router keeps those figures even for a
failed attempt.

## The MCP server

`webdex mcp` serves the Model Context Protocol over stdin and stdout. The
router is synchronous, so the tool runs it on a blocking worker and returns two
content blocks: the page content and the metadata as JSON. A failed read is
returned as a tool error whose text is the JSON report with every attempt.

## Known limits

- Only one page per call: no sessions, clicks, forms or screenshots.
- The one-shot engines do not report the URL after redirects; only tinybrowser
  does.
- The classification is heuristic. A page that looks static but needs JavaScript
  starts on the lightest engine and is corrected by the single escalation.
- Non-HTML resources (JSON, images, PDFs) are not read: the probe reports them
  as not HTML and the engines are not asked for them.
