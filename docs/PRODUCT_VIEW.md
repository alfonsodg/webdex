# Product view — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 09:56 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/PRODUCT_VIEW.md` |

This document says what webdex must do from end to end, what it has already
done, and what is still open. It is the source of the work plan: milestones and
issues derive from it, never from loose conversation. How the parts work is in
[ARCHITECTURE.md](./ARCHITECTURE.md); the measured figures are in
[ENGINES.md](./ENGINES.md).

## Purpose and problem

In plain words: reading one web page with a real browser costs hundreds of
megabytes, and most pages do not need one. webdex reads the page with the
lightest engine that can actually read it, and tells you what the attempt cost.

The problem it solves: a headless Chromium costs 400 MiB or more per page, while
a light engine can read the same page for a fraction of that — but a light
engine gives up things a real browser has, and fails on some pages. Choosing by
hand is impossible at scale, and choosing always the heaviest engine wastes
memory on every page.

For whom:

- **A developer or a script** that needs the text, markdown or JSON of a page
  and wants to know which engine read it and what it cost.
- **An AI agent** that needs a page as a tool call, through the Model Context
  Protocol.
- **The maintainer of the project**, who measures whether a light engine reads
  real pages the way Chrome does.

## Users and roles

In plain words: everybody who uses webdex reads pages; only the maintainer
measures engines, and only the owner decides what the project takes on next.

| Role | Can | Cannot |
| --- | --- | --- |
| Reader (person or script) | read a page as text, markdown or JSON; force an engine; raise the memory budget of one page; list the installed engines | act on a page, keep a session, read a non-HTML resource |
| Agent (MCP client) | call `read_page` with a URL, an engine, a format and a budget | do anything `webdex read` cannot do |
| Maintainer | run the corpus and the actions probe on the test host, change the code, re-measure | deploy anything; the project is not deployed |
| Owner | approve changes, close issues, decide which open milestone comes next | — |

## End-to-end flow

In plain words: this is the whole life of a page read, step by step, with what
goes wrong at each step.

```text
Actor: a person, a script or an agent
  |
  | 1. input: url, optional engine, format, memory budget
  v
webdex read  /  read_page (MCP)
  |
  | 2. probe: one plain HTTP request, no browser
  |      output: signals (visible text, script weight, SPA shell, bot wall, exotic APIs)
  |      failure: the request fails or the answer is not HTML
  |               -> the most tolerant light engine goes first
  v
classifier
  |
  | 3. choose the first engine of the ladder that fits the signals
  |      tinybrowser -> lightpanda -> obscura -> chrome
  |      output: engine + reason (static, needs_javascript, bot_protected,
  |              exotic_apis, probe_failed, forced)
  v
attempt
  |
  | 4. launch the engine, watch the memory of its whole process tree, read the document
  |      failure: over budget -> kill the process group
  |               time limit  -> kill the process group
  |               engine error or non-zero exit -> failed
  v
judge
  |
  | 5. decide whether the document is a usable page
  |      failure: empty document, challenge or block page, no visible text,
  |               text collapsed to less than a tenth of what the probe saw
  |               -> unusable
  v
result
  |
  | 6a. usable   -> content + metadata (engine, every attempt, peak memory,
  |                 elapsed time, what the probe saw); exit 0
  |
  `  6b. unusable -> retry once on the next heavier engine (never with a forced
                    engine); if that fails too, the report of every attempt with
                    its reason and the engine's diagnostics; exit 1
```

The two measurement flows are separate commands with their own steps:

```text
webdex corpus
  input: a file of URLs, the engine under test, the reference engine, a threshold
  |
  | for every URL: read it with the reference, read it with the engine
  |      failure on the reference -> the page is excluded, never an engine failure
  |      failure on the engine    -> engine_error, with the reason and the diagnostics
  v
compare the visible words of both sides (multiset Jaccard)
  |
  `-> report: pages, compared, passed, failed, excluded, pass rate, medians,
      one entry per page with its status, similarity and reason

webdex actions
  input: one engine or all of them
  |
  | serve the fixture page from loopback, start the engine in CDP mode
  |      failure: the engine cannot be driven -> unsupported, with the error
  v
run the eleven steps, one after the other; a step that fails never stops the rest
  |
  `-> report: per-step result, verdict (acts, partial, unsupported), peak memory,
      duration, diagnostics
