# Engines — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-19 |
| **Updated** | 2026-12-20 09:19 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/ENGINES.md` |

webdex launches each engine as a child process and never links or
redistributes its code. Every engine keeps its own license. This document says
which engines are used, how each one is driven, what each one cannot do, and
what they measured on the test host. How to download and verify them is in
[INSTALL.md](./INSTALL.md); how webdex decides between them is in
[ARCHITECTURE.md](./ARCHITECTURE.md).

## Versions used for the first release

| Engine | Version | License | Binary |
| --- | --- | --- | --- |
| tinybrowser | v0.0.24 | MIT | `tinybrowser-0.0.24-x86_64-unknown-linux-musl.tar.gz` |
| Obscura | v0.2.9 (no-render build) | Apache-2.0 | `obscura-x86_64-linux-no-render.tar.gz` |
| Lightpanda | 1.0.10 | AGPL-3.0 | `lightpanda-x86_64-linux` |
| Chrome headless shell | 159.0.8154.112 | BSD | Chrome for Testing `chrome-headless-shell-linux64.zip` |

Obscura's no-render build is used because webdex only extracts text; the render
build is only needed for screenshots.

## How each one is driven

In plain words: three engines can read a page with a single command that prints
the document; the fourth has to be started as a small server and asked over a
debugging connection. The table is the read path of `webdex read`.

| Engine | Command | Notes |
| --- | --- | --- |
| tinybrowser | `daemon serve --profile <name> --port 0` plus CDP | profile and runtime directories are isolated per attempt; two renderer processes at most |
| Lightpanda | `fetch <url> --dump html` | telemetry is disabled with `LIGHTPANDA_DISABLE_TELEMETRY=true` |
| Obscura | `fetch <url> --dump html --timeout <secs>` | V8 old space is capped at half the budget; `--allow-private-network` only when `WEBDEX_ALLOW_PRIVATE_NETWORK` is set |
| Chrome headless shell | `--headless --disable-gpu --dump-dom <url>` | throwaway user-data directory; `--virtual-time-budget=5000`; extra arguments from `WEBDEX_CHROME_ARGS` |

The actions probe starts the same four engines in CDP mode instead; its command
lines are in [ARCHITECTURE.md](./ARCHITECTURE.md).

## Limits that matter for routing

In plain words: every engine gives up something. The lighter it is, the more it
gives up, and the classifier uses these gaps to decide which engine can be
trusted with a page.

| Engine | JavaScript | Rendering | Missing pieces |
| --- | --- | --- | --- |
| tinybrowser | QuickJS-ng, no JIT, slower than V8 | headless, one-shot | WebGL is almost absent; service workers are partial |
| Lightpanda | V8 | none, layout only for scripts | no real WebGL; service worker fetch events are never dispatched; sub-resources are not loaded by default |
| Obscura | V8 | optional build | page WebSocket is a stub that never delivers messages; service workers are stubs; WebGL needs a separate build |
| Chrome headless shell | V8 | full | needs 400 MiB or more; refuses to start without a usable sandbox on some hosts |

These limits are why the classifier sends pages with WebSocket, WebGL, service
worker or WebRTC markers straight to Chrome, and why Chrome is only reached
after the light engines fail.

## Measured on the test host

In plain words: the numbers below were measured on the test host recorded in
`INFRA.md`, not on a developer machine. Peak memory is the sum of the kernel's
high-water mark over the engine's process tree, so it is an upper bound; the
measurement rules are in [ARCHITECTURE.md](./ARCHITECTURE.md).

### Reading pages

Figures from one run of the first release on a 4-core, 31 GiB Linux host.

| Page | Engine chosen | Peak | Time |
| --- | --- | --- | --- |
| static local page | tinybrowser | 58 MiB | 0.39 s |
| single-page application, local | lightpanda | 18 MiB | 0.02 s |
| bot wall, local | obscura, then chrome | 23 MiB, then over budget | — |
| canvas and WebSocket, local, 512 MiB budget | chrome | 444 MiB | 0.57 s |
| example.com | tinybrowser | 62 MiB | 0.47 s |
| react.dev | tinybrowser | 82 MiB | 1.18 s |
| news.ycombinator.com | tinybrowser | 61 MiB | 0.99 s |

### Acting on a page

Figures from one run of `webdex actions --all` on the test host. Every engine
carried out the eleven steps of the plan, so all four have the verdict `acts`;
the plan and the fixture are described in
[ARCHITECTURE.md](./ARCHITECTURE.md).

| Engine | Verdict | Steps | Peak | Time |
| --- | --- | --- | --- | --- |
| tinybrowser | acts | 11 of 11 | 59 MiB | 0.9 s |
| Lightpanda | acts | 11 of 11 | 25 MiB | 0.7 s |
| Obscura | acts | 11 of 11 | 46 MiB | 0.8 s |
| Chrome headless shell | acts | 11 of 11 | 469 MiB | 1.1 s |

The gap between the lightest and the heaviest engine is the reason the router
exists: the same eleven actions cost 25 MiB on Lightpanda and 469 MiB on Chrome.
The peaks move a few mebibytes between runs; these are the figures of the run of
2026-12-20 that the README shows.

### Comparing an engine with Chrome on real pages

In plain words: reading a page is only useful if the light engine brings back
the same words Chrome does. The corpus harness measures exactly that, page by
page; what it compares and how is in [ARCHITECTURE.md](./ARCHITECTURE.md), and
what happens to the pages that did not load is in
[FAILURE_STRATEGY.md](./FAILURE_STRATEGY.md).

| List | Engine under test | Reference | Pages | Compared | Passed | Pass rate |
| --- | --- | --- | --- | --- | --- | --- |
| `corpus/urls.txt` (general baseline) | Obscura | Chrome | 167 | 149 / 149 | 102 / 106 | 68.5% / 71.1% |
| `corpus/peru.txt` (Peruvian pages) | Obscura | Chrome | 37 | 35 / 33 | 19 / 18 | 54.3% / 54.5% |
| `corpus/peru.txt`, before the withdrawal | Lightpanda | Chrome | 55 | — | — | 55.6% |
| `corpus/peru.txt`, before the withdrawal | tinybrowser | Chrome | 55 | — | — | 40.0% |

Where two figures are given they are the two passes of 2026-12-20, run after
thirty-three pages of the general list and eighteen of the Peruvian list were
withdrawn because Chrome never read them; the reason of each one is in its file.
The pass rate is the passed pages over the compared pages; the pages the
reference could not read are excluded and are never counted against the engine
under test. The first run of the general list, before the measurement fixes of
this milestone, measured 54.1%.

**The corpus measurements used a fork build of Obscura**, not the published
v0.2.9 binary: `WEBDEX_OBSCURA_BIN` points at the published engine by default,
and the measurements were run against the fork build. The host paths are
operational facts and live in `INFRA.md`.

## Glossary

| Term | Definition |
| --- | --- |
| Engine | A separate headless browser program webdex starts as a child process; it is never linked into webdex |
| Adapter | The webdex module that turns "read this URL" into one engine's command line and turns its output into an attempt |
| One-shot command | An engine invocation that reads one page, prints the document and exits |
| CDP mode | An engine started as a server that speaks the Chrome DevTools Protocol, so a page can be driven step by step |
| Daemon | The tinybrowser server mode (`daemon serve`) that keeps running and accepts page targets |
| Renderer process | A process of an engine that runs the page's scripts; the tinybrowser adapter allows two at most |
| No-render build | The Obscura build without drawing, enough to read a page and not enough for a screenshot |
| Fork build | A build of Obscura from a fork that carries fixes not yet published; used for the corpus measurements |
| Telemetry | Usage data an engine may send about itself; Lightpanda's is disabled by webdex |
| Peak | The sum of the kernel's high-water mark over the engine's process tree, in mebibytes |
| Verdict | What the actions probe proved about an engine: `acts`, `partial` or `unsupported` |
| Pass rate | The share of compared corpus pages whose words are close enough to the reference's |
