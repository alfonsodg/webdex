# syntax=docker/dockerfile:1.7

# =============================================================================
# Stage 1 — builder
# =============================================================================
# rust:1.100.1-bookworm, pinned by index digest on 2026-12-20. The toolchain
# version matches `rust-version` in Cargo.toml. Change the tag and the digest
# together, through an issue — never by hand.
FROM rust:1.100.1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS builder

# ureq's default TLS backend pulls aws-lc-sys, which builds with cmake. The
# rust image ships gcc and make but no cmake.
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src

# Dependency manifest first: this layer is reused until the manifest changes.
COPY Cargo.toml Cargo.lock ./

# Compile every dependency against placeholder sources, then drop them, so an
# edit under src/ never invalidates the dependency layer.
RUN mkdir -p src \
    && printf 'fn main() {}\n' > src/main.rs \
    && : > src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

# Source last: only this layer and the link step change per commit.
COPY src ./src
COPY README.md ./

# COPY keeps the timestamps of the source files, which can be older than the
# placeholder build; touching them makes cargo rebuild the real binary instead
# of reusing the placeholder one. The last command fails the build if the
# result is not a working webdex, and proves the healthcheck command answers.
RUN find src -name '*.rs' -exec touch {} + \
    && cargo build --release --locked \
    && /src/target/release/webdex engines --json > /dev/null

# =============================================================================
# Stage 2 — runtime
# =============================================================================
# debian:12.15-slim, pinned by index digest on 2026-12-20; same Debian release
# as the builder, so the binary meets the same glibc. Change it through an
# issue — never by hand.
FROM debian:12.15-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c AS runtime

LABEL org.opencontainers.image.title="webdex" \
      org.opencontainers.image.source="https://github.com/alfonsodg/webdex"

# webdex reads pages over HTTPS and the slim image carries no trust store, so
# the CA bundle comes from the builder instead of a package installed here.
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt

# Dedicated unprivileged account: no home, no login shell.
RUN groupadd --system --gid 10001 webdex \
    && useradd --system --uid 10001 --gid webdex --no-create-home \
       --home-dir /nonexistent --shell /usr/sbin/nologin webdex

COPY --from=builder /src/target/release/webdex /usr/local/bin/webdex

USER 10001:10001

ENTRYPOINT ["/usr/local/bin/webdex"]
CMD ["mcp"]

# The slim image ships no HTTP client: the probe runs webdex itself, in exec
# form so it needs no shell. `engines --json` touches no network and exits 0.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/webdex", "engines", "--json"]
