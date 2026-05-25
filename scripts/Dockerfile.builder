# Risc0 guest builder for x86_64-apple-darwin (Intel Mac) hosts.
#
# Risc Zero stopped publishing their Rust toolchain for Intel Mac. The toolchain is required
# even when `cargo risczero build` dispatches to Docker for the riscv32im compile — the host
# preflight check needs it. This Dockerfile bakes a Linux x86_64 environment that has the
# Risc0 toolchain pre-installed, so Intel Mac users can `docker run --rm -v $PWD:/work
# lez-multisig-builder cargo risczero build ...` and get reproducible guest binaries.
#
# Build the image once:
#   docker build -t lez-multisig-builder -f scripts/Dockerfile.builder .
#
# Then use it via scripts/build-guests.sh — see that script for the canonical invocation.

FROM rust:1.94-bookworm AS base

# System deps that risc0-sys and the Risc0 toolchain need at build time.
RUN apt-get update && apt-get install -y --no-install-recommends \
        clang \
        cmake \
        docker.io \
        git \
        libssl-dev \
        pkg-config \
    && rm -rf /var/lib/apt/lists/*

# `cargo risczero build` shells out to docker to spin up a *nested* riscv32im build container.
# We install the docker CLI here; the host socket is mounted at runtime in scripts/build-guests.sh.

# Install cargo-risczero and rzup from crates.io. Pinning to the exact versions the host
# workspace uses keeps everyone deterministic. RISC0_SKIP_BUILD_KERNELS=1 mirrors the host-side
# install (the GPU kernels are CUDA/Metal — neither apply inside a Linux container).
ENV RISC0_SKIP_BUILD_KERNELS=1
RUN cargo install rzup --locked --version 0.5.1 && \
    cargo install cargo-risczero --locked --version 3.0.5 --bin cargo-risczero

# Fetch the Risc0 Rust toolchain (Linux x86_64 is published by upstream, unlike Intel Mac).
# This is ~500MB; cached in the image after first build.
RUN rzup install rust

WORKDIR /work

# Default to a shell so contributors can poke around; `scripts/build-guests.sh` overrides this
# with the exact build commands.
CMD ["bash"]
