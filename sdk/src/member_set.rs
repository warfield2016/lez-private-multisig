//! A `MemberSet` represents the N member commitments behind a multisig. The set is responsible
//! for the canonical ordering (lexicographic over the commitment bytes), the Merkle root, and
//! emitting per-member membership proofs.

use multisig_core::{
    compute_member_set_root, membership_proof_for, MemberCommitment, MemberSetRoot,
    SerdeMembershipProof,
};

/// A sorted member set. Sorting makes the root deterministic regardless of input order, and
/// stable membership proofs work across clients that received the list in different orders.
#[derive(Clone, Debug)]
pub struct MemberSet {
    members: Vec<MemberCommitment>,
}

impl MemberSet {
    /// Build a member set from an arbitrary-order list of commitments.
    ///
    /// Duplicates are *kept* — they are valid Merkle leaves, and rejecting them would let an
    /// attacker grief the founding ceremony by submitting a duplicate (the deduplication
    /// rejection would be tricky to surface privately).
    #[must_use]
    pub fn new(mut members: Vec<MemberCommitment>) -> Self {
        members.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        Self { members }
    }

    #[must_use]
    pub fn len(&self) -> u32 {
        u32::try_from(self.members.len()).expect("member count fits in u32 by protocol invariant")
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    #[must_use]
    pub fn commitments(&self) -> &[MemberCommitment] {
        &self.members
    }

    /// Position of a commitment, or `None` if missing.
    #[must_use]
    pub fn index_of(&self, c: &MemberCommitment) -> Option<usize> {
        self.members
            .iter()
            .position(|m| m.as_bytes() == c.as_bytes())
    }

    /// Merkle root over the canonical (sorted) leaf order.
    #[must_use]
    pub fn root(&self) -> MemberSetRoot {
        compute_member_set_root(&self.members)
    }

    /// Membership proof for the i-th leaf.
    #[must_use]
    pub fn proof_at(&self, index: usize) -> SerdeMembershipProof {
        SerdeMembershipProof::from_nssa(membership_proof_for(&self.members, index))
    }

    /// Membership proof for a specific commitment. Returns `None` if not in the set.
    #[must_use]
    pub fn proof_for(&self, c: &MemberCommitment) -> Option<SerdeMembershipProof> {
        self.index_of(c).map(|i| self.proof_at(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multisig_core::{verify_membership, MemberSecret};

    #[test]
    fn sorting_is_deterministic() {
        let raw: Vec<_> = (0..5_u8)
            .rev()
            .map(|i| MemberSecret([i; 32]).commitment())
            .collect();
        let s1 = MemberSet::new(raw.clone());
        let s2 = MemberSet::new(raw.into_iter().rev().collect());
        assert_eq!(s1.root().as_bytes(), s2.root().as_bytes());
    }

    #[test]
    fn proof_for_each_member_verifies() {
        let secrets: Vec<_> = (0..4_u8).map(|i| MemberSecret([i; 32])).collect();
        let commitments: Vec<_> = secrets.iter().map(|s| s.commitment()).collect();
        let set = MemberSet::new(commitments.clone());
        let root = set.root();
        for c in &commitments {
            let proof = set.proof_for(c).expect("member is in the set");
            assert!(verify_membership(c, &proof.clone().into_nssa(), &root));
        }
    }

    #[test]
    fn membership_returns_none_for_outsiders() {
        let set = MemberSet::new(vec![MemberSecret([1; 32]).commitment()]);
        let outsider = MemberSecret([99; 32]).commitment();
        assert!(set.proof_for(&outsider).is_none());
    }
}
