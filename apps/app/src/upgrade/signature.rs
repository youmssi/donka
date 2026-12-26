//! cosign signatures made with a key pair (`cosign sign --key`, `cosign sign-blob --key`),
//! checked with its public key and nothing else: no transparency log, no network.
//!
//! A cosign signature is ECDSA P-256 over SHA-256, DER-encoded, then base64. An image's
//! signature covers a small JSON payload that names the manifest digest it vouches for.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey as _;
use serde::Deserialize;

pub struct PublicKey(VerifyingKey);

impl PublicKey {
    /// A key as `cosign generate-key-pair` writes it (`cosign.pub`, PEM).
    pub fn from_pem(text: &str) -> Result<Self, String> {
        VerifyingKey::from_public_key_pem(text.trim())
            .map(Self)
            .map_err(|err| format!("not a cosign public key (ECDSA P-256, PEM): {err}"))
    }

    /// Checks a `cosign sign-blob` signature (base64, as `--output-signature` writes it).
    pub fn verify_blob(&self, data: &[u8], signature: &str) -> Result<(), String> {
        let der = B64
            .decode(signature.trim())
            .map_err(|_| "the signature is not base64".to_owned())?;
        let signature =
            Signature::from_der(&der).map_err(|_| "the signature is malformed".to_owned())?;
        self.0
            .verify(data, &signature)
            .map_err(|_| "the signature does not match this key".to_owned())
    }

    /// Checks an image signature: `payload` signed by this key, naming the manifest `digest`.
    pub fn verify_image(
        &self,
        digest: &str,
        payload: &[u8],
        signature: &str,
    ) -> Result<(), String> {
        self.verify_blob(payload, signature)?;
        let payload: Payload = serde_json::from_slice(payload)
            .map_err(|err| format!("the signed payload is not cosign's: {err}"))?;
        if payload.critical.kind != "cosign container image signature" {
            return Err(format!("the signed payload is a {}", payload.critical.kind));
        }
        if payload.critical.image.digest != digest {
            return Err(format!(
                "the signature is for {}, not {digest}",
                payload.critical.image.digest
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Payload {
    critical: Critical,
}

#[derive(Deserialize)]
struct Critical {
    image: Image,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Image {
    #[serde(rename = "docker-manifest-digest")]
    digest: String,
}

#[cfg(test)]
pub(crate) mod tests;
