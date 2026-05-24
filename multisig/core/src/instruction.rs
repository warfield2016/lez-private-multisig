//! Instruction enum dispatched by the LEZ verifier program.

use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::{MemberSetRoot, ProposalId, VoteNullifier};

/// On-chain instructions accepted by the verifier program.
///
/// Each instruction maps 1:1 to an `#[instruction]` in `multisig/methods/guest/src/bin/multisig.rs`,
/// which provides the SPEL IDL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub enum Instruction {
    /// Initialize a multisig with the member-set root committed to publicly.
    ///
    /// Accounts:
    /// - `multisig` (uninitialized, authorized) — the multisig state account.
    CreateMultisig {
        member_set_root: MemberSetRoot,
        threshold_m: u32,
        member_count_n: u32,
    },

    /// Open a new proposal under an existing multisig.
    ///
    /// Accounts:
    /// - `multisig` (initialized) — read; we bump its proposal nonce.
    /// - `proposal` (uninitialized, authorized) — the new proposal state account.
    CreateProposal {
        action: ProposalAction,
        /// Wall-clock expiry (unix ms). Approvals submitted after this point are rejected.
        expiry_ms: u64,
    },

    /// Cast one anonymous approval for a proposal.
    ///
    /// Accounts:
    /// - `multisig` (initialized) — read for the snapshot root + threshold.
    /// - `proposal` (initialized) — write; nullifier + count updated.
    Approve {
        proposal_id: ProposalId,
        nullifier: VoteNullifier,
        /// Risc0 receipt of `threshold-approval` guest. Verified via `env::verify`.
        ///
        /// Wire format: borsh-serialized `risc0_zkvm::Receipt`.
        receipt_bytes: Vec<u8>,
    },

    /// Execute a fully-approved proposal. Any account may invoke this.
    ///
    /// Accounts:
    /// - `multisig` (initialized) — read for threshold.
    /// - `proposal` (initialized) — marked Executed.
    /// - Plus whatever accounts the wrapped action requires.
    Execute { proposal_id: ProposalId },
}

/// The action a multisig will execute once a threshold approves.
///
/// `Transfer`/`ProgramCall` are the two canonical primitives the reference integration covers.
/// More variants can be added without breaking older clients because Borsh tags variants by
/// position — keep new variants appended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub enum ProposalAction {
    /// Transfer native balance from the multisig to a recipient.
    NativeTransfer {
        recipient: nssa_core::account::AccountId,
        amount: u128,
    },

    /// Invoke an instruction on another LEZ program. The verifier wraps the call so the
    /// instruction is signed-by-multisig (i.e., authorized).
    ProgramCall {
        program: nssa_core::program::ProgramId,
        /// Serialized instruction payload for the target program.
        data: Vec<u8>,
        /// AccountIds the target program needs. Names are positional; they correspond to the
        /// target program's IDL.
        accounts: Vec<nssa_core::account::AccountId>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use borsh::{from_slice, to_vec};

    #[test]
    fn instruction_roundtrips_borsh() {
        let ix = Instruction::CreateMultisig {
            member_set_root: MemberSetRoot([42; 32]),
            threshold_m: 3,
            member_count_n: 5,
        };
        let bytes = to_vec(&ix).expect("serialize");
        let back: Instruction = from_slice(&bytes).expect("deserialize");
        assert_eq!(ix, back);
    }

    #[test]
    fn proposal_action_roundtrips_borsh() {
        let action = ProposalAction::NativeTransfer {
            recipient: nssa_core::account::AccountId::new([1; 32]),
            amount: 12_345_u128,
        };
        let bytes = to_vec(&action).expect("serialize");
        let back: ProposalAction = from_slice(&bytes).expect("deserialize");
        assert_eq!(action, back);
    }
}
