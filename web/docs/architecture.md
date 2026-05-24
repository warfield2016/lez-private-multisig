# Architecture

This document covers the threshold-proof scheme, nullifier design, LEZ account-model
compatibility, security assumptions, known limitations, and integration instructions for
`lez-private-multisig`.

## 1. Goal recap

Given N members holding shielded LEZ accounts, allow any M of them to approve a proposed
on-chain action such that:

1. **Membership privacy** — observers cannot tell which N public keys are members.
2. **Vote privacy** — observers cannot tell which subset of M members approved.
3. **Double-vote prevention** — a member cannot approve the same proposal twice.
4. **Execution unlinkability** — once executed, the action is not linkable to any individual
   approver.
5. **LEZ compatibility** — works with shielded accounts that have monotonically-increasing
   nonces and are owned by the privacy protocol, not by the multisig program.

Goals 1–4 are achieved by the threshold-approval ZK circuit. Goal 5 is the architectural
contribution that the `lez-multisig` PoC could not satisfy.

## 2. The decoupling that makes shielded membership work

The PoC's blocker was treating member accounts as zero-nonce, program-claimed LEZ accounts.
Shielded accounts are neither.

**This implementation decouples three concepts that the PoC conflated:**

| Concept | Owner | Purpose |
|---|---|---|
| **Member identity** | The member's local `MemberSecret` | Witness used to prove "I am a member" and to derive nullifiers |
| **Shielded LEZ account** | The privacy protocol (LEZ runtime) | Pays fees, hides sender, increments nonce per use |
| **Multisig account** | The multisig program | Holds member-set root, threshold, and proposal nonce |

The multisig verifier program never inspects the sender's LEZ account. It only checks:

1. The ZK proof verifies against the threshold-approval image id.
2. The proof's public output (root, proposal_id, nullifier) matches what the on-chain
   instruction declares.
3. The nullifier hasn't been seen before for this proposal.

A member can therefore use **any** shielded account to submit their approval — the privacy
protocol hides which one. Nonces on the sending account increment normally on the LEZ side;
the multisig program doesn't touch them.

## 3. Threshold-approval circuit

The circuit (`circuits/threshold-approval/methods/guest/src/bin/threshold_approval.rs`) is a
RISC Zero zkVM guest. Statement proven:

> I know a `secret` such that, with `c = H(COMMITMENT_PREFIX || secret)`,
> `compute_digest_for_path(c, merkle_path) == expected_root`,
> AND `nullifier = H(NULLIFIER_PREFIX || secret || proposal_id)`.

Where:

* `H` is SHA-256 (LEZ's native hash — Risc0 accelerates it via the RV32 SHA precompile, making
  it the cheapest hash to use inside the zkVM).
* `compute_digest_for_path` is `nssa_core::compute_digest_for_path` — the same Merkle path
  verifier the rest of LEZ uses. Re-using it means our member tree is *structurally identical*
  to LEZ's commitment-set tree, so we inherit any future security review of that code.
* `COMMITMENT_PREFIX` and `NULLIFIER_PREFIX` are 32-byte domain-separation tags
  (`/LP/Multisig/v1/Commitment` and `/LP/Multisig/v1/Nullifier`). Distinct prefixes prevent any
  collision between hashes in different roles.

**Private inputs** (read via `env::read`): `secret`, `merkle_path`, `proposal_id`,
`expected_root`.

**Public output** (committed to the journal): `ApprovalPublic { member_set_root, proposal_id,
nullifier }`.

## 4. Member registration

1. Each prospective member runs `lez-multisig gen-identity` locally. The CLI generates a 32-byte
   secret from a CSPRNG and computes the commitment `c = H(COMMITMENT_PREFIX || secret)`.
2. Each member shares **only the commitment** (32 bytes) with the founding party. The secret
   never leaves their machine.
3. The founder runs `lez-multisig build-member-set` over the collected commitments. The CLI
   sorts them lexicographically so the resulting root is deterministic regardless of receipt
   order, and emits a `member-set.json`.
4. The founder calls `CreateMultisig { member_set_root, threshold_m, member_count_n }` on the
   verifier program. The multisig account is now initialised.

## 5. Approval flow

1. Anyone calls `CreateProposal { action, expiry_ms }`. The verifier:
   * snapshots the live `member_set_root` into the new proposal account (`snapshot_root`),
   * bumps the multisig's `proposal_nonce`,
   * derives `proposal_id = H(PROPOSAL_PREFIX || multisig_id || nonce)` deterministically.
2. Each approving member:
   a. Computes `nullifier = H(NULLIFIER_PREFIX || secret || proposal_id)` locally.
   b. Generates a Risc0 receipt with `ApprovalWitness { secret, merkle_path, proposal_id,
      expected_root }`.
   c. Submits `Approve { proposal_id, nullifier, receipt_bytes }`.
3. The verifier guest:
   a. Deserialises the receipt and calls `env::verify(THRESHOLD_APPROVAL_ID, &public_journal)`
      — this is the Risc0 composition step. If the inner proof is invalid, the verifier's own
      proof becomes unprovable, propagating the rejection up the stack.
   b. Confirms `public_journal.proposal_id == instruction.proposal_id` and
      `public_journal.nullifier == instruction.nullifier`.
   c. Confirms `public_journal.member_set_root == proposal.snapshot_root` — this is what binds
      the approval to a specific historical state of the member set, defeating
      added-after-the-fact attacks.
   d. Rejects if the nullifier is already in the proposal's nullifier set.
   e. Inserts the nullifier and increments `approval_count`.
