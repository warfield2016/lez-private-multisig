//! Shared types for the LEZ private multisig program.
//!
//! This crate is the single source of truth for the multisig data model. It is consumed by:
//!   * the LEZ verifier program (host + guest sides),
//!   * the threshold-approval circuit (guest side),
//!   * the SDK and CLI (host side).
//!
//! No I/O happens here; everything is pure types + pure helpers, so the same code paths run
//! identically inside and outside the zkVM.

#![cfg_attr(not(feature = "host"), no_std)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "tests panic on failure by design"
    )
)]

extern crate alloc;

use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use nssa_core::account::AccountId;
use nssa_core::{compute_digest_for_path, CommitmentSetDigest, MembershipProof};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub mod circuit_io;
pub mod hash;
pub mod instruction;
pub mod state;

pub use circuit_io::{ApprovalPublic, ApprovalWitness, SerdeMembershipProof};
pub use instruction::Instruction;
pub use state::{MultisigState, Proposal, ProposalStatus};

/// Domain-separation prefixes for every hash we compute. Centralising them here ensures the
/// circuit and the verifier agree by construction.
pub mod domain {
    /// SHA-256 prefix for a member commitment: `H("LP/Multisig/v1/Commitment" || secret)`.
    pub const COMMITMENT: &[u8; 32] = b"/LP/Multisig/v1/Commitment\x00\x00\x00\x00\x00\x00";
    /// SHA-256 prefix for a vote nullifier:
    /// `H("LP/Multisig/v1/Nullifier" || secret || proposal_id)`.
    pub const NULLIFIER: &[u8; 32] = b"/LP/Multisig/v1/Nullifier\x00\x00\x00\x00\x00\x00\x00";
    /// SHA-256 prefix for a proposal id: `H("LP/Multisig/v1/Proposal" || multisig || nonce)`.
    pub const PROPOSAL: &[u8; 32] = b"/LP/Multisig/v1/Proposal\x00\x00\x00\x00\x00\x00\x00\x00";
}

/// Length of every 32-byte digest used in this protocol.
pub const HASH_LEN: usize = 32;

/// A member's secret. Held privately by the member; never published.
#[derive(Clone, Copy, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub struct MemberSecret(pub [u8; HASH_LEN]);

impl MemberSecret {
    #[must_use]
    pub const fn new(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }

    #[cfg(feature = "host")]
    #[must_use]
    pub fn random() -> Self {
        use rand::RngCore as _;
        let mut bytes = [0_u8; HASH_LEN];
        rand::thread_rng().fill_bytes(&mut bytes);
        Self(bytes)
    }

    #[must_use]
    pub fn commitment(&self) -> MemberCommitment {
        hash::commitment(&self.0)
    }

    #[must_use]
    pub fn nullifier(&self, proposal_id: &ProposalId) -> VoteNullifier {
        hash::nullifier(&self.0, proposal_id)
    }
}

impl core::fmt::Debug for MemberSecret {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Never print the secret, even in debug.
        f.write_str("MemberSecret(<redacted>)")
    }
}

/// A member's commitment — published when the multisig is created. Hiding via preimage resistance
/// of SHA-256.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
pub struct MemberCommitment(pub [u8; HASH_LEN]);

impl MemberCommitment {
    #[must_use]
    pub const fn new(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; HASH_LEN] {
        &self.0
    }
}

impl core::fmt::Debug for MemberCommitment {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "MemberCommitment({})", hex_short(&self.0))
    }
}

/// Root of the binary SHA-256 Merkle tree over member commitments.
///
/// Uses the same hashing layout as `nssa_core::commitment::compute_digest_for_path` so any
/// `MembershipProof` produced for our tree validates with the existing LEZ helper.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
pub struct MemberSetRoot(pub CommitmentSetDigest);

impl MemberSetRoot {
    #[must_use]
    pub const fn new(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; HASH_LEN] {
        &self.0
    }
}

impl core::fmt::Debug for MemberSetRoot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "MemberSetRoot({})", hex_short(&self.0))
    }
}

/// Identifier for a proposal. Derived deterministically from the parent multisig and a nonce so
/// the SDK can construct it client-side without a round-trip.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
pub struct ProposalId(pub [u8; HASH_LEN]);

impl ProposalId {
    #[must_use]
    pub const fn new(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; HASH_LEN] {
        &self.0
    }

    /// Deterministic id for a proposal in a given multisig at a given nonce.
    #[must_use]
    pub fn derive(multisig: &AccountId, nonce: u64) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(domain::PROPOSAL);
        hasher.update(multisig.value());
        hasher.update(nonce.to_le_bytes());
        let digest: [u8; HASH_LEN] = hasher.finalize().into();
        Self(digest)
    }
}

impl core::fmt::Debug for ProposalId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "ProposalId({})", hex_short(&self.0))
    }
}

