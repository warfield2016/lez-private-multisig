//! Handler for `Instruction::CreateMultisig`.

use nssa_core::{
    account::AccountWithMetadata,
    program::{AccountPostState, Claim},
};

use multisig_core::{MemberSetRoot, MultisigState};

use crate::MultisigError;

#[derive(Debug)]
pub struct CreateMultisigArgs {
    pub multisig_target: AccountWithMetadata,
    pub member_set_root: MemberSetRoot,
    pub threshold_m: u32,
    pub member_count_n: u32,
}

#[derive(Debug)]
pub struct CreateMultisigOutput {
    pub post_states: Vec<AccountPostState>,
}

/// Initialise an empty multisig account with the given member set + threshold.
///
/// Preconditions:
/// - The multisig account is uninitialised (empty data).
/// - The multisig account is authorized in the same transaction.
/// - `1 <= threshold_m <= member_count_n`.
pub fn create_multisig(args: CreateMultisigArgs) -> Result<CreateMultisigOutput, MultisigError> {
    let CreateMultisigArgs {
        multisig_target,
        member_set_root,
        threshold_m,
        member_count_n,
    } = args;

    if !multisig_target.is_authorized {
        return Err(MultisigError::MultisigUnauthorized);
    }
    if threshold_m == 0 || threshold_m > member_count_n {
        return Err(MultisigError::InvalidThreshold {
            m: threshold_m,
            n: member_count_n,
        });
    }

    let initial = MultisigState {
        member_set_root,
        threshold_m,
        member_count_n,
        proposal_nonce: 0,
    };

    let mut acct = multisig_target.account;
    acct.data = (&initial).into();

    Ok(CreateMultisigOutput {
        post_states: vec![AccountPostState::new_claimed_if_default(
            acct,
            Claim::Authorized,
        )],
    })
}
