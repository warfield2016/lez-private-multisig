# Security Notes

A complement to `architecture.md` that focuses on adversary models, attack surfaces, and the
specific properties we claim. Reviewers should be able to pattern-match these against
established results (Semaphore, MACI, generic shielded-pool nullifier schemes).

## Adversary models

### Network observer (passive)

Sees: every public transaction, every account state mutation, every nullifier appended to a
proposal account.

Cannot infer: which member's secret produced any given nullifier. Pre-image resistance of
SHA-256 and the secrecy of `MemberSecret` together provide this. Even an observer who knows the
full member commitment list cannot reverse-engineer which commitment corresponds to which
nullifier without inverting SHA-256.

### Compromised submitter

A member who loses their `MemberSecret` to an attacker has the same exposure as losing any
other private key — the attacker can vote in that member's name (once per proposal). The
multisig as a whole still requires `M-1` other compromises to be subverted, exactly as for a
public multisig.

### Compromised multisig founder

The founder collects member commitments. A malicious founder could *include* the wrong
commitments (e.g., omit a member, or add a commitment they control). This is a
founding-ceremony failure, identical to a public multisig where the founder publishes the
wrong member list. Mitigation: every member should verify the `member_set_root` matches what
they computed locally from their own + everyone else's commitments before signing the
`CreateMultisig` transaction.

### Compromised LEZ validator

Cannot forge a vote, because forging requires producing a Risc0 receipt that verifies under
`THRESHOLD_APPROVAL_ID`, which requires breaking Risc0 STARK soundness. Cannot deanonymise
because the data on-chain is the same as what a network observer sees.

## Property-by-property argument

### P1 — Membership privacy

**Claim:** An observer cannot tell which N keys are members.

**Argument:** The on-chain `member_set_root` is a SHA-256 Merkle root over commitments. By
preimage resistance of SHA-256, the root reveals no information about the underlying leaves
(unless the leaves are guessable — but `MemberSecret` is 256-bit CSPRNG).

### P2 — Vote privacy

**Claim:** Given approvals from members 0 and 2 of a 4-member multisig, an observer cannot
distinguish this from approvals from members 1 and 3.

**Argument:** The on-chain footprint of an approval is `(proposal_id, nullifier, receipt)`.

* `proposal_id` is identical regardless of approver.
* `nullifier = H(NULLIFIER_PREFIX || secret_i || proposal_id)` is indistinguishable from the
  output of a random oracle queried on a fresh point. Without knowing `secret_i`, an observer
  cannot tell which member produced it.
* The Risc0 receipt is zero-knowledge: by Risc0's ZK property, the receipt reveals no
  information about the witness beyond the journal contents.

### P3 — Double-vote prevention

**Claim:** A member cannot approve the same proposal twice.

**Argument:** `nullifier = H(NULLIFIER_PREFIX || secret || proposal_id)` is deterministic.
Two valid approvals from the same member for the same proposal would produce the same
nullifier, which the verifier rejects via `has_nullifier`. Producing a *different* nullifier
for the same `(member, proposal)` would require either breaking the deterministic hash or
producing a Risc0 receipt that commits to a nullifier inconsistent with the underlying secret
— both reduce to breaking SHA-256 or Risc0 soundness.

### P4 — Execution unlinkability

**Claim:** Once `Execute` is called, the action is not linkable to specific approvers beyond
the set already revealed by P2.

**Argument:** Execution touches the multisig account, the proposal account, and whatever
accounts the action requires. None of these mutations reveal which subset of M nullifiers
were the ones that crossed the threshold — they're stored as a `Vec<VoteNullifier>` in
proposal-creation order, which carries no member-identifying information by P2.

### P5 — Forgery resistance

**Claim:** An attacker who is not a member cannot approve.

**Argument:** Approval requires a valid Risc0 receipt under `THRESHOLD_APPROVAL_ID`. The
circuit verifies `compute_digest_for_path(commitment, merkle_path) == expected_root`, so the
attacker must produce a `(secret, merkle_path)` pair whose commitment is in the tree. Without
knowing any member's secret, the attacker must invert a SHA-256 commitment — reducible to
breaking SHA-256 preimage resistance.

## Non-claims (things we explicitly do NOT promise)

* **Hiding the action.** Per the spec, the proposed action is public. Building a hidden-action
  layer on top of this (commit-reveal with a hash committed to the proposal, action revealed
  at execute) is a clean v2 extension.
* **Proposal-creator anonymity.** The `CreateProposal` transaction is submitted from a normal
  account. Using a shielded sender hides that account, but proposal creation is not part of
  the threshold-approval circuit. If a member must create the proposal anonymously, they
  should submit `CreateProposal` from a shielded account whose key is not linked to their
  identity.
* **Resistance to coordinator collusion.** This system has no coordinator; nothing to collude
  with. Compare to MACI, which adds a coordinator role and corresponding mitigation overhead.
* **Cross-multisig privacy.** If a member uses the same `MemberSecret` across two multisigs,
  an off-chain observer who knows the membership of both can link their nullifiers across
  them. Generate one identity per multisig.

## Audit checklist for reviewers

When reviewing this submission, check:

1. ☐ The threshold-approval circuit (`circuits/threshold-approval/methods/guest/src/bin/`)
   actually verifies the membership proof against `expected_root` AND derives the nullifier
   with the canonical formula.
2. ☐ The verifier program (`multisig/src/approve.rs`) constant-time-checks
   `public.member_set_root == proposal.snapshot_root`, `public.proposal_id ==
   instruction.proposal_id`, and `public.nullifier == instruction.nullifier`.
3. ☐ `proposal.snapshot_root` is set at `CreateProposal` time and never mutated.
4. ☐ `has_nullifier` rejects the duplicate *before* incrementing `approval_count`.
5. ☐ Domain-separation prefixes are distinct for commitment, nullifier, and proposal id (see
   `multisig_core::domain`).
6. ☐ The verifier's `env::verify(THRESHOLD_APPROVAL_ID, ...)` is called against the *receipt*,
   not against the raw witness or journal alone.
7. ☐ `MemberSecret`'s `Debug` impl is redacted (defensive — accidental log of a secret would
   be catastrophic).
