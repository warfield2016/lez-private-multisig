//! Handler-level unit tests. These execute the verifier program's state transitions on plain
//! Rust types — no zkVM. Together they cover every state edge a real on-chain run would touch.

// Tests are allowed to panic on invariant violations (that's the point of `assert!` and
// indexing into known-length vectors); the strict workspace lints would otherwise force every
// test line through `.expect()` + `.first()`. Same logic for arithmetic_side_effects on the
// tiny `i + 1` loop ranges used to construct test fixtures.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests panic on failure by design"
)]

use nssa_core::{
    account::{Account, AccountId, AccountWithMetadata, Data, Nonce},
    program::DEFAULT_PROGRAM_ID,
};

use multisig_core::{
    instruction::ProposalAction, ApprovalPublic, MemberSecret, MemberSetRoot, MultisigState,
    ProposalId, ProposalStatus, VoteNullifier,
};

use crate::{
    approve::{approve, ApproveArgs},
    create_multisig::{create_multisig, CreateMultisigArgs},
    create_proposal::{create_proposal, CreateProposalArgs},
    execute::{execute, ExecuteArgs},
    MultisigError,
};

const MULTISIG_PROGRAM_ID: nssa_core::program::ProgramId = [42; 8];

fn fresh_account_id(byte: u8) -> AccountId {
    AccountId::new([byte; 32])
}

fn empty_account_with(authorized: bool) -> AccountWithMetadata {
    AccountWithMetadata {
        account_id: fresh_account_id(0),
        account: Account {
            program_owner: DEFAULT_PROGRAM_ID,
            balance: 0,
            data: Data::default(),
            nonce: Nonce(0),
        },
        is_authorized: authorized,
    }
}

fn loaded_account(data: Data, authorized: bool, id_byte: u8) -> AccountWithMetadata {
    AccountWithMetadata {
        account_id: fresh_account_id(id_byte),
        account: Account {
            program_owner: MULTISIG_PROGRAM_ID,
            balance: 0,
            data,
            nonce: Nonce(0),
        },
        is_authorized: authorized,
    }
}

fn three_member_setup() -> (Vec<MemberSecret>, MemberSetRoot) {
    let secrets: Vec<MemberSecret> = (0..3_u8).map(|i| MemberSecret([i + 1; 32])).collect();
    let commitments: Vec<_> = secrets.iter().map(|s| s.commitment()).collect();
    let root = multisig_core::compute_member_set_root(&commitments);
    (secrets, root)
}

#[test]
fn create_multisig_initializes_state() {
    let (_, root) = three_member_setup();
    let res = create_multisig(CreateMultisigArgs {
        multisig_target: empty_account_with(true),
        member_set_root: root,
        threshold_m: 2,
        member_count_n: 3,
    })
    .expect("create_multisig succeeds");

    let post = &res.post_states[0];
    let state = MultisigState::try_from(&post.account().data).expect("decode multisig state");
    assert_eq!(state.threshold_m, 2);
    assert_eq!(state.member_count_n, 3);
    assert_eq!(state.proposal_nonce, 0);
    assert_eq!(state.member_set_root.as_bytes(), root.as_bytes());
}

#[test]
fn create_multisig_rejects_zero_threshold() {
    let (_, root) = three_member_setup();
    let err = create_multisig(CreateMultisigArgs {
        multisig_target: empty_account_with(true),
        member_set_root: root,
        threshold_m: 0,
        member_count_n: 3,
    })
    .unwrap_err();
    assert!(matches!(err, MultisigError::InvalidThreshold { .. }));
}

#[test]
fn create_multisig_rejects_threshold_above_n() {
    let (_, root) = three_member_setup();
    let err = create_multisig(CreateMultisigArgs {
        multisig_target: empty_account_with(true),
        member_set_root: root,
        threshold_m: 5,
        member_count_n: 3,
    })
    .unwrap_err();
    assert!(matches!(err, MultisigError::InvalidThreshold { .. }));
}

#[test]
fn create_multisig_rejects_unauthorized() {
    let (_, root) = three_member_setup();
    let err = create_multisig(CreateMultisigArgs {
        multisig_target: empty_account_with(false),
        member_set_root: root,
        threshold_m: 2,
        member_count_n: 3,
    })
    .unwrap_err();
    assert_eq!(err, MultisigError::MultisigUnauthorized);
}

