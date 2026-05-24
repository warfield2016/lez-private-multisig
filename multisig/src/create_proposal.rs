//! Handler for `Instruction::CreateProposal`.

use nssa_core::{
    account::{AccountId, AccountWithMetadata},
    program::{AccountPostState, Claim},
};

use multisig_core::{
    instruction::ProposalAction, MultisigState, Proposal, ProposalId, ProposalStatus,
};

use crate::MultisigError;

#[derive(Debug)]
pub struct CreateProposalArgs {
    pub multisig: AccountWithMetadata,
    pub proposal_target: AccountWithMetadata,
    pub multisig_id: AccountId,
    pub action: ProposalAction,
    pub expiry_ms: u64,
}

#[derive(Debug)]
pub struct CreateProposalOutput {
    pub post_states: Vec<AccountPostState>,
    /// Derived id for the new proposal — clients can construct this from the multisig + nonce
    /// without a round-trip, but the handler returns it for convenience.
    pub proposal_id: ProposalId,
}

/// Open a new proposal under an existing multisig.
///
/// We bump the multisig's `proposal_nonce`, derive the deterministic `ProposalId`, snapshot
/// the current member-set root, and initialise the proposal account.
pub fn create_proposal(
    args: CreateProposalArgs,
) -> Result<CreateProposalOutput, MultisigError> {
    let CreateProposalArgs {
        multisig,
        proposal_target,
        multisig_id,
        action,
        expiry_ms,
    } = args;

    if !proposal_target.is_authorized {
        return Err(MultisigError::ProposalUnauthorized);
    }

    let mut multisig_state = decode_multisig(&multisig)?;
    multisig_state
        .validate_thresholds()
        .map_err(|_| MultisigError::InvalidThreshold {
            m: multisig_state.threshold_m,
            n: multisig_state.member_count_n,
        })?;

    let proposal_id = ProposalId::derive(&multisig_id, multisig_state.proposal_nonce);
    multisig_state.proposal_nonce = multisig_state
        .proposal_nonce
        .checked_add(1)
        .expect("u64 proposal nonce overflow — multisig accumulated 2^64 proposals");

    let proposal = Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action,
        expiry_ms,
        snapshot_root: multisig_state.member_set_root,
        threshold_m: multisig_state.threshold_m,
        approval_count: 0,
        nullifiers: Vec::new(),
        status: ProposalStatus::Pending,
    };

    let mut multisig_acct = multisig.account;
    multisig_acct.data = (&multisig_state).into();
    let mut proposal_acct = proposal_target.account;
    proposal_acct.data = (&proposal).into();

    Ok(CreateProposalOutput {
        post_states: vec![
            AccountPostState::new(multisig_acct),
            AccountPostState::new_claimed_if_default(proposal_acct, Claim::Authorized),
        ],
        proposal_id,
    })
}

fn decode_multisig(meta: &AccountWithMetadata) -> Result<MultisigState, MultisigError> {
    if meta.account.data.as_ref().is_empty() {
        return Err(MultisigError::UninitializedMultisig);
    }
    MultisigState::try_from(&meta.account.data)
        .map_err(|e| MultisigError::DataDeserialization(e.to_string()))
}
