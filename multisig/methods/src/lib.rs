//! Host-side embedding of the verifier program guest binary.
//!
//! Generates two constants:
//!   * `MULTISIG_ELF`   — the compiled riscv32im ELF.
//!   * `MULTISIG_ID`    — the Risc0 image id (32 u32 words). This is what the LEZ runtime uses
//!                        as the program's address (the `ProgramId`). The CLI's `deploy-program`
//!                        uploads the ELF; the image id is the address others use to call it.

include!(concat!(env!("OUT_DIR"), "/methods.rs"));
