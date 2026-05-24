# lez-private-multisig

A **private M-of-N multisig** for the Logos Execution Zone (LEZ).

Submission for [LP-0002: Private M-of-N Multisig](https://logos.co/lambda/lp-0002).

**Live demo:** https://lez-private-multisig.vercel.app
**Docs:** https://lez-private-multisig.vercel.app/docs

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
_ref/                      Read-only clones of upstream Logos repos (gitignored)
```

## Quick start

```bash
# Lint everything (skips expensive guest builds)
RISC0_SKIP_BUILD=1 cargo clippy --workspace --all-targets -- -D warnings

# Unit + handler tests (no zkVM)
RISC0_DEV_MODE=1 cargo test --workspace

# Build guest binaries
cargo risczero build --manifest-path circuits/threshold-approval/methods/guest/Cargo.toml
cargo risczero build --manifest-path multisig/methods/guest/Cargo.toml

# Full end-to-end demo with real proofs
./scripts/demo.sh
```

See [docs/architecture.md](docs/architecture.md) for the full design.

## License

Dual-licensed under MIT or Apache-2.0, at your option.
