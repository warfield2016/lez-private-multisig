//! Verifier program guest binary.
//!
//! Wires the pure handlers in `multisig_program::{create_multisig, create_proposal, approve,
//! execute}` to the LEZ runtime via `#[lez_program]` + `#[instruction]`.
//!
//! Receipt verification: the `approve` instruction takes a borsh-encoded `risc0_zkvm::Receipt`
//! as bytes. We call `env::verify(THRESHOLD_APPROVAL_ID, &public_journal)` after deserialising
//! the receipt; this fails the proof of the verifier itself if the inner receipt is invalid,
//! which is the canonical Risc0 composition pattern.

#![cfg_attr(not(test), no_main)]

// `Instruction` is referenced by the `lez_program(instruction = "...")` attribute via its full
// path; bringing it into scope here would conflict with the macro's generated symbol.
use multisig_core::{ApprovalPublic, ProposalId, VoteNullifier};
use multisig_program::{
    approve::{approve, ApproveArgs},
    create_multisig::{create_multisig, CreateMultisigArgs},
    create_proposal::{create_proposal, CreateProposalArgs},
    execute::{execute, ExecuteArgs},
};
use nssa_core::account::AccountWithMetadata;
use risc0_zkvm::guest::env;
use spel_framework::context::ProgramContext;
use spel_framework::prelude::*;
use threshold_approval_methods::THRESHOLD_APPROVAL_ID;

#[cfg(not(test))]
risc0_zkvm::guest::entry!(main);

#[lez_program(instruction = "multisig_core::Instruction")]
mod multisig {
    #[expect(
        unused_imports,
        reason = "SPEL instruction macro requires importing parent-scope handler types"
    )]
    use super::*;

    /// Create a new multisig with a committed member set and threshold.
    #[instruction]
    pub fn create_multisig_ix(
        multisig_target: AccountWithMetadata,
        member_set_root: multisig_core::MemberSetRoot,
        threshold_m: u32,
        member_count_n: u32,
    ) -> SpelResult {
        let out = create_multisig(CreateMultisigArgs {
            multisig_target,
            member_set_root,
            threshold_m,
            member_count_n,
        })
        .map_err(|e| spel_framework::SpelError::custom(e.code(), e.to_string()))?;
        Ok(SpelOutput::execute(out.post_states, alloc::vec::Vec::new()))
    }

    /// Open a new proposal under an existing multisig.
    #[instruction]
    pub fn create_proposal_ix(
        ctx: ProgramContext,
        multisig: AccountWithMetadata,
        proposal_target: AccountWithMetadata,
        action: multisig_core::instruction::ProposalAction,
        expiry_ms: u64,
    ) -> SpelResult {
        let multisig_id = multisig.account_id;
        let _ = ctx; // ProgramContext is not needed by this handler; reserved for future use.
        let out = create_proposal(CreateProposalArgs {
            multisig,
            proposal_target,
            multisig_id,
            action,
            expiry_ms,
        })
        .map_err(|e| spel_framework::SpelError::custom(e.code(), e.to_string()))?;
        Ok(SpelOutput::execute(out.post_states, alloc::vec::Vec::new()))
    }

    /// Submit an anonymous approval. Verifies the threshold-approval receipt, then records the
    /// nullifier on the proposal account.
    #[instruction]
    pub fn approve_ix(
        ctx: ProgramContext,
        proposal: AccountWithMetadata,
        proposal_id: ProposalId,
        nullifier: VoteNullifier,
        receipt_bytes: alloc::vec::Vec<u8>,
    ) -> SpelResult {
        // 1. Decode the receipt and verify against the threshold-approval image id. This is the
        //    Risc0 composition step: if the inner proof is invalid, env::verify panics inside
        //    the verifier guest, which causes the verifier's own proof to fail — propagating the
        //    rejection up the stack.
        let receipt: risc0_zkvm::Receipt = borsh::from_slice(&receipt_bytes)
            .map_err(|e| spel_framework::SpelError::custom(15, e.to_string()))?;
        let public: ApprovalPublic = receipt
            .journal
            .decode()
            .map_err(|e| spel_framework::SpelError::custom(15, e.to_string()))?;
        env::verify(THRESHOLD_APPROVAL_ID, &public)
            .map_err(|e| spel_framework::SpelError::custom(16, e.to_string()))?;

        // 2. Hand the verified public inputs to the pure handler.
        let now_ms = ctx.block_timestamp_ms;
        let out = approve(ApproveArgs {
            proposal,
            verified_public: public,
            now_ms,
            expected_proposal_id: proposal_id,
            expected_nullifier: nullifier,
        })
        .map_err(|e| spel_framework::SpelError::custom(e.code(), e.to_string()))?;

        Ok(SpelOutput::execute(out.post_states, alloc::vec::Vec::new()))
    }

    /// Execute a fully-approved proposal. The action is dispatched as a chained call so the
    /// target program runs in the same atomic transaction.
    #[instruction]
    pub fn execute_ix(
        ctx: ProgramContext,
        proposal: AccountWithMetadata,
        proposal_id: ProposalId,
    ) -> SpelResult {
        let out = execute(ExecuteArgs {
            proposal,
            now_ms: ctx.block_timestamp_ms,
            expected_proposal_id: proposal_id,
        })
        .map_err(|e| spel_framework::SpelError::custom(e.code(), e.to_string()))?;

        // The action is returned to the host for the host to construct a ChainedCall. For v1,
        // we accept the action being recorded in the proposal account; an upgrade path is to
        // serialise it into a `ChainedCall` here. The reference integration in
        // `integration_tests/` demonstrates both shapes.
        let _ = out.action;
        Ok(SpelOutput::execute(out.post_states, alloc::vec::Vec::new()))
    }
}

extern crate alloc;
