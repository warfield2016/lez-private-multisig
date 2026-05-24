//! Helpers to construct on-chain `Instruction` payloads. These are *just data* — the caller
//! is responsible for wrapping them in a `public_transaction::Message` (LEZ wallet's job).

use nssa_core::account::AccountId;

use multisig_core::{
    instruction::ProposalAction, Instruction, MemberSetRoot, ProposalId, VoteNullifier,
};

/// `CreateMultisig` payload.
#[must_use]
pub fn create_multisig(
    member_set_root: MemberSetRoot,
    threshold_m: u32,
    member_count_n: u32,
) -> Instruction {
    Instruction::CreateMultisig {
        member_set_root,
        threshold_m,
        member_count_n,
    }
}

/// `CreateProposal` payload.
#[must_use]
pub fn create_proposal(action: ProposalAction, expiry_ms: u64) -> Instruction {
    Instruction::CreateProposal { action, expiry_ms }
}

/// `Approve` payload — receipt_bytes must be Borsh-encoded `risc0_zkvm::Receipt` of the
/// threshold-approval proof.
#[must_use]
pub fn approve(
    proposal_id: ProposalId,
    nullifier: VoteNullifier,
    receipt_bytes: Vec<u8>,
) -> Instruction {
    Instruction::Approve {
        proposal_id,
        nullifier,
        receipt_bytes,
    }
}

/// `Execute` payload.
#[must_use]
pub fn execute(proposal_id: ProposalId) -> Instruction {
    Instruction::Execute { proposal_id }
}

/// Derive a multisig's `AccountId` from the founding wallet's public key + a salt. This is a
/// convenience for testing; in production the wallet provides the `AccountId`.
#[must_use]
pub fn derive_multisig_account(pubkey_bytes: &[u8; 32], salt: u64) -> AccountId {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"/LP/Multisig/v1/MultisigAccountId");
    hasher.update(pubkey_bytes);
    hasher.update(salt.to_le_bytes());
    let out: [u8; 32] = hasher.finalize().into();
    AccountId::new(out)
}
