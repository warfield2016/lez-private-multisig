//! Identity = `MemberSecret` + derived `MemberCommitment`.
//!
//! Stored as JSON on disk for the CLI; the secret is hex-encoded but otherwise unprotected —
//! members are expected to keep their identity file in the same place they keep their wallet
//! (e.g. inside `~/.nssa/wallet`).

use std::path::Path;

use serde::{Deserialize, Serialize};

use multisig_core::{MemberCommitment, MemberSecret, HASH_LEN};

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("hex decode: {0}")]
    Hex(#[from] hex::FromHexError),
    #[error("secret was not {HASH_LEN} bytes after decoding")]
    SecretWrongLength,
}

/// A member's local identity. The secret is the only persistence; the commitment is recomputable.
#[derive(Clone)]
pub struct Identity {
    secret: MemberSecret,
}

impl Identity {
    /// Generate a fresh identity from a CSPRNG.
    #[must_use]
    pub fn generate() -> Self {
        Self {
            secret: MemberSecret::random(),
        }
    }

    /// Construct from a raw 32-byte secret.
    #[must_use]
    pub const fn from_secret(secret: MemberSecret) -> Self {
        Self { secret }
    }

    /// Load from a JSON file written by `save_to_file`.
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self, IdentityError> {
        let contents = std::fs::read_to_string(path)?;
        let stored: StoredIdentity = serde_json::from_str(&contents)?;
        let bytes = hex::decode(&stored.secret_hex)?;
        let array: [u8; HASH_LEN] = bytes
            .try_into()
            .map_err(|_| IdentityError::SecretWrongLength)?;
        Ok(Self {
            secret: MemberSecret(array),
        })
    }

    /// Save to a JSON file. Overwrites if exists.
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), IdentityError> {
        let stored = StoredIdentity {
            secret_hex: hex::encode(self.secret.0),
            commitment_hex: hex::encode(self.commitment().as_bytes()),
        };
        let json = serde_json::to_string_pretty(&stored)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// The member secret — keep private.
    #[must_use]
    pub const fn secret(&self) -> &MemberSecret {
        &self.secret
    }

    /// Publishable commitment for this identity. Share with the multisig creator.
    #[must_use]
    pub fn commitment(&self) -> MemberCommitment {
        self.secret.commitment()
    }
}

#[derive(Serialize, Deserialize)]
struct StoredIdentity {
    secret_hex: String,
    commitment_hex: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_through_file() {
        let id = Identity::generate();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("id.json");
        id.save_to_file(&path).unwrap();
        let back = Identity::load_from_file(&path).unwrap();
        assert_eq!(id.secret().0, back.secret().0);
        assert_eq!(id.commitment().as_bytes(), back.commitment().as_bytes());
    }
}
