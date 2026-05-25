//! `lez-multisig` — member CLI for the LEZ private multisig.
//!
//! This tool emits instruction payloads (and, for `approve`, full Risc0 receipts) that the
//! standard SPEL `wallet` CLI can submit on-chain. It deliberately does **not** speak to the
//! sequencer directly — keep the network surface in `wallet`, where its key store lives.

use std::path::PathBuf;

use anyhow::{anyhow, Context, Result};
use clap::{Args, Parser, Subcommand};

use private_multisig_sdk::{
    instruction as ix, Identity, MemberCommitment, MemberSet, ProposalAction, ProposalId,
};

#[derive(Parser)]
#[command(name = "lez-multisig", version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Generate a fresh member identity (32-byte secret + derived commitment).
    GenIdentity(GenIdentityArgs),

    /// Print the public commitment of an existing identity file.
    Commitment(CommitmentArgs),

    /// Build a MemberSet JSON file from a list of commitment files.
    BuildMemberSet(BuildMemberSetArgs),

    /// Emit an `Instruction::CreateMultisig` JSON payload.
    EncodeCreateMultisig(EncodeCreateMultisigArgs),

    /// Emit an `Instruction::CreateProposal` JSON payload.
    EncodeCreateProposal(EncodeCreateProposalArgs),

    /// Generate a threshold-approval proof and emit an `Instruction::Approve` JSON payload.
    Approve(ApproveArgs),

    /// Emit an `Instruction::Execute` JSON payload.
    EncodeExecute(EncodeExecuteArgs),

    /// Derive a ProposalId from `(multisig_account, nonce)`.
    DeriveProposalId(DeriveProposalIdArgs),
}

#[derive(Args)]
struct GenIdentityArgs {
    /// Output path for the identity JSON.
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct CommitmentArgs {
    /// Identity file to read.
    identity: PathBuf,
}

#[derive(Args)]
struct BuildMemberSetArgs {
    /// One commitment per file. Each file is a hex-encoded 32-byte commitment (with or without
    /// a `0x` prefix; whitespace is trimmed).
    #[arg(required = true)]
    commitments: Vec<PathBuf>,