#[test]
fn create_proposal_derives_id_and_bumps_nonce() {
    let (_, root) = three_member_setup();
    let multisig_id = fresh_account_id(0xAA);

    let initial = MultisigState {
        member_set_root: root,
        threshold_m: 2,
        member_count_n: 3,
        proposal_nonce: 0,
    };
    let multisig_acc = loaded_account(Data::from(&initial), false, 0xAA);
    let proposal_target = AccountWithMetadata {
        account_id: fresh_account_id(0xBB),
        account: Account {
            program_owner: DEFAULT_PROGRAM_ID,
            balance: 0,
            data: Data::default(),
            nonce: Nonce(0),
        },
        is_authorized: true,
    };
    let action = ProposalAction::NativeTransfer {
        recipient: fresh_account_id(0xCC),
        amount: 1_000,
    };

    let out = create_proposal(CreateProposalArgs {
        multisig: multisig_acc,
        proposal_target,
        multisig_id,
        action: action.clone(),
        expiry_ms: 9_999_999_999,
    })
    .expect("create_proposal succeeds");

    assert_eq!(out.proposal_id, ProposalId::derive(&multisig_id, 0));

    // Multisig state nonce bumped
    let multisig_post = &out.post_states[0];
    let multisig_state = MultisigState::try_from(&multisig_post.account().data).unwrap();
    assert_eq!(multisig_state.proposal_nonce, 1);

    // Proposal initialised
    let proposal_post = &out.post_states[1];
    let proposal_state = multisig_core::Proposal::try_from(&proposal_post.account().data).unwrap();
    assert_eq!(proposal_state.id, out.proposal_id);
    assert_eq!(proposal_state.threshold_m, 2);
    assert_eq!(proposal_state.approval_count, 0);
    assert!(proposal_state.nullifiers.is_empty());
    assert_eq!(proposal_state.status, ProposalStatus::Pending);
    assert_eq!(proposal_state.action, action);
}

#[test]
fn approve_records_nullifier_and_threshold_logic() {
    let (secrets, root) = three_member_setup();
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);

    let proposal = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: ProposalAction::NativeTransfer {
            recipient: fresh_account_id(0xCC),
            amount: 1_000,
        },
        expiry_ms: 1_000_000_000_000,
        snapshot_root: root,
        threshold_m: 2,
        approval_count: 0,
        nullifiers: Vec::new(),
        status: ProposalStatus::Pending,
    };

    // Member 0 approves.
    let n0 = secrets[0].nullifier(&proposal_id);
    let public0 = ApprovalPublic {
        member_set_root: root,
        proposal_id,
        nullifier: n0,
    };

    let proposal_acc = loaded_account(Data::from(&proposal), false, 0xBB);
    let out0 = approve(ApproveArgs {
        proposal: proposal_acc,
        verified_public: public0,
        now_ms: 1_000,
        expected_proposal_id: proposal_id,
        expected_nullifier: n0,
    })
    .expect("first approval succeeds");
    assert!(!out0.threshold_reached_now);

    let mid_state = multisig_core::Proposal::try_from(&out0.post_states[0].account().data).unwrap();
    assert_eq!(mid_state.approval_count, 1);
    assert_eq!(mid_state.nullifiers.len(), 1);

    // Member 1 approves — should reach threshold.
    let n1 = secrets[1].nullifier(&proposal_id);
    let public1 = ApprovalPublic {
        member_set_root: root,
        proposal_id,
        nullifier: n1,
    };
    let proposal_acc = loaded_account(Data::from(&mid_state), false, 0xBB);
    let out1 = approve(ApproveArgs {
        proposal: proposal_acc,
        verified_public: public1,
        now_ms: 1_001,
        expected_proposal_id: proposal_id,
        expected_nullifier: n1,
    })
    .expect("second approval succeeds");
    assert!(out1.threshold_reached_now);
    let after_state =
        multisig_core::Proposal::try_from(&out1.post_states[0].account().data).unwrap();
    assert_eq!(after_state.approval_count, 2);
    assert!(after_state.is_approved());
}

#[test]
fn approve_rejects_double_vote() {
    let (secrets, root) = three_member_setup();
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);
    let n0 = secrets[0].nullifier(&proposal_id);
    let proposal_with_n0 = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: ProposalAction::NativeTransfer {
            recipient: fresh_account_id(0xCC),
            amount: 1,
        },
        expiry_ms: 1_000_000_000_000,
        snapshot_root: root,
        threshold_m: 2,
        approval_count: 1,
        nullifiers: vec![n0],
        status: ProposalStatus::Pending,
    };
    let err = approve(ApproveArgs {
        proposal: loaded_account(Data::from(&proposal_with_n0), false, 0xBB),
        verified_public: ApprovalPublic {
            member_set_root: root,
            proposal_id,
            nullifier: n0,
        },
        now_ms: 1,
        expected_proposal_id: proposal_id,
        expected_nullifier: n0,
    })
    .unwrap_err();
    assert_eq!(err, MultisigError::NullifierAlreadyUsed);
}

