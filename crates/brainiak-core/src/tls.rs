//! TLS certificate pinning for Brainiak.
use sha2::{Digest, Sha256};
fn sha256_hex(data: &[u8]) -> String {
    let hash = Sha256::digest(data);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
pub struct PinningVerifier {
    pins: Vec<String>,
}
#[derive(Debug)]
pub enum PinningError {
    NoMatchingPin {
        cert_hash: String,
        expected_pins: Vec<String>,
    },
    InvalidCertificate(String),
}
impl std::fmt::Display for PinningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PinningError::NoMatchingPin {
                cert_hash,
                expected_pins,
            } => {
                write!(
                    f,
                    "certificate pinning failed: hash {cert_hash} does not match any of {expected_pins:?}"
                )
            }
            PinningError::InvalidCertificate(msg) => write!(f, "invalid certificate: {msg}"),
        }
    }
}
impl std::error::Error for PinningError {}
impl PinningVerifier {
    pub fn new(pins: &[String]) -> Self {
        Self {
            pins: pins.to_vec(),
        }
    }
    pub fn verify(&self, der_bytes: &[u8]) -> Result<(), PinningError> {
        if self.pins.is_empty() {
            return Ok(());
        }
        let cert_hash = sha256_hex(der_bytes);
        if self.pins.iter().any(|pin| pin == &cert_hash) {
            Ok(())
        } else {
            Err(PinningError::NoMatchingPin {
                cert_hash,
                expected_pins: self.pins.clone(),
            })
        }
    }
    pub fn is_active(&self) -> bool {
        !self.pins.is_empty()
    }
    pub fn pins(&self) -> &[String] {
        &self.pins
    }
}
