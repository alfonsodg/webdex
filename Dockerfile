# syntax=docker/dockerfile:1.7

# =============================================================================
# Stage 1 — builder
# =============================================================================
# rust:1.100.1-bookworm, pinned by index digest on 2026-12-20. The toolchain
# version matches `rust-version` in Cargo.toml. Change the tag and the digest
# together, through an issue — never by hand.
FROM rust:1.100.1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d AS builder

# The binary is linked statically against musl so the runtime needs no operating
# system at all: the first image, on debian:12.15-slim, carried ten findings in
# the base layer alone. ureq's default TLS backend pulls aws-lc-sys, which
# builds with cmake, and a static musl link needs the musl C toolchain.
RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake musl-tools \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add x86_64-unknown-linux-musl

WORKDIR /src

# Dependency manifest first: this layer is reused until the manifest changes.
COPY Cargo.toml Cargo.lock ./

# Compile every dependency against placeholder sources, then drop them, so an
# edit under src/ never invalidates the dependency layer.
RUN mkdir -p src \
    && printf 'fn main() {}\n' > src/main.rs \
    && : > src/lib.rs \
    && cargo build --release --locked --target x86_64-unknown-linux-musl \
    && rm -rf src

# Source last: only this layer and the link step change per commit.
COPY src ./src
COPY README.md ./

# COPY keeps the timestamps of the source files, which can be older than the
# placeholder build; touching them makes cargo rebuild the real binary instead
# of reusing the placeholder one. The last command fails the build if the
# result is not a working webdex, and proves the healthcheck command answers.
RUN find src -name '*.rs' -exec touch {} + \
    && cargo build --release --locked --target x86_64-unknown-linux-musl \
    && /src/target/x86_64-unknown-linux-musl/release/webdex engines --json > /dev/null

# An empty world-writable directory for the runtime: webdex writes throwaway
# engine profiles under the system temporary directory.
RUN install -d -m 1777 /runtime-tmp

# =============================================================================
# Stage 2 — runtime
# =============================================================================
# scratch is the empty base: the runtime is the static binary, the trust store
# and a temporary directory, and nothing else. There is no package to scan and
# no shell to abuse.
FROM scratch AS runtime

LABEL org.opencontainers.image.title="webdex" \
      org.opencontainers.image.source="https://github.com/alfonsodg/webdex"

# webdex reads pages over HTTPS, so the trust store comes from the builder.
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt

COPY --from=builder /runtime-tmp /tmp
COPY --from=builder /src/target/x86_64-unknown-linux-musl/release/webdex /usr/local/bin/webdex

# Unprivileged numeric account: the runtime has no account database, so the uid
# is given directly.
USER 65532:65532

ENTRYPOINT ["/usr/local/bin/webdex"]
CMD ["mcp"]

# The runtime ships no HTTP client: the probe runs webdex itself, in exec form
# so it needs no shell. `engines --json` touches no network and exits 0.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/webdex", "engines", "--json"]