#[test]
fn approve_rejects_wrong_snapshot_root() {
    let (secrets, root) = three_member_setup();
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);
    let n0 = secrets[0].nullifier(&proposal_id);
    let mut proposal = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: ProposalAction::NativeTransfer {
            recipient: fresh_account_id(0xCC),
            amount: 1,
        },
        expiry_ms: 1_000_000_000_000,
        snapshot_root: root,
        threshold_m: 2,
        approval_count: 0,
        nullifiers: Vec::new(),
        status: ProposalStatus::Pending,
    };
    // Tamper with snapshot root — should reject.
    proposal.snapshot_root = MemberSetRoot([0xff; 32]);

    let err = approve(ApproveArgs {
        proposal: loaded_account(Data::from(&proposal), false, 0xBB),
        verified_public: ApprovalPublic {
            member_set_root: root,
            proposal_id,
            nullifier: n0,
        },
        now_ms: 1,
        expected_proposal_id: proposal_id,
        expected_nullifier: n0,
    })
    .unwrap_err();
    assert_eq!(err, MultisigError::SnapshotRootMismatch);
}

#[test]
fn approve_rejects_expired() {
    let (secrets, root) = three_member_setup();
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);
    let n0 = secrets[0].nullifier(&proposal_id);
    let proposal = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: ProposalAction::NativeTransfer {
            recipient: fresh_account_id(0xCC),
            amount: 1,
        },
        expiry_ms: 100,
        snapshot_root: root,
        threshold_m: 2,
        approval_count: 0,
        nullifiers: Vec::new(),
        status: ProposalStatus::Pending,
    };
    let err = approve(ApproveArgs {
        proposal: loaded_account(Data::from(&proposal), false, 0xBB),
        verified_public: ApprovalPublic {
            member_set_root: root,
            proposal_id,
            nullifier: n0,
        },
        now_ms: 200,
        expected_proposal_id: proposal_id,
        expected_nullifier: n0,
    })
    .unwrap_err();
    assert!(matches!(err, MultisigError::ProposalExpired { .. }));
}

#[test]
fn execute_requires_threshold() {
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);
    let proposal = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: ProposalAction::NativeTransfer {
            recipient: fresh_account_id(0xCC),
            amount: 1_000,
        },
        expiry_ms: 1_000_000_000_000,
        snapshot_root: MemberSetRoot([0; 32]),
        threshold_m: 2,
        approval_count: 1,
        nullifiers: vec![VoteNullifier([1; 32])],
        status: ProposalStatus::Pending,
    };
    let err = execute(ExecuteArgs {
        proposal: loaded_account(Data::from(&proposal), false, 0xBB),
        now_ms: 1,
        expected_proposal_id: proposal_id,
    })
    .unwrap_err();
    assert!(matches!(
        err,
        MultisigError::ThresholdNotMet { have: 1, need: 2 }
    ));
}

#[test]
fn execute_marks_executed_and_returns_action() {
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);
    let action = ProposalAction::NativeTransfer {
        recipient: fresh_account_id(0xCC),
        amount: 1_000,
    };
    let proposal = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: action.clone(),
        expiry_ms: 1_000_000_000_000,
        snapshot_root: MemberSetRoot([0; 32]),
        threshold_m: 2,
        approval_count: 2,
        nullifiers: vec![VoteNullifier([1; 32]), VoteNullifier([2; 32])],
        status: ProposalStatus::Pending,
    };
    let out = execute(ExecuteArgs {
        proposal: loaded_account(Data::from(&proposal), false, 0xBB),
        now_ms: 1,
        expected_proposal_id: proposal_id,
    })
    .expect("execute succeeds");
    assert_eq!(out.action, action);
    let after = multisig_core::Proposal::try_from(&out.post_states[0].account().data).unwrap();
    assert_eq!(after.status, ProposalStatus::Executed);
}

#[test]
fn execute_rejects_already_executed() {
    let multisig_id = fresh_account_id(0xAA);
    let proposal_id = ProposalId::derive(&multisig_id, 0);
    let proposal = multisig_core::Proposal {
        id: proposal_id,
        multisig: multisig_id,
        action: ProposalAction::NativeTransfer {
            recipient: fresh_account_id(0xCC),
            amount: 1_000,
        },
        expiry_ms: 1_000_000_000_000,
        snapshot_root: MemberSetRoot([0; 32]),
        threshold_m: 2,
        approval_count: 2,
        nullifiers: vec![VoteNullifier([1; 32]), VoteNullifier([2; 32])],
        status: ProposalStatus::Executed,
    };
    let err = execute(ExecuteArgs {
        proposal: loaded_account(Data::from(&proposal), false, 0xBB),
        now_ms: 1,
        expected_proposal_id: proposal_id,
    })
    .unwrap_err();
    assert!(matches!(err, MultisigError::NotPending { .. }));
}
