//! Client SDK for the LEZ private multisig.
//!
//! This crate is the surface members and integrators use. It provides:
//!   * `Identity`        — generate / load a member secret + commitment.
//!   * `MemberSet`       — assemble N commitments into a tree; emit per-member membership proofs.
//!   * `ProofBuilder`    — generate a threshold-approval Risc0 proof for one approval.
//!   * `instruction`     — Borsh-encoded payloads ready to be wrapped in a LEZ transaction.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "tests panic on failure by design"
    )
)]

pub mod identity;
pub mod instruction;
pub mod member_set;

#[cfg(feature = "prover")]
pub mod prover;

pub use identity::Identity;
pub use member_set::MemberSet;
#[cfg(feature = "prover")]
pub use prover::{ProofBuilder, ProofError, ProofOutput};

// Re-export the core types so SDK consumers don't need a second `multisig_core` dependency.
pub use multisig_core::{
    instruction::ProposalAction, ApprovalPublic, ApprovalWitness, Instruction, MemberCommitment,
    MemberSecret, MemberSetRoot, MultisigState, Proposal, ProposalId, ProposalStatus,
    SerdeMembershipProof, VoteNullifier,
};
