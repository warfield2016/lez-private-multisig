#!/usr/bin/env bash
#
# Build both guest binaries (threshold-approval + multisig) reproducibly.
#
# On ARM Mac / Linux: builds natively via the local cargo-risczero install.
# On Intel Mac: dispatches to the `lez-multisig-builder` Docker image (see Dockerfile.builder)
# because Risc Zero does not publish a Rust toolchain for x86_64-apple-darwin.
#
# Outputs:
#   circuits/threshold-approval/methods/guest/target/riscv32im-risc0-zkvm-elf/docker/threshold_approval.bin
#   multisig/methods/guest/target/riscv32im-risc0-zkvm-elf/docker/multisig.bin

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

IS_INTEL_MAC=false
if [[ "$(uname)" == "Darwin" && "$(uname -m)" == "x86_64" ]]; then
  IS_INTEL_MAC=true
fi

build_native() {
  echo "[build-guests] Building threshold-approval guest..."
  cargo risczero build --manifest-path circuits/threshold-approval/methods/guest/Cargo.toml
  echo "[build-guests] Building multisig guest..."
  cargo risczero build --manifest-path multisig/methods/guest/Cargo.toml
}

build_in_docker() {
  if ! docker info >/dev/null 2>&1; then
    echo "[build-guests] Docker daemon is not running. Open Docker.app and retry." >&2
    exit 1
  fi

  if ! docker image inspect lez-multisig-builder >/dev/null 2>&1; then
    echo "[build-guests] Building lez-multisig-builder image (one-time, ~10 min)..."
    docker build -t lez-multisig-builder -f scripts/Dockerfile.builder .
  fi

  echo "[build-guests] Building both guests inside Docker..."
  # Why this many flags:
  #   --user             keeps target/ files owned by the host user, not root.
  #   -v ...registry     caches the crates registry across runs (saves ~30s every invocation).
  #   -v docker.sock     lets `cargo risczero build` inside the container spawn a nested
  #                      riscv32im build container on the host daemon (Docker-in-Docker via
  #                      socket sharing — the cleanest way to make Risc0's docker dispatch work).
  #   --group-add docker member adds the host user to the docker group inside the container so
  #                              non-root invocations can use the socket.
  docker run --rm \
    --user "$(id -u):$(id -g)" \
    --group-add "$(stat -f '%g' /var/run/docker.sock 2>/dev/null || stat -c '%g' /var/run/docker.sock)" \
    -v "$REPO_ROOT":/work \
    -v "$HOME/.cargo/registry":/usr/local/cargo/registry \
    -v /var/run/docker.sock:/var/run/docker.sock \
    -e CARGO_HOME=/usr/local/cargo \
    lez-multisig-builder \
    bash -c "
      set -euo pipefail
      cd /work
      echo '[builder] threshold-approval...'
      cargo risczero build --manifest-path circuits/threshold-approval/methods/guest/Cargo.toml
      echo '[builder] multisig...'
      cargo risczero build --manifest-path multisig/methods/guest/Cargo.toml
    "
}

echo "[build-guests] Host: $(uname) $(uname -m)"
if $IS_INTEL_MAC; then
  echo "[build-guests] Intel Mac detected — Risc Zero doesn't publish a Rust toolchain for"
  echo "[build-guests] x86_64-apple-darwin. Dispatching build to Docker (Linux x86_64 toolchain"
  echo "[build-guests] is published and works identically — RISC-V bytecode is host-independent)."
  build_in_docker
else
  build_native
fi

echo
echo "[build-guests] Done. Binaries:"
find . -type f -name '*.bin' -path '*/riscv32im-risc0-zkvm-elf/docker/*' 2>/dev/null \
  | while read -r bin; do
    size=$(stat -f%z "$bin" 2>/dev/null || stat -c%s "$bin")
    echo "  $bin ($size bytes)"
  done
