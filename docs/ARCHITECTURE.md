# Architecture — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-19 |
| **Updated** | 2026-12-20 06:30 |
| **Author** | Alfonso de la Guardia Reyes |
| **Location** | `docs/ARCHITECTURE.md` |

webdex answers one question: which is the lightest headless engine that can
actually read this page, and what did reading it cost? It probes the page without
a browser, picks an engine, measures the attempt, and escalates once if the
attempt was not usable. This document explains how each part works and why it
works that way. The same flows are drawn in [DIAGRAMS.md](./DIAGRAMS.md); the
engines themselves are described in [ENGINES.md](./ENGINES.md); what happens to
a page that does not load is described in
[FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md).

## The read flow

In plain words: webdex looks at the page first, chooses an engine from a ladder
that goes from lightest to heaviest, runs it while watching its memory, and if
the result is not a usable page it tries the next heavier engine exactly once.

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

In plain words: every part of the program owns one job, and the parts that decide
things never start a process themselves — they ask an adapter, so the decisions
can be tested without a browser.

| Module | Responsibility |
| --- | --- |
| `probe` | plain HTTP request and the signals extracted from the body |
| `classify` | the ladder, the reasons and the choice of the first engine |
| `memory` | resident memory of a process tree, sampled from `/proc` |
| `runner` | launching an engine, watching it, enforcing budget and time |
| `cdp` | a small synchronous Chrome DevTools Protocol client |
| `engines` | one adapter per engine |
| `extract` | HTML to plain text, markdown, and the words a corpus compares |
| `judge` | deciding whether an attempt produced a usable page |
| `router` | probe, choose, attempt, escalate once, report |
| `corpus` | comparing an engine with a reference engine on a list of pages |
| `actions` | probing which engines can act on a page, not only read it |
| `mcp` | the MCP server over stdio |
| `config` | defaults and environment overrides |
| `error` | the error type shared by every module |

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

The second attempt carries the reason `escalated`, so a report shows which
engine was chosen first and why the router moved on. A forced engine
(`--engine`) skips the probe and never escalates.

## The judge

In plain words: an engine can answer and still give you nothing useful — an
empty document, a "prove you are human" wall, a page whose text collapsed. The
judge is the part that says so, and it says it in a fixed order so that the same
document always gets the same verdict.

`judge::judge` (`src/judge.rs`) checks an attempt in this order and stops at the
first one that matches:

1. **Over the memory budget** → `budget_exceeded`, with the peak and the budget
   in the detail.
2. **Over the time limit** → `timed_out`.
3. **The engine exited with a non-zero code** → `failed`, with the last lines of
   its diagnostics when there are any.
4. **The document is empty** → `unusable`, with the diagnostics when there are
   any.
5. **The document is a challenge or block page** → `unusable`, "the engine
   returned a bot challenge page".
6. **The document has no visible text** → `unusable`.
7. **The text collapsed** → `unusable`, when the probe saw at least 200
   characters and the rendered text is shorter than a tenth of that. Tiny pages
   are never judged by this rule.
8. Otherwise → `ok`.

A challenge page is recognised in two ways:

- **Markers only a challenge page carries** (`cf-chl-bypass`,
  `challenge-platform`, `datadome`, `enable javascript and cookies to continue`)
  count wherever they appear.
- **A short page that refuses the request** counts as well: a document with less
  than 2 000 characters of visible text that carries a captcha widget marker
  (`g-recaptcha`, `hcaptcha`) or one of the refusal phrases ("403 forbidden",
  "access denied", "you have been blocked", "pardon our interruption" and
  similar) in its visible text or in its title. The words only count on a short
  page, so an article about HTTP 403 stays an article and a news site with a
  captcha badge stays a news site.

The router also asks the judge to render the document in the shape the caller
asked for: plain text, markdown, or the text that the JSON output carries.

## Measurement rules

In plain words: every figure webdex prints follows the same rules, so a number
from one run can be compared with a number from another. The memory figure is an
upper bound on purpose — it never under-reports what an engine used.

**Memory.** The budget applies to the whole process tree of the engine. While the
engine runs, webdex reads the kernel's high-water mark (`VmHWM`) of every process
in the tree and sums them.

- A short-lived engine that grows and exits between two samples is still
  measured correctly, because the kernel keeps the high-water mark.
- Peaks of different processes may not coincide, so the sum is an upper bound
  of what the tree used at any one moment. For Chrome, which runs several
  processes, this makes the figure conservative.
- When the sum goes over the budget, the process group is killed with `SIGKILL`
  and the attempt is recorded as `budget_exceeded`.
- The sampler ticks every 5 ms, and takes an extra sample right after the
  process starts and right before it is reaped.

**Time.** One attempt has a wall-clock limit (`WEBDEX_TIMEOUT_SECS`, 30 s by
default); when it expires the process group is killed and the attempt is
`timed_out`. The HTTP probe has its own limit (`WEBDEX_PROBE_TIMEOUT_SECS`, 10 s
by default). Chrome is given a virtual time budget
(`WEBDEX_CHROME_VIRTUAL_TIME_MS`, 5 000 ms by default) so a page can finish
hydrating before the DOM is dumped.

