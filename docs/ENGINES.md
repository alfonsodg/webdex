# Engines

webdex launches each engine as a child process and never links or
redistributes its code. Every engine keeps its own license.

## Versions used for the first release

| Engine | Version | License | Binary |
| --- | --- | --- | --- |
| tinybrowser | v0.0.24 | MIT | `tinybrowser-0.0.24-x86_64-unknown-linux-musl.tar.gz` |
| Obscura | v0.2.9 (no-render build) | Apache-2.0 | `obscura-x86_64-linux-no-render.tar.gz` |
| Lightpanda | 1.0.10 | AGPL-3.0 | `lightpanda-x86_64-linux` |
| Chrome headless shell | 159.0.8154.112 | BSD | Chrome for Testing `chrome-headless-shell-linux64.zip` |

Obscura's no-render build is used because webdex only extracts text; the render
build is only needed for screenshots.

## Installing them

```bash
# tinybrowser
curl -fsSLO https://github.com/tinybrowser-dev/tinybrowser/releases/download/v0.0.24/tinybrowser-0.0.24-x86_64-unknown-linux-musl.tar.gz
curl -fsSLO https://github.com/tinybrowser-dev/tinybrowser/releases/download/v0.0.24/sha256sums.txt
sha256sum -c sha256sums.txt --ignore-missing
tar -xzf tinybrowser-0.0.24-x86_64-unknown-linux-musl.tar.gz

# Obscura
curl -fsSLO https://github.com/h4ckf0r0day/obscura/releases/download/v0.2.9/obscura-x86_64-linux-no-render.tar.gz
curl -fsSLO https://github.com/h4ckf0r0day/obscura/releases/download/v0.2.9/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
tar -xzf obscura-x86_64-linux-no-render.tar.gz

# Lightpanda
curl -fsSLO https://github.com/lightpanda-io/browser/releases/download/1.0.10/lightpanda-x86_64-linux
chmod +x lightpanda-x86_64-linux

# Chrome headless shell
curl -fsSLO https://storage.googleapis.com/chrome-for-testing-public/159.0.8154.112/linux64/chrome-headless-shell-linux64.zip
unzip chrome-headless-shell-linux64.zip
```

Point webdex at the binaries with `WEBDEX_TINYBROWSER_BIN`,
`WEBDEX_LIGHTPANDA_BIN`, `WEBDEX_OBSCURA_BIN` and `WEBDEX_CHROME_BIN`, or put
them in `PATH` under the default names. `webdex engines` shows which ones are
found.

## How each one is driven

| Engine | Command | Notes |
| --- | --- | --- |
| tinybrowser | `daemon serve --profile <name> --port 0` plus CDP | profile and runtime directories are isolated per attempt; two renderer processes at most |
| Lightpanda | `fetch <url> --dump html` | telemetry is disabled with `LIGHTPANDA_DISABLE_TELEMETRY=true` |
| Obscura | `fetch <url> --dump html --timeout <secs>` | V8 old space is capped at half the budget; `--allow-private-network` only when `WEBDEX_ALLOW_PRIVATE_NETWORK` is set |
| Chrome headless shell | `--headless --disable-gpu --dump-dom <url>` | throwaway user-data directory; `--virtual-time-budget=5000`; extra arguments from `WEBDEX_CHROME_ARGS` |

## Limits that matter for routing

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

Figures from one run of the first release on a 4-core, 31 GiB Linux host; peak
memory is the sum of the kernel's high-water mark over the engine's process
tree, so it is an upper bound.

| Page | Engine chosen | Peak | Time |
| --- | --- | --- | --- |
| static local page | tinybrowser | 58 MiB | 0.39 s |
| single-page application, local | lightpanda | 18 MiB | 0.02 s |
| bot wall, local | obscura, then chrome | 23 MiB, then over budget | — |
| canvas and WebSocket, local, 512 MiB budget | chrome | 444 MiB | 0.57 s |
| example.com | tinybrowser | 62 MiB | 0.47 s |
| react.dev | tinybrowser | 82 MiB | 1.18 s |
| news.ycombinator.com | tinybrowser | 61 MiB | 0.99 s |
