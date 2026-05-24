# Integration Guide

Step-by-step recipes for the two common integration patterns.

## Pattern A — Multisig as treasury

Use case: A DAO holds funds in a multisig; M members must approve every transfer.

```bash
# 1. Each member generates an identity (do this on each member's own machine).
lez-multisig gen-identity --out alice.json
lez-multisig commitment alice.json > alice.commitment   # share this 32-byte hex with founder

# (repeat for bob.json, carol.json, dave.json)

# 2. Founder assembles the member set.
lez-multisig build-member-set alice.commitment bob.commitment carol.commitment dave.commitment \
    --out members.json

# 3. Founder encodes and submits CreateMultisig with M=3, N=4.
lez-multisig encode-create-multisig --member-set members.json --threshold 3 --out create.json
wallet send-instruction \
    --program-id $MULTISIG_PROGRAM_ID \
    --instruction create.json \
    --accounts $MULTISIG_ACCOUNT

# 4. Anyone submits a transfer proposal.
lez-multisig encode-create-proposal \
    --recipient 0x<recipient-account-id-hex> \
    --amount 1000000 \
    --expiry-ms $(($(date +%s%3N) + 7 * 24 * 60 * 60 * 1000)) \
    --out proposal.json
wallet send-instruction \
    --program-id $MULTISIG_PROGRAM_ID \
    --instruction proposal.json \
    --accounts $MULTISIG_ACCOUNT $NEW_PROPOSAL_ACCOUNT

# 5. Each member approves (independently, asynchronously).
PROP_ID=$(lez-multisig derive-proposal-id --multisig-account $MULTISIG_ACCOUNT --nonce 0)
lez-multisig approve \
    --identity alice.json \
    --member-set members.json \
    --proposal-id $PROP_ID \
    --out alice_approve.json
wallet send-instruction \
    --program-id $MULTISIG_PROGRAM_ID \
    --instruction alice_approve.json \
    --accounts $PROPOSAL_ACCOUNT

# (repeat for bob_approve.json, carol_approve.json)

# 6. Once 3 approvals land, anyone executes.
lez-multisig encode-execute --proposal-id $PROP_ID --out execute.json
wallet send-instruction \
    --program-id $MULTISIG_PROGRAM_ID \
    --instruction execute.json \
    --accounts $PROPOSAL_ACCOUNT $RECIPIENT_ACCOUNT
```

## Pattern B — Multisig as authorisation layer for another program

Use case: You have a Logos program (token, AMM, custom) and want its admin instructions to be
gated by a multisig instead of a single key.

The multisig dispatches actions via `ProposalAction::ProgramCall { program, data, accounts }`.
The target program sees the multisig account as the authorising signer.

```rust
// In your program's guest binary, when validating an admin instruction:
fn upgrade_config(authority: AccountWithMetadata, ...) -> SpelResult {
    // Authority is now the multisig account, not a single key.
    assert_eq!(authority.account_id, expected_multisig_account_id());
    assert!(authority.is_authorized, "multisig must have approved this call");
    // ... proceed with the upgrade
}
```

The proposal action looks like:

```rust
ProposalAction::ProgramCall {
    program: YOUR_PROGRAM_ID,
    data: borsh::to_vec(&YourInstruction::UpgradeConfig { new_value })?,
    accounts: vec![config_account_id],
}
```

## What integrators do not need to do

* **Run a key-management infrastructure.** Each member manages their own `MemberSecret`
  locally, in the same place they keep their wallet.
* **Coordinate approvals.** Members vote asynchronously; the multisig program counts
  nullifiers as they arrive.
* **Build a custom proof system.** The `lez-multisig approve` subcommand generates the Risc0
  proof end-to-end.

## What integrators DO need to think about

* **Member-secret backup.** Losing a secret = losing that member's vote. The CLI emits JSON;
  back it up like you would any private-key file.
* **Founding-ceremony verification.** Every member should independently recompute the
  `member_set_root` from the published commitments and verify it matches the on-chain root
  before treating the multisig as initialised.
* **Member-set updates.** v1 doesn't support adding/removing members. Plan accordingly, or
  deploy a fresh multisig when membership changes.
* **Fee payment.** Approvals are submitted from a shielded account that pays fees. Members
  should ensure the sending account has balance.
