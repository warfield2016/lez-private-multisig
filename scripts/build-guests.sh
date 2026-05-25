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
  # Why this design:
  #   * Run as root inside (no --user) because cargo risczero build shells out to the host docker
  #     daemon via a mounted /var/run/docker.sock owned by root inside the container; --group-add
  #     was insufficient on Docker-for-Mac where the socket is bind-mounted root:root with no gid
  #     mapping back to a usable host group.
  #   * Chown the produced target/ trees back to the host user as a final step so future host-side
  #     cargo invocations can read them.
  #   * Cache the crates registry across runs (saves ~30s every invocation).
  HOST_UID=$(id -u); HOST_GID=$(id -g)
  docker run --rm \
    -v "$REPO_ROOT":/work \
    -v "$HOME/.cargo/registry":/usr/local/cargo/registry \
    -v /var/run/docker.sock:/var/run/docker.sock \
    -e CARGO_HOME=/usr/local/cargo \
    -e HOST_UID="$HOST_UID" \
    -e HOST_GID="$HOST_GID" \
    lez-multisig-builder \
    bash -c '
      set -euo pipefail
      cd /work
      echo "[builder] threshold-approval..."
      cargo risczero build --manifest-path circuits/threshold-approval/methods/guest/Cargo.toml
      echo "[builder] multisig..."
      cargo risczero build --manifest-path multisig/methods/guest/Cargo.toml
      # Hand the artefacts back to the host user.
      chown -R "$HOST_UID:$HOST_GID" \
        circuits/threshold-approval/methods/guest/target \
        multisig/methods/guest/target 2>/dev/null || true
    '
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
