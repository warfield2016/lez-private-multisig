//! Pure hash helpers that must agree byte-for-byte between the circuit and the verifier.

use sha2::{Digest, Sha256};

use crate::{domain, MemberCommitment, ProposalId, VoteNullifier, HASH_LEN};

/// `H(domain::COMMITMENT || secret)`.
#[must_use]
pub fn commitment(secret: &[u8; HASH_LEN]) -> MemberCommitment {
    let mut hasher = Sha256::new();
    hasher.update(domain::COMMITMENT);
    hasher.update(secret);
    let out: [u8; HASH_LEN] = hasher.finalize().into();
    MemberCommitment(out)
}

/// `H(domain::NULLIFIER || secret || proposal_id)`.
#[must_use]
pub fn nullifier(secret: &[u8; HASH_LEN], proposal_id: &ProposalId) -> VoteNullifier {
    let mut hasher = Sha256::new();
    hasher.update(domain::NULLIFIER);
    hasher.update(secret);
    hasher.update(proposal_id.as_bytes());
    let out: [u8; HASH_LEN] = hasher.finalize().into();
    VoteNullifier(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commitment_differs_per_secret() {
        let a = commitment(&[0; 32]);
        let b = commitment(&[1; 32]);
        assert_ne!(a.0, b.0);
    }

    #[test]
    fn nullifier_independent_of_commitment() {
        // Two distinct prefixes guarantee that observing a commitment never lets you forge a
        // matching nullifier (and vice versa) without knowing the secret.
        let sec = [9; 32];
        let pid = ProposalId([3; 32]);
        let c = commitment(&sec);
        let n = nullifier(&sec, &pid);
        assert_ne!(c.0, n.0);
    }
}
