# Installation — webdex

| | |
|---|---|
| **Project** | webdex — Router that picks the lightest headless browser engine for each page, under a memory cap |
| **Version** | v0.1.0 |
| **Created** | 2026-12-20 |
| **Updated** | 2026-12-20 10:09 |
| **Author** | Alfonso de la Guarda Reyes |
| **Location** | `docs/INSTALL.md` |

This document says what you need to run webdex, how to build it, how to install
the four headless engines it drives, and how to check that everything works. The
settings it mentions are described in full in
[CONFIGURATION.md](./CONFIGURATION.md); what each engine can and cannot do is in
[ENGINES.md](./ENGINES.md).

## Install from a package

In plain words: a release gives you a ready binary, so you do not need a Rust
toolchain. Every release carries three packages for Linux `x86_64` and a
checksum for the tarball.

| Package | Install it with |
| --- | --- |
| `webdex_<version>-1_amd64.deb` | `sudo dpkg -i webdex_<version>-1_amd64.deb` |
| `webdex-<version>-1.x86_64.rpm` | `sudo rpm -i webdex-<version>-1.x86_64.rpm` |
| `webdex-<version>-x86_64-unknown-linux-musl.tar.gz` | unpack it and put `webdex` in your `PATH` |

The binary is static: it needs no shared library and no runtime. Verify the
tarball before unpacking it:

```bash
sha256sum -c webdex-<version>-x86_64-unknown-linux-musl.tar.gz.sha256
```

