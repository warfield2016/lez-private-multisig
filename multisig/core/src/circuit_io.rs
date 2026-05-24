//! Wire formats between the threshold-approval guest and the verifier program.
//!
//! Both sides MUST agree byte-for-byte on these structs. Putting them in `multisig_core` makes
//! that automatic: the guest reads `ApprovalWitness` from its stdin, commits `ApprovalPublic`
//! to the journal, and the verifier deserializes the same `ApprovalPublic` from the receipt's
//! journal.

use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::{MemberSetRoot, ProposalId, VoteNullifier, HASH_LEN};

/// Private witness consumed by the threshold-approval guest. Never leaves the prover.
#[derive(Debug, Clone, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct ApprovalWitness {
    /// Member's 32-byte secret. Hashed once for the commitment, once for the nullifier.
    pub secret: [u8; HASH_LEN],
    /// Sibling hashes from leaf to root. `index` is the leaf position.
    pub merkle_path: SerdeMembershipProof,
    /// Proposal id the member is voting on. Also a public input (committed in the journal).
    pub proposal_id: ProposalId,
    /// Root the prover expects to recompute. Echoed in the journal so the verifier can
    /// constant-time match it against the proposal's snapshot root.
    pub expected_root: MemberSetRoot,
}

/// Newtype around `nssa_core::MembershipProof` so we can `derive` serde + borsh without
/// touching the upstream type. The upstream type is `(usize, Vec<[u8; 32]>)` already, so this
/// is a 1:1 wire-format match.
#[derive(Debug, Clone, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct SerdeMembershipProof {
    pub index: u32,
    pub siblings: Vec<[u8; HASH_LEN]>,
}

impl SerdeMembershipProof {
    #[must_use]
    pub fn into_nssa(self) -> nssa_core::MembershipProof {
        let Self { index, siblings } = self;
        // `index` fits in u32 by the protocol invariant `member_count_n <= u32::MAX`. Convert via
        // `usize::from` if possible; on 64-bit hosts this is lossless. We use `try_into` and
        // unwrap-via-expect so a violation surfaces loudly rather than silently truncating.
        let idx = usize::try_from(index).expect("index fits in usize on supported targets");
        (idx, siblings)
    }

    #[must_use]
    pub fn from_nssa(proof: nssa_core::MembershipProof) -> Self {
        let (idx, siblings) = proof;
        let index = u32::try_from(idx).expect("merkle index fits in u32 by protocol invariant");
        Self { index, siblings }
    }
}

/// Public output committed by the guest to the journal. The verifier checks all three match
/// what the on-chain instruction claims.
#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
pub struct ApprovalPublic {
    pub member_set_root: MemberSetRoot,
    pub proposal_id: ProposalId,
    pub nullifier: VoteNullifier,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn witness_and_public_roundtrip_borsh() {
        let w = ApprovalWitness {
            secret: [9; 32],
            merkle_path: SerdeMembershipProof {
                index: 2,
                siblings: alloc::vec![[1; 32], [2; 32], [3; 32]],
            },
            proposal_id: ProposalId([7; 32]),
            expected_root: MemberSetRoot([4; 32]),
        };
        let bytes = borsh::to_vec(&w).expect("serialize witness");
        let back: ApprovalWitness = borsh::from_slice(&bytes).expect("deserialize witness");
        assert_eq!(w.secret, back.secret);
        assert_eq!(w.proposal_id.0, back.proposal_id.0);

        let p = ApprovalPublic {
            member_set_root: MemberSetRoot([5; 32]),
            proposal_id: ProposalId([7; 32]),
            nullifier: VoteNullifier([8; 32]),
        };
        let bytes = borsh::to_vec(&p).expect("serialize public");
        let back: ApprovalPublic = borsh::from_slice(&bytes).expect("deserialize public");
        assert_eq!(p, back);
    }
}
