#!/usr/bin/env bash
#
# Reproducible end-to-end demo for the LEZ private multisig.
#
# Phases:
#   1. (optional) Spin up a local LEZ sequencer in standalone mode.
#   2. Deploy the threshold-approval circuit + verifier program.
#   3. Run a 4-member multisig with M=3, vote, execute.
#   4. Print benchmarks (proof-gen time, CU costs).
#
# Requirements:
#   - cargo-risczero installed (cargo install cargo-risczero && cargo risczero install)
#   - SPEL toolchain (`spel` and `wallet` from logos-co/spel)
#   - LEZ sequencer binary (from logos-blockchain/logos-execution-zone)
#   - RISC0_DEV_MODE=0 (real proofs)
#
# Usage:
#   ./scripts/demo.sh                # full demo against local sequencer
#   ./scripts/demo.sh --skip-deploy  # reuse already-deployed program ids
#   ./scripts/demo.sh --dev          # use RISC0_DEV_MODE=1 (fast, no real proofs)

set -euo pipefail

DEMO_DIR="${DEMO_DIR:-/tmp/lez-private-multisig-demo}"
SEQUENCER_URL="${SEQUENCER_URL:-http://127.0.0.1:8080}"
NSSA_WALLET_HOME_DIR="${NSSA_WALLET_HOME_DIR:-$HOME/.nssa/wallet}"

SKIP_DEPLOY=false
DEV_MODE=false
for arg in "$@"; do
  case "$arg" in
    --skip-deploy) SKIP_DEPLOY=true ;;
    --dev) DEV_MODE=true ;;
    -h|--help)
      grep '^#' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) echo "unknown arg: $arg" >&2 ; exit 1 ;;
  esac
done

if $DEV_MODE; then
  export RISC0_DEV_MODE=1
  echo "[demo] RISC0_DEV_MODE=1 — proofs are NOT cryptographically valid in this mode"
else
  export RISC0_DEV_MODE=0
fi

echo "[demo] writing artefacts to $DEMO_DIR"
rm -rf "$DEMO_DIR"
mkdir -p "$DEMO_DIR"/{members,instructions}

# ------------------------------------------------------------------- prerequisites
echo "[demo] checking prerequisites..."
command -v cargo >/dev/null || { echo "cargo missing"; exit 1; }
command -v wallet >/dev/null || echo "[warn] wallet not on PATH; SPEL toolchain may be missing"
command -v spel >/dev/null   || echo "[warn] spel not on PATH; SPEL toolchain may be missing"

# ------------------------------------------------------------------- build
echo "[demo] building CLI..."
cargo build --release -p lez-multisig-cli
CLI="./target/release/lez-multisig"

if ! $SKIP_DEPLOY; then
  echo "[demo] building threshold-approval guest..."
  cargo risczero build --manifest-path circuits/threshold-approval/methods/guest/Cargo.toml
  THRESHOLD_BIN="circuits/threshold-approval/methods/guest/target/riscv32im-risc0-zkvm-elf/docker/threshold_approval.bin"

  echo "[demo] building verifier program guest..."
  cargo risczero build --manifest-path multisig/methods/guest/Cargo.toml
  VERIFIER_BIN="multisig/methods/guest/target/riscv32im-risc0-zkvm-elf/docker/multisig.bin"

  echo "[demo] inspecting program ids..."
  spel inspect "$THRESHOLD_BIN" | tee "$DEMO_DIR/threshold-id.txt"
  spel inspect "$VERIFIER_BIN"  | tee "$DEMO_DIR/verifier-id.txt"

  echo "[demo] deploying both programs..."
  wallet deploy-program "$THRESHOLD_BIN"
  wallet deploy-program "$VERIFIER_BIN"
fi

# Source program ids from the most recent inspection.
MULTISIG_PROGRAM_ID="${MULTISIG_PROGRAM_ID:-$(awk '/program id/ {print $NF; exit}' "$DEMO_DIR/verifier-id.txt" 2>/dev/null || echo PLACEHOLDER)}"

# ------------------------------------------------------------------- 4-member setup
echo "[demo] generating 4 member identities..."
for who in alice bob carol dave; do
  $CLI gen-identity --out "$DEMO_DIR/members/$who.json"
  $CLI commitment "$DEMO_DIR/members/$who.json" > "$DEMO_DIR/members/$who.commitment"
done