```

## Functional scope by milestone

In plain words: two milestones are closed and four are open. A capability counts
as done when its acceptance criterion can be checked by running a command or
reading a report — not by reading the code.

### Milestone 1 — read one page and report what it cost (closed)

| Capability | Verifiable acceptance criterion |
| --- | --- |
| Read a page with the lightest engine that fits | `webdex read <url>` prints the page and names the engine it used; the JSON metadata carries `engine`, `attempts`, `peak_rss_bytes`, `duration_ms`, `budget_bytes` and `probe` |
| Escalate once | A page whose first engine fails or returns an unusable document is retried on the next heavier engine, and the report shows both attempts with reason `escalated` on the second |
| Force an engine | `webdex read <url> --engine chrome` runs that engine only, skips the probe and never retries |
| Enforce a memory budget | An attempt whose process tree goes over the budget is killed and reported as `budget_exceeded`, with the peak and the budget in the detail |
| Three output shapes | `--format text`, `--format markdown` and `--format json` each produce the content in that shape; with `json`, content and metadata are one object |
| Serve the same ability to an agent | `webdex mcp` answers `initialize`, `tools/list` and `tools/call` for `read_page`, returning the content and the metadata as two blocks, and a tool error with the JSON report when the page cannot be read |
| List the engines | `webdex engines` and `webdex engines --json` report, per engine, the program, whether it was found and where |

### Milestone 2 — measure the engines (closed by this milestone)

| Capability | Verifiable acceptance criterion |
| --- | --- |
| Compare an engine with a reference on a list of pages | `webdex corpus` prints a summary line and a JSON report whose counts satisfy `compared + excluded = pages` and `passed + failed = compared`, and whose pass rate is `passed / compared` |
| Compare words, not renderings | Two renderings of the same page with the same words score 1.0, whatever the link markers or the reference list differ in |
| Report every page that is not a pass | Every page whose status is not `pass` carries a reason; a page the engine could not read carries the engine's diagnostics on one bounded line |
| Measure in the same conditions on both sides | A corpus run pins `TZ=UTC` for both engines when the environment has none, and Chrome opens at the same viewport as Obscura |
| Probe which engines can act on a page | `webdex actions --all` runs the eleven steps against the fixture and reports each step, the verdict, the peak memory and the duration of every engine |
| Keep a second, comparable list | `corpus/peru.txt` holds 37 active pages and `corpus/urls.txt` holds 167, and the two lists are separate files |
| Prove the binary against the real engines | `WEBDEX_E2E=1 cargo test --test e2e` passes on the test host, and the same suite skips itself when the variable is not set |
| Build and publish a container image without deploying it | A tag push runs `.github/workflows/container.yml`, the image is published to `ghcr.io/alfonsodg/webdex`, the Trivy scan never blocks it, and nothing is started anywhere |

### Open milestones

In plain words: these are the gaps the code still has. Each one is a candidate
for the next issue; none of them is started.

| Open milestone | What is missing today | Verifiable acceptance criterion when it is done |
| --- | --- | --- |
| Act on a page from the command line | `webdex read` returns one rendered document; the actions probe shows that the engines can act, but no command drives them on a page of your choice | A command runs a list of steps against a URL you give it, and its report shows which step failed and why |
| Keep a session between calls | Every read starts a fresh engine and a fresh profile, so cookies and logins do not survive | Two calls on the same session reuse the engine and the profile, and the second call sees the cookies the first one set |
| Read non-HTML resources | The probe reports JSON, images and PDFs as not HTML and no engine is asked for them | `webdex read` on a JSON endpoint returns its body, and the report says which engine read it |
| Report the final URL after redirects | Only tinybrowser reports the URL after redirects; the one-shot engines do not | The metadata of a redirected page carries `final_url` whatever engine read it |

## Out of scope

In plain words: these are things webdex deliberately does not do, with the
reason and when the decision could be revisited. No date has been set by the
owner for any of them; the trigger says what would make them worth revisiting.

| Out of scope | Reason | Date to reconsider |
| --- | --- | --- |
| Deploying webdex as a service | The project is a local binary and a local MCP server; the project rules record that it is not deployed | Not set; revisit when the owner asks for a shared installation |
| Publishing the image in another registry | The image is published to the GitHub Container Registry, which is enough for a public project | Not set; revisit with a request for another registry |
| Screenshots, PDFs and any rendering | webdex extracts text; Obscura's no-render build is enough for that and a render build costs more memory | Not set; revisit when a consumer needs an image of a page |
| Crawling or following links | One call reads one page, which keeps the memory budget and the measurement meaningful | Not set; revisit with a consumer that needs a site, not a page |
| Windows and macOS | Memory is sampled from `/proc` and engines are stopped by killing their process group, which is Linux behaviour | Not set; revisit only if a port is worth its cost |

## Success criteria

In plain words: these are the numbers that say the product does its job. Each
one has a threshold and a place where it can be checked.

| Metric | Threshold | Verifiable source |
| --- | --- | --- |
| A light engine reads real pages the way Chrome does | At least 70% of the compared pages of the general baseline; the two passes of this milestone measured 68.5% and 71.1% (167 pages, 149 compared, 102 and 106 passed, Obscura against Chrome), so the target holds in one pass and is missed by 1.5 points in the other | The JSON report of `webdex corpus --file corpus/urls.txt`; the figures are recorded in [ENGINES.md](./ENGINES.md) |
| Reading and acting stays cheap | The lightest engine that can act stays under the router's default budget of 256 MiB; measured peaks are 24 MiB (Lightpanda), 46 MiB (Obscura) and 58 MiB (tinybrowser) | The report of `webdex actions --all` on the test host; recorded in [ENGINES.md](./ENGINES.md) |
| No page is an unexplained number | Every page that is not a pass carries a reason, and every page that did not load carries the engine's diagnostics | The per-page entries of a corpus report; the classes are in [FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md) |
| The code is tested | At least 70% of lines covered; the measurement of this milestone is 74–75% | The coverage measurement on the test host; the minimum is in [STANDARDS.md](./STANDARDS.md) |
| The pipeline is green | `fmt`, `clippy` and `test` pass on the commit | GitHub Actions on the pull request |

## How the work plan derives from this document

In plain words: nothing is worked on unless it is a milestone here. An issue
takes one capability of a milestone, turns its acceptance criterion into tests,
and closes when the criterion can be checked by running a command or reading a
report.

- Each closed milestone keeps its acceptance criteria, so a regression is a
  criterion that stopped holding, not an opinion.
- The open milestones are the candidates for the next issues; the owner chooses
  which one comes next.
- A change that touches how a page is measured is followed by a new corpus run,
  and the figures are recorded in [ENGINES.md](./ENGINES.md) with the list they
  came from.
- Anything not listed as a milestone or as out of scope needs the owner's
  decision before it becomes work.

## Glossary

| Term | Definition |
| --- | --- |
| Product view | This document: what the product must do end to end, and the source of the work plan |
| Milestone | A group of capabilities that are delivered together and verified together |
| Acceptance criterion | A statement that can be checked by running a command or reading a report |
| Ladder | The engines from lightest to heaviest: tinybrowser, Lightpanda, Obscura, Chrome |
| Attempt | One run of one engine on one page, with its status, its peak memory and its duration |
| Escalation | The single retry on the next heavier engine |
| Judge | The rules that decide whether an attempt produced a usable page |
| Corpus run | A comparison of an engine with a reference engine over a list of pages |
| Pass rate | The share of compared pages whose words are close enough to the reference's |
| Actions probe | The run of eleven steps against a fixture page, to see which engines can act |
| Verdict | What the actions probe proved about an engine: `acts`, `partial` or `unsupported` |
| Session | A state that survives between two calls, such as cookies; webdex has none today |
| Out of scope | Something the product deliberately does not do, with the reason |
