# Changelog — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 10:09 |
| **Author** | Alfonso de la Guardia Reyes |
| **Location** | `CHANGELOG.md` |

All notable changes to webdex are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/). The first release is `0.1.0`.

## Unreleased

### Added

- **Published container image.** Every tag publishes `ghcr.io/alfonsodg/webdex:<tag>`,
  plus `:latest` for a release tag; the Trivy scan stays non-blocking and nothing
  is deployed. The workflow accepts a `tag` input, so the image of a tag that
  already exists can be published without moving the tag.
- **AUR package.** `packaging/aur/webdex-bin/` holds the `PKGBUILD` of
  `webdex-bin`, the prebuilt static binary for `x86_64` with the checksum of the
  release pinned; `packaging/aur/update-aur.sh` points it at a new release and
  `.github/workflows/aur.yml` generates the `.SRCINFO` and pushes both files to
  the AUR when the maintainer's deploy key is configured.

## 0.1.0 — 2026-12-20

### Added

- **Corpus harness (`webdex corpus`).** A command that reads every page of a list
  with an engine under test and with a reference engine, compares the visible
  words of the two renderings with a multiset Jaccard similarity, and reports
  the pass rate, the medians of time and peak memory, and one entry per page
  with its status, its similarity and its reason. A page the reference engine
  could not read is excluded and never counted against the engine under test.
  The general baseline, Obscura against Chrome, reaches 68.5% and 71.1% of the
  compared pages in the two passes of 2026-12-20 (167 pages, 149 compared).
- **Actions probe (`webdex actions`).** A command that starts an engine in CDP
  mode against a fixture page it serves itself and runs eleven steps — evaluate,
  type, click, wait for an element, read text or an attribute — reporting each
  step on its own and giving the engine a verdict of `acts`, `partial` or
  `unsupported`.
- **Peruvian page list (`corpus/peru.txt`).** Public pages of the Peruvian
  State, media, banking, retail, education and telecommunications, kept apart
  from the general baseline so the baseline stays comparable. It started with 55
  pages; 37 are active after the withdrawal described below.
- **End-to-end suite (`tests/e2e.rs`).** The real binary against the real
  engines: a read in every format with each engine, the engine list, a corpus
  run on three local pages, an actions probe and a full MCP session. It runs
  only with `WEBDEX_E2E=1`, only on the test host, and a test whose engine is
  not installed skips itself instead of failing.
- **Container image.** A multi-stage `Dockerfile` and a pipeline
  (`.github/workflows/container.yml`) that builds it when a labeled build tag or
  a release tag is pushed, scans it with Trivy without blocking, and publishes
  and deploys nothing. The builder is a pinned Rust image that links the binary
  statically against musl; the runtime is the empty base, so the image carries
  the binary, the trust store and a temporary directory and no operating system
  at all. It runs as an unprivileged user, its default command is `webdex mcp`
  and its healthcheck runs `webdex engines --json`.
- **`WEBDEX_CHROME_VIRTUAL_TIME_MS`.** A setting for how much virtual time
  Chrome advances before it dumps the DOM, so a page can finish hydrating.
- **Release packages.** A tag that starts with `v` builds the static binary
  and publishes a GitHub Release with a `.tar.gz` and its `.sha256`, a `.deb`
  and an `.rpm`; the workflow is `.github/workflows/release.yml` and it deploys
  nothing.
- **Examples and captures in the README.** Every command shows the output it
  really prints, with three terminal captures produced on the test host, a
  logo and a badge row.

### Changed

- **Pages the reference engine never read were withdrawn.** Thirty-three pages
  of the general list and eighteen of the Peruvian list were not read by Chrome
  headless shell in any of the three baseline runs from the test host, so they
  never entered a comparison. They stay in the files as commented lines with the
  reason the harness gave; the active lists are 167 and 37 pages.
- **The corpus compares words, not renderings.** Both sides are turned into the
  visible words alone, without the numbered marker after every link, the
  reference list at the end, the heading prefixes or the list bullets. One extra
  link used to renumber every later marker and make two identical pages look
  different.
- **Both engines of a corpus run use the same time zone.** When the environment
  has none, the run pins `TZ=UTC`, because Obscura picks a zone of its own and
  Chrome uses the host's, and a date rendered from the local time differed
  between them for no engine reason.
- **Chrome lays the page out like Obscura.** Chrome ran in its default 800x600
  window while Obscura lays out at 1280x720, so responsive scripts saw a
  different page; both now use the same viewport.
- **The judge recognises more block pages.** A refusal that lives in the title,
  or that uses another wording, used to pass as a usable page; the refusal words
  are now looked for in the title as well, and they only count on a short page.
- **A captcha widget on a real page is no longer a challenge.** A page with a
  reCAPTCHA badge used to be flagged as a challenge although it carried real
  content; widget markers now count only on a short page.
- **A page that does not load carries its error.** The reason of a page that is
  not a pass now ends with what the engine printed while it failed, flattened to
  one bounded line, so a report says which error emptied the page.

### Fixed

- **The corpus read the engine's diagnostics after its error.** The error field
  was moved out of the attempt before the diagnostics were read, which does not
  compile; the path is now covered by a test.

### Documentation

- **`docs/FAILURE_STRATEGY.md`** records how a page that does not load is
  identified, classified and resolved, with the inventory of one run.
- **`docs/DIAGRAMS.md`** gains the flow from a page that does not load to a fix
  and the release and packaging flow; **`docs/INSTALL.md`** explains how to
  install and verify a package.
- **`docs/STANDARDS.md`, `docs/DIAGRAMS.md`, `docs/INSTALL.md`,
  `docs/CONFIGURATION.md`, `docs/USER_GUIDE.md` and `docs/PRODUCT_VIEW.md`**
  complete the documentation set; `README.md`, `docs/ARCHITECTURE.md` and
  `docs/ENGINES.md` were updated with the corpus harness, the actions probe and
  the figures measured on the test host.
