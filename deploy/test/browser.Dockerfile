# Image for scripts/verify/browser-linux-run.sh: the hosted browser job, runnable locally. The
# Playwright image carries the three browsers and their system libraries (so no install-deps), and
# this adds the Rust toolchain pinned like rust-toolchain.toml to build the binary inside it.
# The tag must equal the exact playwright-core pin in package.json: browser-linux-run.sh passes it
# as PLAYWRIGHT_TAG and checks it. Native arch (arm64 on Apple silicon), never emulated.
ARG PLAYWRIGHT_TAG=v1.65.1
# The digest pins the multi-arch index of that tag; a new tag needs a new digest.
FROM mcr.microsoft.com/playwright:${PLAYWRIGHT_TAG}-noble@sha256:1507cbfc550a63a6b7396791ca4f00df17beb56342d2447b3f106c306f525579
ARG RUST_TOOLCHAIN=1.100.0
ENV DEBIAN_FRONTEND=noninteractive RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo
RUN apt-get update \
 && apt-get install -y --no-install-recommends build-essential pkg-config git curl ca-certificates make \
 && rm -rf /var/lib/apt/lists/*
# rustup-init from the pinned rustup release, checked against its published sha256.
RUN set -eu; \
    case "$(uname -m)" in \
      aarch64) t=aarch64-unknown-linux-gnu; sum=e3853c5a252fca15252d07cb23a1bdd9377a8c6f3efa01531109281ae47f841c ;; \
      *) t=x86_64-unknown-linux-gnu; sum=20a06e644b0d9bd2fbdbfd52d42540bdde820ea7df86e92e533c073da0cdd43c ;; \
    esac; \
    curl -fsSL -o /tmp/rustup-init "https://static.rust-lang.org/rustup/archive/1.28.2/${t}/rustup-init"; \
    echo "${sum}  /tmp/rustup-init" | sha256sum -c -; \
    chmod +x /tmp/rustup-init; \
    /tmp/rustup-init -y --profile minimal --default-toolchain "$RUST_TOOLCHAIN"; \
    rm /tmp/rustup-init
ENV PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN git config --system --add safe.directory '*'
