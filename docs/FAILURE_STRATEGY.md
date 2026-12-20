# Failure strategy: the pages that do not load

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

## 5. Where the open defects live

Engine defects are tracked in the fork's issue tracker, with the reproduction
and the error for each one. Measurement problems and corpus exclusions are
tracked in the issue that owns the corpus. A page is only removed from a corpus
file with a note in the file and a comment in the issue, so the figures stay
comparable between runs.
