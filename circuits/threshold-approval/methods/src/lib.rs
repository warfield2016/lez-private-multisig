//! Host-side wrapper for the threshold-approval guest binary.
//!
//! `embed_methods!()` (from `risc0-build`) generates `THRESHOLD_APPROVAL_ELF` (the compiled
//! guest binary) and `THRESHOLD_APPROVAL_ID` (its image id — the commitment to the binary that
//! callers verify proofs against).

include!(concat!(env!("OUT_DIR"), "/methods.rs"));

pub use multisig_core::circuit_io::{ApprovalPublic, ApprovalWitness};
