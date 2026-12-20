# Failure strategy: the pages that do not load

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 07:41 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/FAILURE_STRATEGY.md` |

A corpus run ends with three kinds of page: the ones that pass, the ones that
fail on similarity, and the ones that never produced a comparable document.
This document says how the third kind is identified, classified and resolved,
so a page that does not load is never an unexplained number.

## 1. Every page that does not load carries its error

`webdex corpus` writes a `reason` for every page that is not a pass, and that
reason ends with what the engine printed while it failed: the last lines of its
standard error, flattened to one line of at most 300 characters. A page whose
engine exited with code 1 reports the error it printed, and a page with no
visible text reports the console error that emptied it.

To reproduce one page with the settings the corpus used:

```bash
webdex read <url> --engine obscura --format text --max-memory-mb 2048
```

and, for the engine's own diagnostics:

```bash
obscura fetch <url> --dump html --timeout 60
```

## 2. Classes and what to do with each

| Class | How it is recognised | What it means | What to do |
| --- | --- | --- | --- |
| Reference could not be read | the reason starts with `reference:` | Chrome was blocked, timed out or went over the budget, so there is nothing to compare against | Exclude the page from the corpus, with a note in the file and a comment in the issue. Never count it as an engine failure. |
| Engine blocked by the site | `the engine returned a bot challenge page` | The site refused this client | If Chrome reads the page, compare the identity the two engines present (User-Agent, TLS, headers) before calling it a defect. If both are blocked, exclude the page. |
| Engine returned no visible text | `the engine returned no visible text` | The document has no text: a redirect stub, or content that JavaScript did not render | Read the diagnostics. A meta refresh stub, a dynamic script that answered 403, a protocol-relative URL that did not resolve, or a page script that threw are engine defects: open an issue in the fork. |
| Engine exited with an error | `the engine exited with code N` | The engine crashed or refused the page | Read the diagnostics and open an issue in the fork with the URL, the build and the error. |
| Time limit | `the engine hit the time limit` | The page is heavy, or the engine waits for work that never finishes | Raise the measurement budget first. If the document is already usable and the engine still burns the whole deadline, that is an engine defect. |
| Memory budget | `the engine went over the memory budget` | The page needs more memory than the budget allows | Raise the budget for the measurement. In the router the attempt escalates to the next heavier engine. |
| Unreachable from the host | every client times out | There is no route from the test host to the site | Exclude with a note and re-test from another egress. |
| Name not resolved | `net::ERR_NAME_NOT_RESOLVED` or a DNS failure | The host cannot resolve the name, or the site answers only to some resolvers | Exclude with a note; check the host resolver before blaming the engine. |
| Certificate name mismatch | `net::ERR_CERT_COMMON_NAME_INVALID` | The site serves a certificate for another name, or the name resolves to the wrong address | Exclude with a note; confirm with `curl -vI`. |
| TLS handshake refused | `tls handshake eof` in the engine's error | The server closed the handshake | Compare with `curl -vI` from the same host. If curl completes the handshake, it is an engine defect. |

## 3. Workflow

1. Run the corpus and collect the pages that are not a pass, with their reasons.
2. Classify each one with the table above.
3. For an engine defect:
   - open an issue in the fork with the URL, the build, the command and the error;
   - write a failing test that reproduces it in the crate it touches;
   - fix it;
   - validate as the fork's `CONTRIBUTING.md` requires: focused nextest, the
     full render nextest run, the exact render release build, and the obstacle
     course at 33 of 33;
   - re-measure the corpus.
4. For an exclusion: remove the URL from the corpus file, note in the file why,
   and say so in the issue that tracks the corpus.
5. Run the corpus twice before treating a change as real. One pass is noisy:
   A/B tests, rotating feeds and live data move pages between runs.

## 4. What is not an engine defect

- Anti-bot walls that block headless Chrome as well. The fork's guide says so
  explicitly: a wall that stops Chrome from a datacenter address is not an
  engine bug.
- A/B tests, rotating feeds and live data: a different headline, a different
  list of recent builds.
- Third-party widgets that only one engine injects: consent banners loaded by a
  tag manager, surveys, captcha badges.
- The measurement itself: a link marker that renumbers every later reference, a
  different time zone, a different viewport.

## 5. Inventory from the runs of 2026-12-20

The report of a run carries the error of every page that did not load. This is
the classification of the two passes made after the lists were pruned; it is an
observation, not a permanent verdict. A page that failed in one pass and loaded
in the other is noise, and is marked so.

### Engine side (Obscura)

| Page | Error the report carried | Class | Next step |
| --- | --- | --- | --- |
| chromium.org | no visible text, page loaded with an empty title | redirect stub: `<meta http-equiv="Refresh">` is not followed | fork issue #40, defect 2 |
| essalud.gob.pe, osinergmin.gob.pe, osiptel.gob.pe, reniec.gob.pe | no visible text, the page loaded with its own title | the content is rendered by JavaScript that did not run | inspect the page scripts of each one and open a fork issue with the console error |
| fnac.com | challenge page, `ReferenceError: sliderCaptcha is not defined` | the challenge page's own script failed | fork issue: which API the script expects |
| sunarp.gob.pe | exit code 1, `tls handshake eof` while navigating | the server closed the handshake | compare with `curl -vI`; fork issue if curl completes it |
| imf.org | `Access Denied` | site block (Akamai) | exclude, or accept as a known block |
| w3.org, investing.com | `Just a moment...` | site block (Cloudflare) | exclude, or accept as a known block |
| euronews.com | no visible text, `Dynamic script error (chartbeat.js): Cannot read properties of undefined (reading 'type')`, in one pass only | a third-party script threw; the page loaded in the other pass | watch in the next run; open a fork issue only if it repeats |
| onp.gob.pe | exit code 1, connection cancelled while navigating, in one pass only | noise: Chrome timed out on the same page in the other pass | nothing to fix |

### Reference side (Chrome)

| What happened | Pages |
| --- | --- |
| Withdrawn from the lists on 2026-12-20 | 33 pages of the general list and 18 of the Peruvian list that Chrome did not read in any of the three baseline runs; each stays in its file as a commented line with its reason |
| Bot challenge page, in both passes after the withdrawal | un.org, nih.gov, sec.gov, zara.com, hm.com, elcorteingles.es, aliexpress.com, sourceforge.net, wiki.archlinux.org, pubmed.ncbi.nlm.nih.gov, plos.org, mdpi.com, jstor.org, ieee.org, bloomberg.com, imdb.com |
| Time limit, intermittent | gnu.org bash manual, arstechnica.com, flask.palletsprojects.com, rpp.pe, infobae.com, elcomercio.pe, gestion.pe, onp.gob.pe |

## 6. Where the open defects live

Engine defects are tracked in the fork's issue tracker, with the reproduction
and the error for each one. Measurement problems and corpus exclusions are
tracked in the issue that owns the corpus. A page is only removed from a corpus
file with a note in the file and a comment in the issue, so the figures stay
comparable between runs.

## Glossary

| Term | Definition |
| --- | --- |
| Reason | The sentence a corpus report writes for a page that is not a pass; it ends with what the engine printed while it failed |
| Diagnostics | The last lines of an engine's standard error, flattened to one line of at most 300 characters and appended to the reason |
| Reference error | A page the reference engine could not read, so there is nothing to compare against; it is excluded, never counted as an engine failure |
| Engine error | A page the engine under test could not turn into a comparable document |
| Exclusion | Removing a page from a corpus file, with a note in the file and a comment in the issue that owns the corpus |
| Bot wall | A page that refuses the client instead of showing the content; a challenge page |
| Interstitial | A short page shown on the way to the real one, such as a redirect stub or a "please wait" notice |
| Redirect stub | A page whose only job is to send the browser somewhere else, for example with a meta refresh |
| Engine defect | A failure caused by the engine itself, as opposed to the site, the network or the measurement |
| Fork issue | The record of an engine defect in the fork's own issue tracker, with the URL, the build, the command and the error |
| Name not resolved | The host could not turn the site's name into an address, so no client can reach it |
| Certificate name mismatch | The site presents a certificate issued for another name, or the name resolves to the wrong address |
| TLS handshake | The first exchange that sets up an encrypted connection; a server that closes it refuses the client before any page is sent |
| Re-measure | Running the corpus again after a fix or an exclusion, twice, before treating a change in the figures as real |
