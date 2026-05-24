//! Handler for `Instruction::Approve`.
//!
//! The Risc0 receipt verification happens in the guest binary (it requires `env::verify`).
//! This handler takes the *verified* public inputs as a precondition, so the same logic is
//! callable from host-side tests with a stub `ApprovalPublic`.

use nssa_core::{
    account::AccountWithMetadata,
    program::AccountPostState,
};

use multisig_core::{ApprovalPublic, Proposal, ProposalId, ProposalStatus, VoteNullifier};

use crate::MultisigError;

#[derive(Debug)]
pub struct ApproveArgs {
    pub proposal: AccountWithMetadata,
    /// Verified output of the threshold-approval circuit. The caller is responsible for
    /// confirming `receipt.verify(THRESHOLD_APPROVAL_ID)` succeeded and that this struct
    /// reflects the receipt's journal.
    pub verified_public: ApprovalPublic,
    /// Wall-clock when this transaction is being processed. Compared against the proposal's
    /// `expiry_ms`. In tests pass a constant; in the guest pass the LEZ-supplied block time.
    pub now_ms: u64,
    /// Expected proposal id — sourced from the instruction's discriminator. Confirms the proof
    /// commits to the same id the caller claims.
    pub expected_proposal_id: ProposalId,
    /// Expected nullifier — sourced from the instruction. Confirms the proof commits to the
    /// nullifier the caller claims (and that the chain stores it correctly).
    pub expected_nullifier: VoteNullifier,
}

#[derive(Debug)]
pub struct ApproveOutput {
    pub post_states: Vec<AccountPostState>,
    /// `Some(true)` if this approval brought the proposal to threshold. Useful for emitting
    /// events / chained calls.
    pub threshold_reached_now: bool,
}

pub fn approve(args: ApproveArgs) -> Result<ApproveOutput, MultisigError> {
    let ApproveArgs {
        proposal,
        verified_public,
        now_ms,
        expected_proposal_id,
        expected_nullifier,
    } = args;

    let mut proposal_state = decode_proposal(&proposal)?;

    // 1. Status / expiry checks
    if proposal_state.status != ProposalStatus::Pending {
        return Err(MultisigError::NotPending {
            observed: proposal_state.status,
        });
    }
    if now_ms > proposal_state.expiry_ms {
        return Err(MultisigError::ProposalExpired {
            expiry_ms: proposal_state.expiry_ms,
        });
    }

    // 2. Bind the receipt's journal to the instruction.
    if verified_public.proposal_id.as_bytes() != expected_proposal_id.as_bytes() {
        return Err(MultisigError::ProofProposalIdMismatch);
    }
    if verified_public.proposal_id.as_bytes() != proposal_state.id.as_bytes() {
        return Err(MultisigError::ProposalIdMismatch {
            expected: *expected_proposal_id.as_bytes(),
            actual: *proposal_state.id.as_bytes(),
        });
    }
    if verified_public.nullifier.as_bytes() != expected_nullifier.as_bytes() {
        return Err(MultisigError::ProofNullifierMismatch);
    }
    if verified_public.member_set_root.as_bytes() != proposal_state.snapshot_root.as_bytes() {
        return Err(MultisigError::SnapshotRootMismatch);
    }

    // 3. Double-vote check.
    if proposal_state.has_nullifier(&expected_nullifier) {
        return Err(MultisigError::NullifierAlreadyUsed);
    }

    // 4. Record approval.
    proposal_state.nullifiers.push(expected_nullifier);
    proposal_state.approval_count = proposal_state
        .approval_count
        .checked_add(1)
        .expect("approval count cannot exceed u32 — implied by member_count_n bound");

    let threshold_reached_now = proposal_state.approval_count == proposal_state.threshold_m;

    let mut acct = proposal.account;
    acct.data = (&proposal_state).into();

    Ok(ApproveOutput {
        post_states: vec![AccountPostState::new(acct)],
        threshold_reached_now,
    })
}

fn decode_proposal(meta: &AccountWithMetadata) -> Result<Proposal, MultisigError> {
    if meta.account.data.as_ref().is_empty() {
        return Err(MultisigError::UninitializedProposal);
    }
    Proposal::try_from(&meta.account.data)
        .map_err(|e| MultisigError::DataDeserialization(e.to_string()))
}
