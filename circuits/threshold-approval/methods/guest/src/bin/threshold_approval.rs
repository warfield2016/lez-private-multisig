//! Threshold-approval ZK guest.
//!
//! Statement proven:
//!
//!   I know a `secret` such that, with `commitment = H(COMMITMENT_PREFIX || secret)`,
//!   `compute_digest_for_path(commitment, merkle_path) == expected_root`
//!   AND `nullifier = H(NULLIFIER_PREFIX || secret || proposal_id)`.
//!
//! Inputs (private):  `ApprovalWitness` read from the env channel.
//! Output  (public): `ApprovalPublic` committed to the journal.

#![no_main]

use multisig_core::{
    circuit_io::{ApprovalPublic, ApprovalWitness},
    hash::{commitment, nullifier},
    verify_membership,
};
use risc0_zkvm::guest::env;

risc0_zkvm::guest::entry!(main);

fn main() {
    // 1. Read the full private witness in one shot. Serde + bincode over the env channel is the
    //    risc0 canonical wire format.
    let witness: ApprovalWitness = env::read();

    let ApprovalWitness {
        secret,
        merkle_path,
        proposal_id,
        expected_root,
    } = witness;

    // 2. Recompute the leaf commitment under the canonical commitment hash. If `secret` is
    //    wrong, the leaf — and therefore the root — will not match.
    let leaf_commitment = commitment(&secret);

    // 3. Verify membership against the *expected* root the prover declared. This binds the
    //    prover to a specific root; the on-chain verifier then constant-time matches that root
    //    against the proposal's snapshot root.
    let proof = merkle_path.into_nssa();
    assert!(
        verify_membership(&leaf_commitment, &proof, &expected_root),
        "membership proof for commitment did not recompute to expected_root",
    );

    // 4. Derive the nullifier deterministically. Same `(secret, proposal_id)` always produces
    //    the same nullifier, so the on-chain double-vote check is purely a set membership query.
    let computed_nullifier = nullifier(&secret, &proposal_id);

    // 5. Commit the public output. Journal layout is fixed by `ApprovalPublic`'s borsh schema;
    //    the verifier program reads with the same layout.
    let public = ApprovalPublic {
        member_set_root: expected_root,
        proposal_id,
        nullifier: computed_nullifier,
    };
    env::commit(&public);
}
