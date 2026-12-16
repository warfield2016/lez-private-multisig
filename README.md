# LEZ Private Multisig

[![CI](https://github.com/warfield2016/lez-private-multisig/actions/workflows/ci.yml/badge.svg)](https://github.com/warfield2016/lez-private-multisig/actions/workflows/ci.yml)

A multisig where the chain can check that enough members approved, but nobody can see **which** members did. Each approval is a zero-knowledge proof of membership. Written in Rust for the Logos Execution Zone, with RISC Zero proofs.

**Demo:** https://lez-private-multisig.vercel.app · **Docs:** https://lez-private-multisig.vercel.app/docs

> **Status: prototype, not audited.** The verifier logic, SDK and CLI work, with 28 unit tests. It has not been deployed to a testnet or run against a live sequencer, and cost is not measured. Don't use it to hold funds.

## What it does

- N members hold shielded LEZ accounts and a private `member_secret`.
- Anyone can create a proposal with a target action and threshold M.
- Members approve by submitting a Risc0 zero-knowledge proof that:
  1. They know a `member_secret` whose commitment is in the multisig's member tree.
  2. The submitted nullifier is the unique `(member, proposal)` tag.
- The verifier program records nullifiers (preventing double-vote) and counts approvals.
- Once M approvals land, anyone can `execute` the proposal — the action runs without revealing which members voted.

## Privacy guarantees

| Observer sees | Observer does **not** see |
|---|---|
| Multisig exists, has N members, threshold M | Which N public keys are members |
| A proposal exists with action X | Who created the proposal (if submitted from a shielded account) |
| K nullifiers landed (one per approval) | Which member each nullifier belongs to |
| The proposal executed | Which subset of M members approved |

## Workspace layout

```
multisig/                  LEZ verifier program
  core/                    Shared types (Borsh + serde)
  src/                     Pure handler logic (no zkVM)
  methods/                 Host-side ELF embedding
  methods/guest/           Guest binary (#[lez_program])

circuits/threshold-approval/
  methods/                 Host-side ELF embedding
  methods/guest/           Risc0 guest: Merkle membership + nullifier derivation

integration_tests/         End-to-end against LEZ sequencer
sdk/                       Rust SDK (identity, proof gen, tx builders)
cli/                       Member CLI (gen-identity, propose, approve, execute)
tools/idl-gen/             SPEL IDL generator
scripts/demo.sh            Reproducible end-to-end demo (RISC0_DEV_MODE=0)
docs/                      Architecture, security, integration
artifacts/                 Generated IDL JSON
```

## Quick start

```bash
# Lint everything (skips expensive guest builds)
RISC0_SKIP_BUILD=1 cargo clippy --workspace --all-targets -- -D warnings

# Unit + handler tests (no zkVM) — 28 tests pass
RISC0_DEV_MODE=1 cargo test --workspace

# Build both guest binaries (auto-detects Intel Mac and uses Docker workaround)
./scripts/build-guests.sh

# Full end-to-end demo with real proofs
./scripts/demo.sh
```

See [docs/architecture.md](docs/architecture.md) for the full design.

## Building from source

### Prerequisites

| Tool | Why | Install |
|---|---|---|
| Rust 1.94.0 | Host code | [rustup.rs](https://rustup.rs) |
| `cargo-risczero` 3.0.5 | Guest binary builds | `cargo install cargo-risczero --version 3.0.5 --locked --bin cargo-risczero` |
| `rzup` 0.5.1 | Risc Zero toolchain manager | `cargo install rzup --locked` |
| Risc0 Rust toolchain | Compiles guest to `riscv32im-risc0-zkvm-elf` | `rzup install rust` |
| Docker | Reproducible guest builds | [docker.com](https://docker.com) |
| SPEL toolchain (`spel`, `wallet`) | Deploy + invoke programs on LEZ | [github.com/logos-co/spel](https://github.com/logos-co/spel) |

### Intel Mac note

Risc Zero does not publish their Rust toolchain for `x86_64-apple-darwin`. `rzup install rust`
will return a 404. The workaround — fully automated — is `./scripts/build-guests.sh`, which
detects Intel Mac and dispatches the guest build to a Linux x86_64 Docker container that
*can* fetch the toolchain. The resulting RISC-V bytecode is bit-identical regardless of host.

The first run builds the `lez-multisig-builder` image (~10 min); subsequent runs reuse cached
layers and complete in ~2 min. See [scripts/Dockerfile.builder](scripts/Dockerfile.builder)
for the recipe.

ARM Mac and Linux hosts build natively — no Docker required.

## License

Dual-licensed under MIT or Apache-2.0, at your option.