The engines are separate programs and are not inside the packages; see
[Install the engines](#install-the-engines).

## Arch Linux (AUR)

In plain words: on Arch there is a package that installs the same static binary
from the release, so an AUR helper does the work.

```bash
yay -S webdex-bin      # or paru -S webdex-bin
```

The package is `webdex-bin`: it installs `/usr/bin/webdex`, the README and the
license, and it declares `provides=('webdex')` and `conflicts=('webdex')`. Its
`PKGBUILD` lives in `packaging/aur/webdex-bin/` of this repository; the `.SRCINFO`
is generated with `makepkg --printsrcinfo` and is not versioned here.
`packaging/aur/update-aur.sh` points the package at a new release, and the
workflow `.github/workflows/aur.yml` pushes both files to the AUR when the
maintainer's deploy key is configured as the secret `AUR_DEPLOY_KEY`.

## Prerequisites

In plain words: webdex is a Linux program that starts other programs. You need
Linux, the Rust toolchain to build it, and the four engines for it to start.

| Requirement | Why | Check |
| --- | --- | --- |
| Linux | webdex measures memory from `/proc` and stops an engine by killing its process group; neither exists elsewhere | `uname -s` → `Linux` |
| Rust 1.100.1 with `cargo` | the toolchain the project is built and tested with | `cargo --version` → `cargo 1.100.1` |
| `curl`, `tar`, `unzip`, `sha256sum` | to download and verify the engines | `command -v curl tar unzip sha256sum` |
| The four engines | webdex never bundles them; it launches them as child processes | `webdex engines` after installing them |
| A directory for throwaway engine state | Chrome and tinybrowser write a temporary profile per attempt | `WEBDEX_TMPDIR` |
| Network access | to the pages you want to read | — |

The exact engine versions are in [ENGINES.md](./ENGINES.md).

## Build webdex

In plain words: one command builds the binary; there is no service to install and
nothing to configure at build time.

```bash
cargo build --release
```

Expected result: the command ends without errors and the binary is at
`target/release/webdex`.

```bash
./target/release/webdex --version
```

Expected output:

```text
webdex 0.1.0
```

Put the binary where your shell can find it:

```bash
install -m 0755 target/release/webdex ~/.local/bin/webdex
```

## Install the engines

In plain words: each engine is a separate program with its own license. Download
it, check that the file you got is the file the project published, and unpack
it. Two of the four publish a checksum file; for the other two you compute the
checksum yourself and keep it with your installation notes.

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

Expected result of each `sha256sum -c`: one line ending in `OK` for the file you
downloaded. A line ending in `FAILED` means the download is not the published
file: delete it and download it again. Lightpanda and Chrome publish no checksum
file; record `sha256sum <file>` with your notes.

## Point webdex at the engines

In plain words: webdex looks for each engine under a default name in your `PATH`.
If you unpacked them somewhere else, tell it where with one variable per engine.

```bash
export WEBDEX_TINYBROWSER_BIN=/opt/engines/tinybrowser
export WEBDEX_LIGHTPANDA_BIN=/opt/engines/lightpanda-x86_64-linux
export WEBDEX_OBSCURA_BIN=/opt/engines/obscura
export WEBDEX_CHROME_BIN=/opt/engines/chrome-headless-shell-linux64/chrome-headless-shell
export WEBDEX_TMPDIR="$HOME/.cache/webdex"
```

A bare program name is looked up in `PATH`; a value with a slash is used as it
is. The full list of settings, with their defaults, is in
[CONFIGURATION.md](./CONFIGURATION.md).

## Verify the installation

In plain words: three commands tell you whether everything is in place — which
engines were found, the same answer as data, and one real page read end to end.

```bash
webdex engines
```

Expected output — one line per engine, with `installed` or `not found` and the
program or path webdex resolved:

```text
tinybrowser  installed  /opt/engines/tinybrowser
lightpanda   installed  /opt/engines/lightpanda-x86_64-linux
obscura      installed  /opt/engines/obscura
chrome       not found  chrome-headless-shell
```

```bash
webdex engines --json
```

Expected output: a JSON array with one object per engine, carrying `engine`,
`program`, `installed` and `path`.

```bash
webdex read https://example.com
```

Expected output: the text of the page on standard output, and one JSON object on
standard error with the engine used, every attempt, the peak memory, the elapsed
time and what the probe saw. A page that cannot be read exits with status 1 and
prints the report of every attempt on standard error.

## The container image

In plain words: the pipeline builds a container image on every tag and publishes
it to the GitHub Container Registry; nothing is deployed. The image carries only
the binary, so it proves that the binary builds and answers in a clean,
unprivileged runtime, and it is what you pull to run webdex without a toolchain.

| Fact | Value |
| --- | --- |
| Built by | `.github/workflows/container.yml`, when a tag is pushed, or by a manual run with a `tag` input |
| Tags that build | a labeled build tag `<type>-<issue>-<n>` (for example `feat-2-1`) or a release tag `v*` |
| Published | `ghcr.io/alfonsodg/webdex:<tag>`, plus `:latest` for a release tag |
| Engines | not included; mount them and set the `WEBDEX_*` variables to read pages from a container |
| Deployed | never |
| Scan | Trivy, `HIGH` and `CRITICAL`, non-blocking: findings become issues, not stoppers |
| Builder | `rust:1.100.1-bookworm`, pinned by digest, with the musl toolchain |
| Runtime | `scratch`: the static binary, the CA bundle and a temporary directory, and nothing else |
| User | unprivileged uid 65532, given numerically because the runtime has no account database |
| Default command | `webdex mcp` |
| Healthcheck | `webdex engines --json`, every 30 s, 5 s timeout, 3 retries |

The runtime is empty on purpose: the first image, on `debian:12.15-slim`, carried ten
findings (nine high, one critical) in the base layer alone, every one of them in an
operating-system package the binary never uses.

A plain push and a pull request never build an image.

```bash
docker pull ghcr.io/alfonsodg/webdex:v0.1.0
docker run --rm -i ghcr.io/alfonsodg/webdex:v0.1.0
```

## Troubleshooting

In plain words: the four problems below are the ones a fresh installation hits
first. Each one has a one-line fix.

| Symptom | Cause | Fix |
| --- | --- | --- |
| `webdex engines` prints `not found` | the program is not in `PATH`, or the variable points at something that is not a file | check the path with `ls -l "$WEBDEX_CHROME_BIN"`, or use the absolute path |
| Chrome refuses to start | the host disables unprivileged user namespaces, which is the default on recent Ubuntu releases | `export WEBDEX_CHROME_ARGS=--no-sandbox`; that removes Chrome's own sandbox, so use it only on a host you treat as disposable or already isolated |
| Chrome is killed with `budget_exceeded` | Chrome needs 400 MiB or more and the default budget is 256 MiB | pass `--max-memory-mb 512` |
| A local page cannot be reached by Obscura | Obscura blocks loopback and private networks by default | `export WEBDEX_ALLOW_PRIVATE_NETWORK=1` |
| A heavy page times out or comes back empty | the attempt or the page's hydration ran out of time | raise `WEBDEX_TIMEOUT_SECS` or `WEBDEX_CHROME_VIRTUAL_TIME_MS` |

## Glossary

| Term | Definition |
| --- | --- |
| Toolchain | The compiler and its tools (`rustc`, `cargo`, `rustfmt`, `clippy`) at a fixed version |
| Release build | The optimized binary produced by `cargo build --release` |
| `PATH` | The list of directories the shell searches for a program named without a path |
| Checksum | The SHA-256 fingerprint of a downloaded file, used to prove the file is the one that was published |
| Digest | The fingerprint of a container base image, used to pin the exact image a build starts from |
| Build tag | The tag that makes the pipeline build a container image: `<type>-<issue>-<n>` or `v*` |
| Multi-stage image | A container image built in two stages, so the runtime carries the binary and not the compiler |
| Healthcheck | The command a container runs periodically to prove it is alive; here `webdex engines --json` |
| Unprivileged user | The non-root account the container runs as, so a failure inside it cannot own the machine |
