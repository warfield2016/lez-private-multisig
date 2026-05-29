# LP-0002 Submission Checklist

Sequential pre-submission gate for **lez-private-multisig**. Every item maps to a line in
the prize spec or a long-tail "things that will burn you on submission day" item.

**Last updated:** 2026-05-26
**Status legend:** `[x]` done · `[ ]` pending · `[~]` partial · `[!]` blocked

---

## Phase 0 — Already done (state of the world)

These are verified live and don't need re-checking.

- [x] Public repo: https://github.com/warfield2016/lez-private-multisig (MIT OR Apache-2.0)
- [x] CI green on default branch (`fmt`, `clippy`, `test`, SDK no-prover, CLI smoke)
- [x] 28 unit tests pass — every verifier state edge covered
- [x] SDK (`private_multisig_sdk`) for building Logos modules
- [x] SPEL IDL at `artifacts/multisig-idl.json`, matches 4 `#[instruction]` handlers
- [x] Documented numeric error codes (`MultisigError::code()` → codes 1–15)
- [x] CLI works end-to-end on host (`gen-identity` → `build-member-set` → `encode-*`)
- [x] 4 architecture docs (architecture, security, nonce-compatibility, integration)
- [x] Live demo site: https://lez-private-multisig.vercel.app (real captured CLI output)
- [x] Dockerised guest-build path for Intel Mac (`scripts/build-guests.sh`)
- [x] `threshold_approval.bin` built (368 KB · ImageID `e3ac4d47…b6b14c176`)

---

## Phase 1 — Hard blockers before submission (HARD prize requirements)

### 1.1 Guest binaries

- [~] `multisig.bin` built without errors
  - threshold-approval ✓ committed-ready
  - multisig: SpelError API fixed; verify build completes after rebuild
  - **Verify:** `find . -path */target/*/docker/multisig.bin`
  - **If broken:** check `multisig/methods/guest/src/bin/multisig.rs` against
    `_ref/lez-programs/token/methods/guest/src/bin/token.rs` for API drift
- [ ] Both .bin files inspected — Image IDs documented in README
  - **Command:** `spel inspect <path-to-.bin>` (requires SPEL toolchain)
  - **Why required:** prize spec: "Verifier program deployed on LEZ testnet with a verified program ID"

### 1.2 LEZ testnet deployment

- [ ] SPEL toolchain installed locally
  - `cargo install --git https://github.com/logos-co/spel.git --tag v0.3.0 spel wallet`
  - **Verify:** `which spel && which wallet`
- [ ] `~/.nssa/wallet` config populated (sequencer URL, payer key)
- [ ] LEZ standalone sequencer running locally OR Nescience Node testnet endpoint configured
- [ ] `wallet deploy-program circuits/threshold-approval/methods/guest/target/.../threshold_approval.bin`
- [ ] `wallet deploy-program multisig/methods/guest/target/.../multisig.bin`
- [ ] Both ProgramIds recorded in `README.md` and `docs/integration.md`

### 1.3 End-to-end demo with REAL proofs

- [ ] `RISC0_DEV_MODE=0 ./scripts/demo.sh` runs to completion against the deployed program
- [ ] Demo output captured to `docs/demo-run.log` and committed
- [ ] Benchmarks filled into `docs/architecture.md §10`:
  - Proof generation time on laptop
  - CU per `Approve` instruction
  - CU per `Execute` instruction
  - CU per `CreateProposal`

### 1.4 Demo video

Prize spec: *"A silent screencast is not sufficient."*

- [ ] Screen recording tool ready (QuickTime, OBS, Loom)
- [ ] Script the walkthrough (~5 min):
  1. What you built, in 30s — "private M-of-N multisig for LEZ"
  2. Architecture diagram on screen
  3. Live terminal: `RISC0_DEV_MODE=0 ./scripts/demo.sh`
  4. Show real `proof generated in Xms` lines
  5. Show on-chain confirmation of execute
- [ ] Record with narration explaining key design choices (esp. nonce-decoupling fix)
- [ ] Verify the recording shows `RISC0_DEV_MODE=0` in terminal output
- [ ] Upload to YouTube (unlisted is fine), link in README

### 1.5 Logos Basecamp app GUI

Prize spec hard requirement. **5–10 days of separate work.** Cannot be skipped.

- [ ] Decide: build minimal Basecamp app OR explicitly defer with rationale
- [ ] If building: scaffold Qt/QML app at `app/` per `_ref/lez-programs/amm-ui` pattern
- [ ] Local build instructions in `app/README.md`
- [ ] Downloadable asset (released binary or pre-built bundle)
- [ ] Loadable in Logos Basecamp app (verify with another Logos contributor)

### 1.6 External-team deployments

Prize spec: *"At least 5 distinct multisig instances are created on LEZ testnet by parties outside the submitting team, with at least one proposal submitted, approved by threshold, and executed in each."*

**1–2 weeks of social work. Cannot be parallelized away.**

- [ ] Tester recruitment plan:
  - [ ] Logos Discord post in #builders / #lambda
  - [ ] X/Twitter thread with link back to ns.com LP-0002 page (per submission social policy)
  - [ ] DM Logos team early per LP-0008 pattern
- [ ] Onboarding kit:
  - [ ] One-pager: "How to test lez-private-multisig in 15 minutes"
  - [ ] Pre-generated identity files for testers who want to skip key-gen
  - [ ] FAQ for common errors
- [ ] Verification spreadsheet — for each tester, record:
  - [ ] Multisig account ID
  - [ ] Proposal ID
  - [ ] Approval tx hashes (M of them)
  - [ ] Execute tx hash
  - [ ] Tester's handle (for crediting in submission)