/// A vote nullifier — unique per `(member, proposal)`. Published once per approval.
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
pub struct VoteNullifier(pub [u8; HASH_LEN]);

impl VoteNullifier {
    #[must_use]
    pub const fn new(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; HASH_LEN] {
        &self.0
    }
}

impl core::fmt::Debug for VoteNullifier {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "VoteNullifier({})", hex_short(&self.0))
    }
}

/// Verify a member commitment is in the tree with the given root, using LEZ's existing helper so
/// our scheme is structurally compatible with `nssa_core::commitment`.
#[must_use]
pub fn verify_membership(
    commitment: &MemberCommitment,
    proof: &MembershipProof,
    root: &MemberSetRoot,
) -> bool {
    // `nssa_core::Commitment` is a tuple of `[u8; 32]` with a private inner — but
    // `compute_digest_for_path` reads `Commitment::to_byte_array()`. We bridge via the public
    // constructor in `nssa_core` (a thin wrapper); since we only need *hashing-equivalent* bytes
    // we materialise an `nssa_core::Commitment` with the same byte content.
    let bridged = bridge_commitment(commitment);
    let recomputed = compute_digest_for_path(&bridged, proof);
    &recomputed == root.as_bytes()
}

/// Bridge our 32-byte commitment into the `nssa_core::Commitment` newtype. Both share the same
/// underlying SHA-256 leaf encoding rules.
fn bridge_commitment(c: &MemberCommitment) -> nssa_core::Commitment {
    // `Commitment`'s field is `pub(super)` from our perspective, but it implements
    // `BorshDeserialize` over its 32 bytes, so we round-trip via that. This avoids relying on
    // any unsafe transmute and keeps us forward-compatible with future field changes.
    nssa_core::Commitment::try_from_slice(c.as_bytes())
        .expect("Commitment is a 32-byte newtype; deserialization must succeed")
}

/// Compute the binary SHA-256 Merkle root of a list of leaves using the LEZ leaf layout.
///
/// Leaf encoding: `H(commitment_bytes)` (matches `compute_digest_for_path`'s first step).
/// Internal node encoding: `H(left_child || right_child)`.
///
/// If the leaf count is not a power of two, the tree is right-padded with `DUMMY_COMMITMENT_HASH`
/// so the structure remains balanced and the verifier's membership proofs stay simple.
#[must_use]
pub fn compute_member_set_root(members: &[MemberCommitment]) -> MemberSetRoot {
    let leaf_hashes: Vec<[u8; HASH_LEN]> = members
        .iter()
        .map(|c| {
            let mut hasher = Sha256::new();
            hasher.update(c.as_bytes());
            let out: [u8; HASH_LEN] = hasher.finalize().into();
            out
        })
        .collect();

    let padded = pad_to_power_of_two(leaf_hashes);
    let root = fold_pairs(padded);
    MemberSetRoot(root)
}

fn pad_to_power_of_two(mut leaves: Vec<[u8; HASH_LEN]>) -> Vec<[u8; HASH_LEN]> {
    if leaves.is_empty() {
        leaves.push(nssa_core::DUMMY_COMMITMENT_HASH);
    }
    let mut target = 1_usize;
    while target < leaves.len() {
        target = target.checked_shl(1).expect("tree height fits in usize");
    }
    while leaves.len() < target {
        leaves.push(nssa_core::DUMMY_COMMITMENT_HASH);
    }
    leaves
}

fn fold_pairs(mut layer: Vec<[u8; HASH_LEN]>) -> [u8; HASH_LEN] {
    while layer.len() > 1 {
        let mut next = Vec::with_capacity(layer.len().div_ceil(2));
        for pair in layer.chunks(2) {
            let mut hasher = Sha256::new();
            // `chunks(2)` always yields slices of len 1 or 2; the first element exists by
            // construction. Use `first()` to keep clippy's no-indexing rule happy.
            hasher.update(
                pair.first()
                    .copied()
                    .unwrap_or(nssa_core::DUMMY_COMMITMENT_HASH),
            );
            hasher.update(
                pair.get(1)
                    .copied()
                    .unwrap_or(nssa_core::DUMMY_COMMITMENT_HASH),
            );
            let out: [u8; HASH_LEN] = hasher.finalize().into();
            next.push(out);
        }
        layer = next;
    }
    layer
        .into_iter()
        .next()
        .expect("layer non-empty after padding")
}

