//! Stable, machine-readable error variants the verifier returns. Each is mapped to a numeric
//! code in the on-chain return so off-chain tooling can match without parsing strings.

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MultisigError {
    #[error("threshold M must satisfy 1 <= M <= N (got M={m}, N={n})")]
    InvalidThreshold { m: u32, n: u32 },

    #[error("multisig account is not initialised (data was empty)")]
    UninitializedMultisig,

    #[error("proposal account is not initialised (data was empty)")]
    UninitializedProposal,

    #[error("multisig account is missing authorization")]
    MultisigUnauthorized,

    #[error("proposal account is missing authorization")]
    ProposalUnauthorized,

    #[error(
        "proposal id mismatch: instruction declares {expected:?} but account holds {actual:?}"
    )]
    ProposalIdMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },

    #[error("proposal references a different multisig than the one provided")]
    ProposalMultisigMismatch,

    #[error("snapshot root in proposal differs from the public input of the approval proof")]
    SnapshotRootMismatch,

    #[error("approval proof's proposal_id does not match the instruction's proposal_id")]
    ProofProposalIdMismatch,

    #[error("approval proof's nullifier does not match the instruction's nullifier")]
    ProofNullifierMismatch,

    #[error("nullifier already counted — double-vote rejected")]
    NullifierAlreadyUsed,

    #[error("proposal has expired (expiry_ms = {expiry_ms})")]
    ProposalExpired { expiry_ms: u64 },

    #[error("threshold not yet met (have {have}, need {need})")]
    ThresholdNotMet { have: u32, need: u32 },

    #[error("proposal is not in Pending status (was {observed:?})")]
    NotPending {
        observed: multisig_core::ProposalStatus,
    },

    #[error("data serialization error: {0}")]
    DataDeserialization(String),
}

impl MultisigError {
    /// Stable numeric code for off-chain error matching. Add new variants below — never renumber.
    #[must_use]
    pub const fn code(&self) -> u32 {
        match self {
            Self::InvalidThreshold { .. } => 1,
            Self::UninitializedMultisig => 2,
            Self::UninitializedProposal => 3,
            Self::MultisigUnauthorized => 4,
            Self::ProposalUnauthorized => 5,
            Self::ProposalIdMismatch { .. } => 6,
            Self::ProposalMultisigMismatch => 7,
            Self::SnapshotRootMismatch => 8,
            Self::ProofProposalIdMismatch => 9,
            Self::ProofNullifierMismatch => 10,
            Self::NullifierAlreadyUsed => 11,
            Self::ProposalExpired { .. } => 12,
            Self::ThresholdNotMet { .. } => 13,
            Self::NotPending { .. } => 14,
            Self::DataDeserialization(_) => 15,
        }
    }
}