    /// Output path for the member-set JSON.
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EncodeCreateMultisigArgs {
    /// Member-set JSON produced by `build-member-set`.
    #[arg(short = 's', long)]
    member_set: PathBuf,
    /// Threshold M (1 <= M <= N).
    #[arg(short = 'm', long)]
    threshold: u32,
    /// Output path for the instruction JSON.
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EncodeCreateProposalArgs {
    /// Hex-encoded `AccountId` of the recipient.
    #[arg(long)]
    recipient: String,
    /// Amount to transfer.
    #[arg(long)]
    amount: u128,
    /// Expiry timestamp (unix ms). Default: 24h from now.
    #[arg(long)]
    expiry_ms: Option<u64>,
    /// Output path for the instruction JSON.
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct ApproveArgs {
    /// Identity JSON for the approving member.
    #[arg(long)]
    identity: PathBuf,
    /// Member-set JSON.
    #[arg(long)]
    member_set: PathBuf,
    /// Hex-encoded proposal id.
    #[arg(long)]
    proposal_id: String,
    /// Output path for the instruction JSON (containing the receipt).
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct EncodeExecuteArgs {
    /// Hex-encoded proposal id.
    #[arg(long)]
    proposal_id: String,
    /// Output path for the instruction JSON.
    #[arg(short, long)]
    out: PathBuf,
}

#[derive(Args)]
struct DeriveProposalIdArgs {
    /// Hex-encoded `AccountId` of the multisig.
    #[arg(long)]
    multisig_account: String,
    /// Proposal nonce (starts at 0).
    #[arg(long)]
    nonce: u64,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::GenIdentity(a) => cmd_gen_identity(a),
        Cmd::Commitment(a) => cmd_commitment(a),
        Cmd::BuildMemberSet(a) => cmd_build_member_set(a),
        Cmd::EncodeCreateMultisig(a) => cmd_encode_create_multisig(a),
        Cmd::EncodeCreateProposal(a) => cmd_encode_create_proposal(a),
        Cmd::Approve(a) => cmd_approve(a),
        Cmd::EncodeExecute(a) => cmd_encode_execute(a),
        Cmd::DeriveProposalId(a) => cmd_derive_proposal_id(a),
    }
}

fn cmd_gen_identity(args: GenIdentityArgs) -> Result<()> {
    let id = Identity::generate();
    id.save_to_file(&args.out)
        .with_context(|| format!("write identity to {}", args.out.display()))?;
    println!("Identity written to {}", args.out.display());
    println!("Commitment: 0x{}", hex::encode(id.commitment().as_bytes()));
    println!("Share the COMMITMENT (not the file) with the multisig founder.");
    Ok(())
}

fn cmd_commitment(args: CommitmentArgs) -> Result<()> {
    let id = Identity::load_from_file(&args.identity)
        .with_context(|| format!("load identity from {}", args.identity.display()))?;
    println!("0x{}", hex::encode(id.commitment().as_bytes()));
    Ok(())
}

fn cmd_build_member_set(args: BuildMemberSetArgs) -> Result<()> {
    let mut commitments = Vec::new();
    for path in &args.commitments {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("read commitment file {}", path.display()))?;
        let trimmed = raw.trim().trim_start_matches("0x");
        let bytes =
            hex::decode(trimmed).with_context(|| format!("hex decode {}", path.display()))?;
        let arr: [u8; 32] = bytes
            .try_into()
            .map_err(|_| anyhow!("commitment in {} is not 32 bytes", path.display()))?;
        commitments.push(MemberCommitment::new(arr));
    }
    let set = MemberSet::new(commitments);
    let json = serde_json::to_string_pretty(&MemberSetJson::from(&set))?;
    std::fs::write(&args.out, json)?;
    println!(
        "MemberSet written ({} members). Root: 0x{}",
        set.len(),
        hex::encode(set.root().as_bytes())
    );
    Ok(())
}

fn cmd_encode_create_multisig(args: EncodeCreateMultisigArgs) -> Result<()> {
    let set = load_member_set(&args.member_set)?;
    let ix = ix::create_multisig(set.root(), args.threshold, set.len());
    write_instruction(&args.out, &ix)?;
    println!(
        "CreateMultisig instruction written to {}",
        args.out.display()
    );
    Ok(())
}

fn cmd_encode_create_proposal(args: EncodeCreateProposalArgs) -> Result<()> {
    let recipient = parse_account_id(&args.recipient)?;
    let action = ProposalAction::NativeTransfer {
        recipient,
        amount: args.amount,
    };
    let expiry_ms = args.expiry_ms.unwrap_or_else(default_expiry_ms);
    let ix = ix::create_proposal(action, expiry_ms);
    write_instruction(&args.out, &ix)?;
    println!(
        "CreateProposal instruction written to {} (expiry_ms={expiry_ms})",
        args.out.display()
    );
    Ok(())
}

#[cfg(feature = "prover")]
fn cmd_approve(args: ApproveArgs) -> Result<()> {
    use private_multisig_sdk::ProofBuilder;

    let id = Identity::load_from_file(&args.identity)?;
    let set = load_member_set(&args.member_set)?;
    let proposal_id = parse_proposal_id(&args.proposal_id)?;

    eprintln!("Generating threshold-approval proof — this may take seconds...");
    let proof = ProofBuilder::new(&id, &set, proposal_id)
        .prove()
        .map_err(|e| anyhow!("prove: {e}"))?;
    eprintln!(
        "Proof generated in {}ms. Nullifier: 0x{}",
        proof.elapsed_ms,
        hex::encode(proof.nullifier().as_bytes())
    );

    let receipt_bytes = proof.receipt_bytes().map_err(|e| anyhow!("receipt: {e}"))?;
    let ix = ix::approve(proposal_id, *proof.nullifier(), receipt_bytes);
    write_instruction(&args.out, &ix)?;
    println!("Approve instruction written to {}", args.out.display());
    Ok(())
}

#[cfg(not(feature = "prover"))]
fn cmd_approve(_args: ApproveArgs) -> Result<()> {
    Err(anyhow!(
        "this binary was built without the `prover` feature; rebuild with --features prover"
    ))
}

fn cmd_encode_execute(args: EncodeExecuteArgs) -> Result<()> {
    let proposal_id = parse_proposal_id(&args.proposal_id)?;
    let ix = ix::execute(proposal_id);
    write_instruction(&args.out, &ix)?;
    println!("Execute instruction written to {}", args.out.display());
    Ok(())
}

fn cmd_derive_proposal_id(args: DeriveProposalIdArgs) -> Result<()> {
    let multisig = parse_account_id(&args.multisig_account)?;
    let pid = ProposalId::derive(&multisig, args.nonce);
    println!("0x{}", hex::encode(pid.as_bytes()));
    Ok(())
}

// -- helpers ----------------------------------------------------------------

#[derive(serde::Serialize, serde::Deserialize)]
struct MemberSetJson {
    root_hex: String,
    commitments_hex: Vec<String>,
}

impl From<&MemberSet> for MemberSetJson {
    fn from(set: &MemberSet) -> Self {
        Self {
            root_hex: hex::encode(set.root().as_bytes()),
            commitments_hex: set
                .commitments()
                .iter()
                .map(|c| hex::encode(c.as_bytes()))
                .collect(),
        }
    }
}

fn load_member_set(path: &PathBuf) -> Result<MemberSet> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("read member-set {}", path.display()))?;
    let parsed: MemberSetJson = serde_json::from_str(&raw)?;
    let mut commitments = Vec::with_capacity(parsed.commitments_hex.len());
    for h in &parsed.commitments_hex {
        let bytes = hex::decode(h.trim_start_matches("0x"))?;
        let arr: [u8; 32] = bytes
            .try_into()
            .map_err(|_| anyhow!("commitment hex in member-set is not 32 bytes"))?;
        commitments.push(MemberCommitment::new(arr));
    }
    let set = MemberSet::new(commitments);
    // Sanity-check the stored root matches what we recompute. Detects file tampering.
    let expected = parsed.root_hex.trim_start_matches("0x");
    let computed = hex::encode(set.root().as_bytes());
    if expected != computed {
        return Err(anyhow!(
            "member-set root mismatch: stored {expected}, recomputed {computed}"
        ));
    }
    Ok(set)
}

fn parse_account_id(s: &str) -> Result<nssa_core::account::AccountId> {
    let bytes = hex::decode(s.trim_start_matches("0x"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow!("account id must be exactly 32 bytes"))?;
    Ok(nssa_core::account::AccountId::new(arr))
}

fn parse_proposal_id(s: &str) -> Result<ProposalId> {
    let bytes = hex::decode(s.trim_start_matches("0x"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow!("proposal id must be exactly 32 bytes"))?;
    Ok(ProposalId::new(arr))
}

fn write_instruction(path: &PathBuf, ix: &multisig_core::Instruction) -> Result<()> {
    // Two forms in the output file:
    //   * `borsh_hex`: the canonical wire format the sequencer expects
    //   * `human`:     the serde JSON for debugging / pretty-printing
    let borsh_bytes = borsh::to_vec(ix)?;
    let payload = InstructionPayload {
        borsh_hex: hex::encode(&borsh_bytes),
        human: serde_json::to_value(ix)?,
    };
    let json = serde_json::to_string_pretty(&payload)?;
    std::fs::write(path, json)?;
    Ok(())
}

#[derive(serde::Serialize)]
struct InstructionPayload {
    borsh_hex: String,
    human: serde_json::Value,
}

fn default_expiry_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is sane");
    let ms = u64::try_from(now.as_millis()).expect("ms fits in u64 for centuries");
    ms.saturating_add(24 * 60 * 60 * 1_000)
}