/// Compute a membership proof for the i-th leaf in a member set. The proof shape matches
/// `nssa_core::commitment::MembershipProof = (usize, Vec<[u8; 32]>)`.
#[must_use]
pub fn membership_proof_for(members: &[MemberCommitment], index: usize) -> MembershipProof {
    let leaf_hashes: Vec<[u8; HASH_LEN]> = members
        .iter()
        .map(|c| {
            let mut hasher = Sha256::new();
            hasher.update(c.as_bytes());
            let out: [u8; HASH_LEN] = hasher.finalize().into();
            out
        })
        .collect();
    let mut layer = pad_to_power_of_two(leaf_hashes);
    let mut path = Vec::new();
    let mut idx = index;
    while layer.len() > 1 {
        // `idx + 1` and `idx - 1` are safe by tree invariants (even idx <= len-2, odd idx >= 1)
        // but workspace clippy disallows raw arithmetic. Use checked variants so any future
        // refactor that violates the invariant panics with a clear message instead of UB.
        let sibling = if idx & 1 == 0 {
            let right = idx
                .checked_add(1)
                .expect("merkle index does not overflow usize");
            layer
                .get(right)
                .copied()
                .unwrap_or(nssa_core::DUMMY_COMMITMENT_HASH)
        } else {
            let left = idx
                .checked_sub(1)
                .expect("odd merkle index has a left sibling");
            layer
                .get(left)
                .copied()
                .unwrap_or(nssa_core::DUMMY_COMMITMENT_HASH)
        };
        path.push(sibling);
        // Fold this layer into the next.
        let mut next = Vec::with_capacity(layer.len().div_ceil(2));
        for pair in layer.chunks(2) {
            let mut hasher = Sha256::new();
            // `chunks(2)` always yields slices of len 1 or 2; the first element exists by
            // construction. Use `first()` to keep clippy's no-indexing rule happy.
            hasher.update(
                pair.first()
                    .copied()
                    .unwrap_or(nssa_core::DUMMY_COMMITMENT_HASH),
            );
            hasher.update(
                pair.get(1)
                    .copied()
                    .unwrap_or(nssa_core::DUMMY_COMMITMENT_HASH),
            );
            let out: [u8; HASH_LEN] = hasher.finalize().into();
            next.push(out);
        }
        layer = next;
        idx >>= 1;
    }
    (index, path)
}

fn hex_short(bytes: &[u8]) -> alloc::string::String {
    use core::fmt::Write as _;
    let mut s = alloc::string::String::new();
    for b in bytes.iter().take(4) {
        let _ = write!(&mut s, "{b:02x}");
    }
    s.push_str("..");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nullifier_is_deterministic_and_proposal_scoped() {
        let secret = MemberSecret([7; 32]);
        let p1 = ProposalId([1; 32]);
        let p2 = ProposalId([2; 32]);
        let n1 = secret.nullifier(&p1);
        let n1_again = secret.nullifier(&p1);
        let n2 = secret.nullifier(&p2);
        assert_eq!(
            n1.0, n1_again.0,
            "same (secret, proposal) -> same nullifier"
        );
        assert_ne!(n1.0, n2.0, "different proposals -> different nullifiers");
    }

    #[test]
    fn different_secrets_yield_different_nullifiers_for_same_proposal() {
        let p = ProposalId([3; 32]);
        let a = MemberSecret([1; 32]);
        let b = MemberSecret([2; 32]);
        assert_ne!(a.nullifier(&p).0, b.nullifier(&p).0);
    }

    #[test]
    fn merkle_root_is_stable_and_membership_verifies() {
        let members: Vec<MemberCommitment> = (0..5_u8)
            .map(|i| MemberSecret([i; 32]).commitment())
            .collect();
        let root = compute_member_set_root(&members);
        for (i, m) in members.iter().enumerate() {
            let proof = membership_proof_for(&members, i);
            assert!(
                verify_membership(m, &proof, &root),
                "membership proof for index {i} must verify"
            );
        }
    }

    #[test]
    fn padding_does_not_change_membership_for_existing_members() {
        let three: Vec<MemberCommitment> = (0..3_u8)
            .map(|i| MemberSecret([i; 32]).commitment())
            .collect();
        let mut four = three.clone();
        // Adding a different commitment changes the root, but the proofs for the originals must
        // recompute against the new root only when produced from the new tree.
        four.push(MemberSecret([42; 32]).commitment());
        let root3 = compute_member_set_root(&three);
        let root4 = compute_member_set_root(&four);
        assert_ne!(root3.0, root4.0);
        let proof_in_three = membership_proof_for(&three, 0);
        let first = three.first().expect("three members were just constructed");
        assert!(verify_membership(first, &proof_in_three, &root3));
        // Same leaf, different tree -> proof from the 3-tree must NOT verify under the 4-tree root.
        assert!(!verify_membership(first, &proof_in_three, &root4));
    }

    #[test]
    fn proposal_id_changes_with_nonce() {
        let m = AccountId::new([9; 32]);
        let a = ProposalId::derive(&m, 0);
        let b = ProposalId::derive(&m, 1);
        assert_ne!(a.0, b.0);
    }
}