### 1.7 Integration tests in CI

- [ ] Write `integration_tests/tests/multisig_e2e.rs` against local standalone sequencer
- [ ] CI runs the standalone sequencer in a service container
- [ ] CI is still green after integration job added

---

## Phase 2 — Pre-submission verification (1 hour, day-of)

Do these immediately before clicking submit.

### 2.1 Code state

- [ ] `git status` shows clean working tree
- [ ] Latest commit is pushed (`git rev-parse HEAD == git rev-parse origin/main`)
- [ ] `git tag v0.1.0 && git push --tags`
- [ ] CI green on the tag commit
- [ ] No `TODO`/`FIXME`/`XXX` left in non-test code (grep)
- [ ] `cargo fmt --all --check` clean
- [ ] `RISC0_SKIP_BUILD=1 cargo clippy --workspace --exclude lez-multisig-cli --exclude idl-gen --all-targets -- -D warnings` clean

### 2.2 No secrets

- [ ] `git grep -i -E 'private[-_]?key|secret|password|api[-_]?key'` returns only documentation strings, not actual keys
- [ ] No `.env`, `.env.local`, `id_rsa`, identity JSON files in repo

### 2.3 Licenses + meta

- [ ] `LICENSE-MIT` file present
- [ ] `LICENSE-APACHE` file present
- [ ] All `Cargo.toml` files have `license = "MIT OR Apache-2.0"` (or workspace inherits)

### 2.4 README / docs

- [ ] README links to live demo (Vercel)
- [ ] README has program IDs in a "Deployed addresses" section
- [ ] `docs/architecture.md §10` benchmark table filled in
- [ ] `docs/integration.md` references actual program IDs
- [ ] Submission status section in README reflects DONE for every Phase-1 item

### 2.5 Clean clone test

- [ ] On a fresh machine (or fresh temp dir):
  - [ ] `git clone https://github.com/warfield2016/lez-private-multisig`
  - [ ] `RISC0_DEV_MODE=1 cargo test --workspace` — passes
  - [ ] `./scripts/demo.sh --dev` — runs cleanly
  - [ ] Both .bin files reproducibly built via `./scripts/build-guests.sh`

### 2.6 Video sanity

- [ ] Video uploaded and resolves at the URL in README
- [ ] Video shows the `RISC0_DEV_MODE=0` terminal output (the prize's anti-fakery check)
- [ ] Audio is clear, narration explains the architecture

---

## Phase 3 — Submission itself

### 3.1 The submission post

Per prize page, submission is a comment/PR on the ns.com LP-0002 task. Include:

- [ ] Title: `[LP-0002] Private M-of-N Multisig — lez-private-multisig submission`
- [ ] Repo link
- [ ] Live demo link (Vercel)
- [ ] Video link
- [ ] Both ProgramIds (threshold-approval + multisig)
- [ ] List of 5 external testers with their multisig account IDs
- [ ] One-paragraph write-up: what you built, the key architectural decision, what's known limitations
- [ ] Explicit mapping of each prize success criterion to where in the repo it's satisfied

### 3.2 Social-policy compliance

Per prize page:

- [ ] If posting to X/LinkedIn: link back to the ns.com LP-0002 task page (this helps you AND your followers)

### 3.3 Submission policy housekeeping

- [ ] Confirm this is your team's 1st (or ≤3rd) submission for LP-0002 — max 3 per team, ≤1/week per evaluation policy
- [ ] Note for self: feedback will be pass/fail per criterion

---

## Phase 4 — Post-submission (do not skip)

- [ ] Monitor LP-0002 task page for evaluator feedback
- [ ] Be ready to respond to "verify authorship and understanding" technical follow-up questions
- [ ] Keep CI green during evaluation window
- [ ] Don't push breaking changes to `main` until the evaluation is decided

---

## Honest gate: if Phase 1 items 1.5, 1.6, or 1.7 are still incomplete

The submission **will not satisfy all criteria.** You have three choices:

1. **Defer submission** until those items are done (3–4 weeks realistic).
2. **Submit partial** noting unmet criteria — establishes public claim but won't win on the FCFS bar.
3. **Reallocate** to LP-0008 / LP-0016 where you're closer to a complete submission.

The architectural contribution (nonce decoupling) and the host-side code are *strong* and
publicly defensible regardless of which path you take.

---

## Appendix: One-shot pre-submit verification command

When you think you're done, run this:

```bash
set -e
cd "$(git rev-parse --show-toplevel)"
echo '[check] formatting...'        && cargo fmt --all --check
echo '[check] clippy...'             && RISC0_SKIP_BUILD=1 cargo clippy --workspace \
                                          --exclude lez-multisig-cli --exclude idl-gen \
                                          --all-targets -- -D warnings
echo '[check] tests...'              && RISC0_SKIP_BUILD=1 cargo test --workspace \
                                          --exclude lez-multisig-cli --exclude idl-gen
echo '[check] guest binaries...'     && find . -path '*/docker/*.bin' | grep -E 'threshold_approval|multisig' \
                                          | wc -l | awk '$1==2 {print "  both present"} $1!=2 {exit 1}'
echo '[check] IDL committed...'      && test -f artifacts/multisig-idl.json
echo '[check] CI is green...'        && gh run list --limit 1 --json conclusion \
                                          -q '.[0].conclusion' | grep -q success
echo '[check] git is clean...'       && test -z "$(git status --porcelain)"
echo '[check] in sync with origin...' && test "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)"
echo 'ALL GREEN — ready to submit.'
```