echo "[demo] building member set..."
$CLI build-member-set \
  "$DEMO_DIR/members/alice.commitment" \
  "$DEMO_DIR/members/bob.commitment" \
  "$DEMO_DIR/members/carol.commitment" \
  "$DEMO_DIR/members/dave.commitment" \
  --out "$DEMO_DIR/members.json"

# ------------------------------------------------------------------- create multisig
MULTISIG_ACCOUNT="${MULTISIG_ACCOUNT:-$(openssl rand -hex 32)}"
echo "[demo] CreateMultisig (M=3, N=4, account=$MULTISIG_ACCOUNT)..."
$CLI encode-create-multisig \
  --member-set "$DEMO_DIR/members.json" \
  --threshold 3 \
  --out "$DEMO_DIR/instructions/create.json"
wallet send-instruction \
  --program-id "$MULTISIG_PROGRAM_ID" \
  --instruction "$DEMO_DIR/instructions/create.json" \
  --accounts "$MULTISIG_ACCOUNT" \
  || echo "[warn] wallet not configured — instruction stays in $DEMO_DIR/instructions/"

# ------------------------------------------------------------------- create proposal
RECIPIENT="${RECIPIENT:-$(openssl rand -hex 32)}"
PROPOSAL_ACCOUNT="${PROPOSAL_ACCOUNT:-$(openssl rand -hex 32)}"
EXPIRY_MS=$(( $(date +%s%3N) + 7 * 24 * 60 * 60 * 1000 ))
echo "[demo] CreateProposal (transfer 1_000_000 to $RECIPIENT, expiry +7d)..."
$CLI encode-create-proposal \
  --recipient "$RECIPIENT" \
  --amount 1000000 \
  --expiry-ms "$EXPIRY_MS" \
  --out "$DEMO_DIR/instructions/proposal.json"
wallet send-instruction \
  --program-id "$MULTISIG_PROGRAM_ID" \
  --instruction "$DEMO_DIR/instructions/proposal.json" \
  --accounts "$MULTISIG_ACCOUNT" "$PROPOSAL_ACCOUNT" \
  || echo "[warn] wallet not configured — instruction stays in $DEMO_DIR/instructions/"

PROP_ID=$($CLI derive-proposal-id --multisig-account "$MULTISIG_ACCOUNT" --nonce 0)
echo "[demo] proposal id = $PROP_ID"

# ------------------------------------------------------------------- 3 of 4 approvals
for who in alice bob carol; do
  echo "[demo] $who approving (proof generation may take seconds — RISC0_DEV_MODE=$RISC0_DEV_MODE)..."
  /usr/bin/time -p $CLI approve \
    --identity "$DEMO_DIR/members/$who.json" \
    --member-set "$DEMO_DIR/members.json" \
    --proposal-id "$PROP_ID" \
    --out "$DEMO_DIR/instructions/approve_$who.json" 2>&1 \
    | tee "$DEMO_DIR/instructions/approve_$who.timing.log"
  wallet send-instruction \
    --program-id "$MULTISIG_PROGRAM_ID" \
    --instruction "$DEMO_DIR/instructions/approve_$who.json" \
    --accounts "$PROPOSAL_ACCOUNT" \
    || echo "[warn] wallet not configured — instruction stays in $DEMO_DIR/instructions/"
done

# ------------------------------------------------------------------- execute
echo "[demo] Execute..."
$CLI encode-execute --proposal-id "$PROP_ID" --out "$DEMO_DIR/instructions/execute.json"
wallet send-instruction \
  --program-id "$MULTISIG_PROGRAM_ID" \
  --instruction "$DEMO_DIR/instructions/execute.json" \
  --accounts "$PROPOSAL_ACCOUNT" "$RECIPIENT" \
  || echo "[warn] wallet not configured — instruction stays in $DEMO_DIR/instructions/"

# ------------------------------------------------------------------- benchmarks
echo
echo "================================================================"
echo "[demo] Benchmark summary"
echo "================================================================"
echo "Proof-generation times (each member, in seconds):"
for who in alice bob carol; do
  real=$(awk '/^real/ {print $2}' "$DEMO_DIR/instructions/approve_$who.timing.log")
  printf "  %-7s %ss\n" "$who" "$real"
done
echo
echo "Artefacts saved to: $DEMO_DIR"
echo "Inspect any instruction with: jq . $DEMO_DIR/instructions/approve_alice.json"
