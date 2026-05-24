//! Threshold-approval proof builder. Wraps Risc0's host prover.
//!
//! Behind the `prover` feature so callers that only need to *read* multisig state (e.g. an
//! explorer) don't need to build the threshold-approval ELF.

use risc0_zkvm::{default_prover, ExecutorEnv, Receipt};

use multisig_core::{ApprovalPublic, ApprovalWitness, MemberSetRoot, ProposalId, VoteNullifier};
use threshold_approval_methods::{THRESHOLD_APPROVAL_ELF, THRESHOLD_APPROVAL_ID};

use crate::{Identity, MemberSet};

#[derive(Debug, thiserror::Error)]
pub enum ProofError {
    #[error("identity is not a member of the provided MemberSet")]
    NotAMember,
    #[error("risc0: {0}")]
    Risc0(anyhow::Error),
    #[error("borsh: {0}")]
    Borsh(#[from] borsh::io::Error),
    #[error("decode journal: {0}")]
    DecodeJournal(anyhow::Error),
}

/// Output of a successful threshold approval proof.
pub struct ProofOutput {
    /// The full Risc0 receipt. Serialise with `borsh::to_vec` for the `Approve` instruction.
    pub receipt: Receipt,
    /// The verified public output (same as `receipt.journal.decode::<ApprovalPublic>()`).
    pub public: ApprovalPublic,
    /// Wall-clock elapsed for proof generation. Useful for the demo video.
    pub elapsed_ms: u128,
}

impl ProofOutput {
    /// Serialise the receipt for the on-chain `Approve` instruction.
    pub fn receipt_bytes(&self) -> Result<Vec<u8>, ProofError> {
        Ok(borsh::to_vec(&self.receipt)?)
    }

    #[must_use]
    pub const fn nullifier(&self) -> &VoteNullifier {
        &self.public.nullifier
    }

    #[must_use]
    pub const fn proposal_id(&self) -> &ProposalId {
        &self.public.proposal_id
    }

    #[must_use]
    pub const fn member_set_root(&self) -> &MemberSetRoot {
        &self.public.member_set_root
    }

    /// The image id this receipt verifies against. Useful for sanity-checks at the call site.
    #[must_use]
    pub fn expected_image_id() -> [u32; 8] {
        THRESHOLD_APPROVAL_ID
    }
}

pub struct ProofBuilder<'a> {
    identity: &'a Identity,
    member_set: &'a MemberSet,
    proposal_id: ProposalId,
}

impl<'a> ProofBuilder<'a> {
    #[must_use]
    pub const fn new(
        identity: &'a Identity,
        member_set: &'a MemberSet,
        proposal_id: ProposalId,
    ) -> Self {
        Self {
            identity,
            member_set,
            proposal_id,
        }
    }

    /// Run the prover. Blocking; can take seconds on a laptop with `RISC0_DEV_MODE=0`.
    pub fn prove(self) -> Result<ProofOutput, ProofError> {
        let Self {
            identity,
            member_set,
            proposal_id,
        } = self;
        let commitment = identity.commitment();
        let proof = member_set
            .proof_for(&commitment)
            .ok_or(ProofError::NotAMember)?;
        let expected_root = member_set.root();

        let witness = ApprovalWitness {
            secret: identity.secret().0,
            merkle_path: proof,
            proposal_id,
            expected_root,
        };

        let env = ExecutorEnv::builder()
            .write(&witness)
            .map_err(|e| ProofError::Risc0(anyhow::anyhow!("env write: {e}")))?
            .build()
            .map_err(|e| ProofError::Risc0(anyhow::anyhow!("env build: {e}")))?;

        let started = std::time::Instant::now();
        let prove_info = default_prover()
            .prove(env, THRESHOLD_APPROVAL_ELF)
            .map_err(ProofError::Risc0)?;
        let elapsed_ms = started.elapsed().as_millis();

        let receipt = prove_info.receipt;
        let public: ApprovalPublic = receipt
            .journal
            .decode()
            .map_err(|e| ProofError::DecodeJournal(anyhow::anyhow!("journal decode: {e}")))?;

        Ok(ProofOutput {
            receipt,
            public,
            elapsed_ms,
        })
    }
}
