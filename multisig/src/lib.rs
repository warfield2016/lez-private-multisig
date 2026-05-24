//! Pure handler logic for the private-multisig verifier program.
//!
//! Functions here are **pure**: they take account-state inputs and produce account-state
//! outputs, with no zkVM, RPC, or filesystem dependencies. The guest binary in
//! `multisig/methods/guest/src/bin/multisig.rs` does only two things:
//!
//!   1. dispatches `Instruction` variants to handlers here,
//!   2. for `Approve`, verifies the Risc0 receipt with `env::verify` and passes the verified
//!      public inputs through.
//!
//! This split keeps the handler logic 100% testable on the host without proof generation.

pub use multisig_core as core;

pub mod approve;
pub mod create_multisig;
pub mod create_proposal;
pub mod error;
pub mod execute;

#[cfg(test)]
mod tests;

pub use error::MultisigError;