**Budgets.** The router's default budget is 256 MiB per attempt
(`WEBDEX_MAX_MEMORY_MB`). A corpus run uses 1 024 MiB per page and per side, and
an actions probe uses 1 024 MiB per engine, because Chrome does not survive the
router's default; `--max-memory-mb` overrides the budget of the three commands
that take one. The full list of settings is in
[CONFIGURATION.md](./CONFIGURATION.md).

**Figures of a failed attempt.** The peak memory and the duration are reported
even when the attempt failed, was killed or produced nothing usable.

**Medians of a corpus run.** The medians of time and peak memory are the lower
median over every page of the run, including the pages that produced no document
(their figures are 0). They describe the whole list, not only the pages that
passed.

**Time zone of a corpus run.** When the environment has no `TZ`, a corpus run
pins `TZ=UTC` for both engines and says so on standard error. Obscura picks a
zone of its own when the environment has none and Chrome uses the host's, so a
date rendered from the local time would differ between the two engines for no
engine reason.

The figures measured on the test host are in [ENGINES.md](./ENGINES.md).

## Engine adapters and their diagnostics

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

**Where the diagnostics come from.** Every adapter returns the peak memory, the
duration, the exit code when there is one, the last lines of the engine's
diagnostics and, when the engine failed after it had started, the reason. The
router keeps those figures even for a failed attempt.

- The diagnostics are the **standard error of the engine process**, captured by
  the runner while it runs; the report keeps its **last 20 lines**.
- A one-shot engine that exits with a non-zero code reports that code; tinybrowser
  is stopped by webdex when the page is read, so it reports no exit code and
  carries an adapter error instead when the daemon failed after it started.
- The **corpus** flattens those lines into one line of at most 300 characters
  and appends it to the reason of the page, after a colon, so a report says
  which error emptied the page.
- The **actions probe** keeps the raw 20-line tail in its JSON report and prints
  a bounded one-line version in the matrix.

What each diagnostic means and what to do with it is in
[FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md).

## The corpus harness

In plain words: the harness answers "does this light engine read real pages the
way Chrome does?". It reads every page of a list twice — once with the engine
under test, once with a reference engine — and compares the words the two
renderings produced.

**What is read.** `webdex corpus` reads each URL with the engine under test and
with the reference engine through the adapters directly: no probe, no
classification, no escalation. Each side is one engine and one attempt, with the
same budget. The reference is read first, then the engine under test.

**What makes a side an error.** A side is rejected, with a reason and the
engine's diagnostics, when the attempt went over the memory budget, hit the time
limit, reported an adapter error, exited with a non-zero code, returned a
challenge page (`judge::is_challenge`) or returned a document with no visible
text.

**What is compared.** Both sides are turned into the same shape before they are
compared:

1. `extract::to_comparable_text` keeps the **visible words** of the document and
   leaves out what a plain rendering adds around them: the numbered marker after
   every link, the reference list at the end, the heading prefixes and the list
   bullets. One extra link would otherwise renumber every later marker and make
   two identical pages look different.
2. `corpus::normalize` lowercases the text and collapses every run of whitespace
   into one space.
3. `corpus::text_similarity` computes the **multiset Jaccard index** of the two
   word lists: the words they share divided by the words they have between them.
   It is 1.0 for identical texts and 0.0 when they share nothing.

A page **passes** when its similarity reaches the threshold, 0.95 by default
(`--threshold`).

**How a page ends.**

| Status | Meaning |
| --- | --- |
| `pass` | the engine's words are close enough to the reference's |
| `fail` | the engine read the page, but its words differ too much |
| `engine_error` | the engine could not produce a comparable document |
| `reference_error` | the reference could not, so there is nothing to compare against |

A page the reference could not read carries the reason `reference: …` and no
figures at all; it is never counted as an engine failure.

**What the report carries.** The summary counts the pages, the compared pages
(passed plus failed), the passed, the failed, the excluded (the pages the
reference could not read) and the pass rate, which is passed over compared. It
also carries the lower median of time and peak memory for both sides, and one
entry per page with the URL, the status, the similarity, both peaks, both times
and the reason when the page is not a pass. The summary line goes to standard
error; the JSON report goes to standard output, or to `--report <path>`.

The page lists live in `corpus/urls.txt` (the general baseline, 200 pages) and
`corpus/peru.txt` (55 Peruvian pages, kept apart so the baseline stays
comparable). The measured results are in [ENGINES.md](./ENGINES.md); the pages
that did not load are classified in
[FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md).

## The actions probe

In plain words: reading a page is not the same as being able to act on it.
The probe starts one engine, gives it a small page of its own, and asks it to do
eleven things a real user would do — type, click, wait, read — and reports which
of them the engine really carried out.

**What it runs against.** `webdex actions` serves its own fixture page from
loopback (`src/actions/fixture.rs`): a form with a text field, a checkbox, a
select, a button and a submit button. Every action leaves a trace the page can
be asked about, so a later step reads what the engine really did — typing sets
`data-typed` on the field, the button appends an element `#done`, and the form
sends its field to `/submit`, which echoes the query back in `#sent`.

