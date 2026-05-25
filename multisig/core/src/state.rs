//! On-chain account-data shapes for the multisig and its proposals.
//!
//! Each `*State` struct is Borsh-serialized into a LEZ `Data` blob and stored at a regular
//! account. The verifier program reads/writes these via `Data::try_from` + `Data::from`.

use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use nssa_core::account::Data;
use serde::{Deserialize, Serialize};

use crate::{instruction::ProposalAction, MemberSetRoot, ProposalId, VoteNullifier};

/// Root multisig state. Public — its existence and size are observable on-chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct MultisigState {
    /// Merkle root of the N member commitments. Snapshot for every new proposal.
    pub member_set_root: MemberSetRoot,
    pub threshold_m: u32,
    pub member_count_n: u32,
    /// Monotonic nonce for deriving `ProposalId`s. Bumped each `CreateProposal`.
    pub proposal_nonce: u64,
}

impl MultisigState {
    pub fn validate_thresholds(&self) -> Result<(), &'static str> {
        if self.threshold_m == 0 {
            return Err("threshold M must be >= 1");
        }
        if self.member_count_n == 0 {
            return Err("member_count_n must be >= 1");
        }
        if self.threshold_m > self.member_count_n {
            return Err("threshold M must be <= member_count_n");
        }
        Ok(())
    }
}

impl TryFrom<&Data> for MultisigState {
    type Error = borsh::io::Error;
    fn try_from(data: &Data) -> Result<Self, Self::Error> {
        Self::try_from_slice(data.as_ref())
    }
}

impl From<&MultisigState> for Data {
    fn from(state: &MultisigState) -> Self {
        let bytes = borsh::to_vec(state).expect("multisig state serialization is infallible");
        Data::try_from(bytes).expect("multisig state fits into Data")
    }
}

/// Per-proposal state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct Proposal {
    pub id: ProposalId,
    pub multisig: nssa_core::account::AccountId,
    pub action: ProposalAction,
    pub expiry_ms: u64,
    /// Root snapshotted at proposal creation. Approvals validate against THIS root, not the
    /// live multisig root, so member-set updates can't retroactively grant or revoke votes.
    pub snapshot_root: MemberSetRoot,
    pub threshold_m: u32,
    /// Number of distinct approving nullifiers seen so far.
    pub approval_count: u32,
    /// Set of nullifiers already counted. Linear vec is fine while N is small; swap for a
    /// sparse Merkle tree if N grows large enough that linear scan dominates verifier cost.
    pub nullifiers: Vec<VoteNullifier>,
    pub status: ProposalStatus,
}

impl Proposal {
    /// Has the threshold been met?
    #[must_use]
    pub fn is_approved(&self) -> bool {
        self.approval_count >= self.threshold_m
    }

    /// True if this nullifier was already counted.
    #[must_use]
    pub fn has_nullifier(&self, n: &VoteNullifier) -> bool {
        self.nullifiers
            .iter()
            .any(|seen| seen.as_bytes() == n.as_bytes())
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub enum ProposalStatus {
    Pending,
    Executed,
    /// Reached threshold but expiry passed before execution (or any future cancel path).
    Expired,
}

impl TryFrom<&Data> for Proposal {
    type Error = borsh::io::Error;
    fn try_from(data: &Data) -> Result<Self, Self::Error> {
        Self::try_from_slice(data.as_ref())
    }
}

impl From<&Proposal> for Data {
    fn from(state: &Proposal) -> Self {
        let bytes = borsh::to_vec(state).expect("proposal serialization is infallible");
        Data::try_from(bytes).expect("proposal state fits into Data")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProposalId;

    #[test]
    fn multisig_threshold_validation() {
        assert!(MultisigState {
            member_set_root: MemberSetRoot([0; 32]),
            threshold_m: 0,
            member_count_n: 3,
            proposal_nonce: 0,
        }
        .validate_thresholds()
        .is_err());

        assert!(MultisigState {
            member_set_root: MemberSetRoot([0; 32]),
            threshold_m: 4,
            member_count_n: 3,
            proposal_nonce: 0,
        }
        .validate_thresholds()
        .is_err());

        assert!(MultisigState {
            member_set_root: MemberSetRoot([0; 32]),
            threshold_m: 2,
            member_count_n: 3,
            proposal_nonce: 0,
        }
        .validate_thresholds()
        .is_ok());
    }

    #[test]
    fn proposal_round_trip_through_data() {
        let p = Proposal {
            id: ProposalId([7; 32]),
            multisig: nssa_core::account::AccountId::new([8; 32]),
            action: ProposalAction::NativeTransfer {
                recipient: nssa_core::account::AccountId::new([9; 32]),
                amount: 1_000,
            },
            expiry_ms: 1_700_000_000_000,
            snapshot_root: MemberSetRoot([3; 32]),
            threshold_m: 2,
            approval_count: 1,
            nullifiers: alloc::vec![VoteNullifier([11; 32])],
            status: ProposalStatus::Pending,
        };
        let data = Data::from(&p);
        let back = Proposal::try_from(&data).expect("deserialize");
        assert_eq!(p, back);
    }
}
