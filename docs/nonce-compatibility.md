# LEZ Account-Model Compatibility

The prize description calls out one specific concern from the `lez-multisig` PoC:

> Member accounts must be fresh zero-nonce keypairs claimed by the multisig program — a
> constraint that private accounts, which are owned by the privacy protocol and increment
> nonce on every use, cannot satisfy.

This document is the focused write-up reviewers will read to confirm we resolved that.

## The two LEZ properties at issue

### 1. `program_owner` field

Every LEZ `Account` has a `program_owner: ProgramId` field. For a program to *modify* an
account's data, it must be the owner. The PoC tried to make members' multisig accounts owned
by the multisig program — but shielded LEZ accounts have `program_owner = <privacy protocol>`,
not `program_owner = <user-chosen value>`. There is no claim mechanism to flip that.

### 2. Nonce semantics

LEZ has two nonce rules:
* **Public accounts**: `nonce` starts at 0 and increments by 1 per public transaction.
* **Private accounts**: `nonce` starts at `private_account_nonce_init(account_id)` and
  increments via `private_account_nonce_increment(nsk)` — a deterministic hash chain keyed by
  the nullifier secret. This means the nonce is *never* zero for a shielded account in use,
  and it changes after every spend.

## How we side-step both

We **never make a member account the program's account**. Instead:

### Member identity is a CLI-managed secret, not a LEZ account

* Each member runs `lez-multisig gen-identity` → produces a 32-byte `MemberSecret` saved as
  JSON, plus a derived 32-byte commitment.
* The commitment is what goes into the multisig's Merkle tree. It carries no `program_owner`
  field, no nonce, no LEZ account identity at all — it's just a hash.
* When the member votes, the Risc0 proof reads the secret as private input and emits the
  nullifier. The on-chain footprint of the vote (the nullifier + receipt + proposal id) is
  unrelated to the member's shielded LEZ account.

### Approvals are submitted from any shielded account

The `Approve` instruction is wrapped in a standard `privacy_preserving_transaction` whose
sender is the member's shielded account. That account behaves *exactly* as any other shielded
LEZ account — owned by the privacy protocol, nonce increments on each use. The multisig
verifier program reads only the instruction args (`proposal_id`, `nullifier`, `receipt_bytes`),
never the sender's account fields.

### The multisig account is program-owned (the normal way)

The one program-owned account in our system is the `multisig` account itself — created via a
standard `CreateMultisig` instruction the same way any LEZ program creates its own accounts.
Its `program_owner` is set by the runtime to the multisig program's `ProgramId` at
initialisation. This is the exact pattern `lez-programs/token` uses for token-definition
accounts; nothing exotic.

## What the verifier program sees, summarised

| Field | Source | What the multisig program checks |
|---|---|---|
| `instruction.proposal_id` | The Approve instruction args | Matches the loaded proposal account's id |
| `instruction.nullifier` | The Approve instruction args | Not already in the proposal's nullifier set |
| `instruction.receipt_bytes` | The Approve instruction args | Verifies under `THRESHOLD_APPROVAL_ID` |
| `receipt.journal.member_set_root` | Risc0 receipt journal | Matches `proposal.snapshot_root` |
| `receipt.journal.proposal_id` | Risc0 receipt journal | Matches `instruction.proposal_id` |
| `receipt.journal.nullifier` | Risc0 receipt journal | Matches `instruction.nullifier` |
| **Sender's shielded account fields** | — | **Not inspected.** No nonce, no owner check, nothing. |

Because the verifier doesn't touch the sender's account model, the shielded-account
constraints simply don't apply. The PoC's blocker is sidestepped, not worked around.

## Test coverage for this property

* `multisig/src/tests.rs::approve_records_nullifier_and_threshold_logic` exercises the happy
  path with no sender account in scope.
* `multisig/src/tests.rs::approve_rejects_wrong_snapshot_root` confirms the snapshot root is
  the binding constraint, not the sender.
* `multisig/src/tests.rs::approve_rejects_double_vote` confirms double-vote prevention is via
  nullifier set, again independent of sender.