4. Once `approval_count >= threshold_m`, anyone calls `Execute { proposal_id }`. The verifier
   marks the proposal `Executed` and the action is dispatched.

## 6. Why each design choice

### SHA-256 over Poseidon

The "textbook" ZK choice would be Poseidon — a hash designed for low constraint count in arith-
metised circuits. In Risc0, however, programs are compiled to RISC-V and run on a STARK prover.
SHA-256 has a dedicated RV32 precompile, making it dramatically faster than software Poseidon
inside the zkVM. The LEZ runtime made the same choice (see `nssa_core::commitment`), and
sharing the hash makes our commitment tree byte-compatible with their helpers.

### Per-proposal nullifiers, not per-multisig

`nullifier = H(secret || proposal_id)` means:

* **Same (member, proposal) → same nullifier** → on-chain double-vote check is a set membership
  query (O(N) with `Vec<VoteNullifier>`; switchable to a sparse Merkle tree for large N).
* **Across proposals, nullifiers are unlinkable** by preimage resistance of SHA-256 — observers
  cannot tell from two nullifiers whether the same member produced both.

### Snapshotted member-set root per proposal

If we validated approvals against the live `member_set_root`, an add-member operation between
proposal creation and the final approval would let the new member retroactively vote, and a
remove-member operation would *invalidate* in-flight approvals that already landed. Snapshotting
the root at proposal creation cleanly separates governance state changes from in-flight
proposals: each proposal lives in its own historical snapshot.

### One proof per approval, not aggregated

We accept M individual proofs rather than one aggregated proof. Reasons:
1. Async UX — members approve at different times; aggregation requires coordination.
2. Smaller per-call cost on the LEZ side.
3. Aggregated proofs would let an external coordinator see all M approvals at once, weakening
   privacy unless additional measures are taken.

The tradeoff is M Risc0 verifications instead of one. With LEZ's native Risc0 stack, each
verification is one `env::verify` call; the absolute cost is documented under §10 (Benchmarks).

### Action stored on-chain, not committed to a hash

The spec explicitly states: *"the proposed action may be public; only member identity and vote
are private."* Storing the action in the proposal account simplifies execution dispatch and
matches the principle-of-least-surprise for governance use cases.

## 7. LEZ account-model compatibility

The verifier program is itself a Risc0 guest, following the lez-programs/token pattern:

* `multisig/methods/guest/` — `#[lez_program]` dispatcher using `spel-framework`.
* `multisig/` — pure handlers, no zkVM dependency.
* `multisig/methods/` — host-side ELF embedding (`MULTISIG_ELF`, `MULTISIG_ID`).

Critically, **member accounts are not LEZ-program-owned**. A member's `MemberSecret` lives on
their machine; their on-chain shielded account is owned by the privacy protocol (as required
by LEZ for private accounts), not by the multisig program. The multisig account itself is the
only program-owned account in the system — and it is created via standard `CreateMultisig`,
not a special claim mechanism.

This sidesteps the constraint that broke the PoC: shielded accounts have monotonically-
incrementing nonces and cannot be claimed-as-zero-nonce-keypairs by a foreign program.

## 8. Security assumptions

| Assumption | Why we rely on it |
|---|---|
| SHA-256 is collision- and preimage-resistant | Standard; underpins every hash in LEZ |
| Risc0 STARK soundness for `riscv32im` | Trusted-setup-free; Risc0 v3.0.5 (pinned) |
| LEZ runtime correctly enforces `env::verify` semantics | Same trust as every other LEZ program |
| Members keep their `MemberSecret` private | Symmetric with private-key custody for normal accounts |
| Member commitments are correctly collected at setup | Founding-ceremony failure mode; not crypto |

## 9. Known limitations

1. **Membership-set updates are not yet implemented.** Adding or removing members requires a
   separate instruction (planned for v2) plus careful handling of in-flight proposals
   (snapshot-root design already accommodates this).
2. **Linear nullifier scan.** For a multisig with N=1000 and proposals receiving 500 approvals,
   the on-chain nullifier scan is O(500) per approval. A sparse Merkle tree of nullifiers is the
   v2 upgrade; the wire format already includes a `nullifiers: Vec<VoteNullifier>` that can be
   swapped without breaking serialised state.
3. **No proposal cancellation.** A proposal lives until executed or expired. Adding a `Cancel`
   instruction (M-threshold-gated like Execute) is straightforward but out of scope for v1.
4. **No cross-multisig privacy.** Two multisig programs that share members can be linked by
   off-chain analysis if they reuse the same `MemberSecret`. Best practice (documented for
   users) is to generate a fresh identity per multisig.
5. **Action is public.** Per the spec, only the vote is private. Hiding the action would require
   a separate commit-reveal layer.

## 10. Benchmarks (to be filled in after deployment)

Run `scripts/demo.sh` to populate these:

| Metric | Value |
|---|---|
| Threshold-approval proof generation (laptop, `RISC0_DEV_MODE=0`) | TBD |
| Verifier program CU per `Approve` | TBD |
| Verifier program CU per `Execute` | TBD |
| Verifier program CU per `CreateProposal` | TBD |

## 11. Integration guide

See [docs/integration.md](integration.md) for a step-by-step walkthrough of integrating the
multisig as an authorisation layer in front of any LEZ program (token, AMM, governance).
