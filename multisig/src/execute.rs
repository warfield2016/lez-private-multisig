//! Handler for `Instruction::Execute`.
//!
//! The action's cross-program invocation (CPI) is wired in the guest binary. This handler:
//!   * verifies the proposal has reached threshold,
//!   * verifies it is still Pending and not expired,
//!   * marks it Executed,
//!   * hands the action back to the caller (the guest) to actually invoke.

use nssa_core::{
    account::AccountWithMetadata,
    program::AccountPostState,
};

use multisig_core::{instruction::ProposalAction, Proposal, ProposalId, ProposalStatus};

use crate::MultisigError;

#[derive(Debug)]
pub struct ExecuteArgs {
    pub proposal: AccountWithMetadata,
    pub now_ms: u64,
    pub expected_proposal_id: ProposalId,
}

#[derive(Debug)]
pub struct ExecuteOutput {
    pub post_states: Vec<AccountPostState>,
    /// Action ready for CPI. Returned by value so the guest can construct a `ChainedCall` from
    /// it without re-decoding the proposal.
    pub action: ProposalAction,
}

pub fn execute(args: ExecuteArgs) -> Result<ExecuteOutput, MultisigError> {
    let ExecuteArgs {
        proposal,
        now_ms,
        expected_proposal_id,
    } = args;

    let mut proposal_state = decode_proposal(&proposal)?;

    if proposal_state.id.as_bytes() != expected_proposal_id.as_bytes() {
        return Err(MultisigError::ProposalIdMismatch {
            expected: *expected_proposal_id.as_bytes(),
            actual: *proposal_state.id.as_bytes(),
        });
    }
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
    if proposal_state.approval_count < proposal_state.threshold_m {
        return Err(MultisigError::ThresholdNotMet {
            have: proposal_state.approval_count,
            need: proposal_state.threshold_m,
        });
    }

    proposal_state.status = ProposalStatus::Executed;
    let action = proposal_state.action.clone();

    let mut acct = proposal.account;
    acct.data = (&proposal_state).into();

    Ok(ExecuteOutput {
        post_states: vec![AccountPostState::new(acct)],
        action,
    })
}

fn decode_proposal(meta: &AccountWithMetadata) -> Result<Proposal, MultisigError> {
    if meta.account.data.as_ref().is_empty() {
        return Err(MultisigError::UninitializedProposal);
    }
    Proposal::try_from(&meta.account.data)
        .map_err(|e| MultisigError::DataDeserialization(e.to_string()))
}