**How the engine is started.** One engine is started in CDP mode on a free
loopback port and a page session is opened on it. The command line of each
engine in this mode is:

| Engine | Command |
| --- | --- |
| tinybrowser | `daemon serve --profile <name> --port 0 --log-level warn`, with an isolated profile and runtime directory |
| Lightpanda | `serve --host 127.0.0.1 --port <port>` |
| Obscura | `serve --port <port> --allow-private-network` (the probe only ever points the engine at its own fixture) |
| Chrome headless shell | `--headless --disable-gpu --user-data-dir=<throwaway> --remote-debugging-port=<port> --window-size=1280,720 about:blank`, plus `WEBDEX_CHROME_ARGS` |

**The plan.** Eleven steps, in this order:

1. `evaluate document.title`
2. `type #name | webdex`
3. `read #name@data-typed`
4. `click #agree`
5. `click #choice`
6. `click #go`
7. `waitFor #done`
8. `read #done`
9. `click #send`
10. `waitFor #sent`
11. `read #sent`

**How each step is carried out.** A step is one of five kinds: `evaluate` runs a
JavaScript expression, `type` focuses the element, sends the text through the
input domain and checks that the element really took it, `click` sends real
mouse events at the centre of the element's box and gives the page a moment to
react, `waitFor` polls until the selector matches an element, and `read` returns
the visible text of the element or one of its attributes (`#name@data-typed`).

**What is reported.** Every step is reported on its own with what it produced or
why it failed, and a step that fails never stops the ones after it. The verdict
of an engine is `acts` when every step ran, `partial` when some ran and some
failed, and `unsupported` when none ran or the engine could not be driven at
all. The report also carries the peak memory, the duration, the error that
prevented the engine from being driven and the last lines of its diagnostics.
The default budget is 1 024 MiB per engine; the command needs `--engine <name>`
or `--all`, and `--json` prints the reports instead of the matrix.

The library exposes `actions::probe_url`, which runs any list of steps against
any URL; the command line only runs the built-in plan against the built-in
fixture. The measured results are in [ENGINES.md](./ENGINES.md).

## The MCP server

`webdex mcp` serves the Model Context Protocol over stdin and stdout. The
router is synchronous, so the tool runs it on a blocking worker and returns two
content blocks: the page content and the metadata as JSON. A failed read is
returned as a tool error whose text is the JSON report with every attempt. How
to connect a client is in [USER_GUIDE.md](./USER_GUIDE.md).

## Known limits

- Only one page per call: no sessions, clicks, forms or screenshots. The actions
  probe shows that the engines can act on a page; `webdex read` still returns a
  single rendered document.
- The one-shot engines do not report the URL after redirects; only tinybrowser
  does.
- The classification is heuristic. A page that looks static but needs JavaScript
  starts on the lightest engine and is corrected by the single escalation.
- Non-HTML resources (JSON, images, PDFs) are not read: the probe reports them
  as not HTML and the engines are not asked for them.
- The corpus compares words, not layout: a page whose text matches but whose
  rendering differs still passes.
- The actions probe measures what an engine can do on the probe's own fixture;
  it says nothing about a specific site.

## Glossary

| Term | Definition |
| --- | --- |
| Probe | The plain HTTP request webdex makes before choosing an engine; it never starts a browser |
| Signals | What the probe measured in the page: visible text length, script weight, JavaScript need, exotic APIs, bot protection |
| Ladder | The engines in order from lightest to heaviest: tinybrowser, Lightpanda, Obscura, Chrome |
| Attempt | One run of one engine on one page, with its status, its peak memory and its duration |
| Escalation | The single retry on the next heavier engine after an attempt that was not usable |
| Judge | The rules that decide whether an attempt produced a usable page |
| Challenge page | A document that asks the visitor to prove it is human instead of showing the page |
| Block page | A short document that says the request was refused, recognised by its wording or by a captcha widget |
| Collapse | A rendered document whose visible text is less than a tenth of what the probe saw |
| Peak memory | The sum of the kernel's high-water mark (`VmHWM`) over every process of the engine's tree |
| High-water mark | The highest resident memory a process ever reached, kept by the kernel even after the process exits |
| Comparable text | The visible words of a document, without link markers, reference lists, heading prefixes or bullets |
| Multiset Jaccard | The similarity used by the corpus: shared words divided by the words the two texts have between them, counting repeats |
| Reference engine | The engine a corpus run compares against; Chrome by default |
| Engine error | A corpus page the engine under test could not turn into a comparable document |
| Reference error | A corpus page the reference engine could not read; it is excluded, never counted as an engine failure |
| CDP | Chrome DevTools Protocol — the JSON over WebSocket protocol webdex uses to drive an engine |
| Fixture | The page the actions probe serves from loopback and acts on |
| Verdict | What an actions probe proved about an engine: `acts`, `partial` or `unsupported` |
| Diagnostics tail | The last 20 lines of an engine's standard error, kept for the report |
