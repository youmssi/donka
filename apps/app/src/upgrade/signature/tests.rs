use super::*;
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::SigningKey;
use p256::pkcs8::{EncodePublicKey as _, LineEnding};

pub(crate) fn key_pair(seed: u8) -> (SigningKey, PublicKey) {
    let signing = SigningKey::from_bytes(&[seed; 32].into()).unwrap();
    let pem = signing
        .verifying_key()
        .to_public_key_pem(LineEnding::LF)
        .unwrap();
    (signing, PublicKey::from_pem(&pem).unwrap())
}

pub(crate) fn sign(key: &SigningKey, data: &[u8]) -> String {
    let signature: Signature = key.sign(data);
    B64.encode(signature.to_der().as_bytes())
}

pub(crate) fn payload(digest: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "critical": {
            "identity": {"docker-reference": "ghcr.io/youmssi/donka-studio"},
            "image": {"docker-manifest-digest": digest},
            "type": "cosign container image signature"
        },
        "optional": null
    }))
    .unwrap()
}

#[test]
fn a_blob_signature_verifies_with_its_key_only() {
    let (signing, public) = key_pair(7);
    let (_, other) = key_pair(8);
    let signature = sign(&signing, b"SHA256SUMS");
    public.verify_blob(b"SHA256SUMS", &signature).unwrap();
    assert!(public
        .verify_blob(b"SHA256SUMS changed", &signature)
        .is_err());
    assert!(other.verify_blob(b"SHA256SUMS", &signature).is_err());
    assert!(public.verify_blob(b"SHA256SUMS", "not base64!").is_err());
}

#[test]
fn an_image_signature_must_name_the_digest_that_runs() {
    let (signing, public) = key_pair(7);
    let payload = payload("sha256:aa");
    let signature = sign(&signing, &payload);
    public
        .verify_image("sha256:aa", &payload, &signature)
        .unwrap();
    let err = public
        .verify_image("sha256:bb", &payload, &signature)
        .unwrap_err();
    assert!(err.contains("not sha256:bb"), "{err}");
}

/// Made with `openssl dgst -sha256 -sign key.pem | base64`, the form cosign writes and
/// the offline bundle's README checks with openssl.
#[test]
fn an_openssl_signature_verifies_like_cosigns() {
    let pem = "-----BEGIN PUBLIC KEY-----\n\
        MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEXU/o2HrM2RyOAAlLC6yeQLHdRTon\n\
        Lcd+KLD6Zye+gVRLD9e3GdsdSUD9JoDTpCJ1q5X7vWCAmiYZpsHNqa7A6w==\n\
        -----END PUBLIC KEY-----\n";
    let signature = "MEUCIAdnjhtz/qzpbEhK1QfQj8gDzkzRa8Ny0BONHSQ5ouPLAiEAgiW8XXkewcQdSomPRe2nK24MSgmy7HcncMRUYcA8WBg=";
    let key = PublicKey::from_pem(pem).unwrap();
    key.verify_blob(b"hello\n", signature).unwrap();
    assert!(key.verify_blob(b"hello", signature).is_err());
    assert!(PublicKey::from_pem("ssh-ed25519 AAAA").is_err());
}
