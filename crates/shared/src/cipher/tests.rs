use super::*;

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

#[test]
fn a_sealed_payload_opens_only_for_its_record_and_key() {
    let cipher = Cipher::from_base64(KEY).unwrap();
    let record = Uuid::new_v4();
    let sealed = cipher.seal(record, b"{\"income\":1200}").unwrap();

    assert_eq!(sealed.key_id, cipher.key_id());
    assert!(!sealed.ciphertext.windows(6).any(|w| w == b"income"));
    assert_eq!(cipher.open(record, &sealed).unwrap(), b"{\"income\":1200}");
    assert_eq!(
        cipher.open(Uuid::new_v4(), &sealed),
        Err(CipherError::Corrupt),
        "moved to another record"
    );

    let other = Cipher::from_base64(&STANDARD.encode([7u8; 32])).unwrap();
    assert!(matches!(
        other.open(record, &sealed),
        Err(CipherError::UnknownKey(_))
    ));
}

#[test]
fn previous_keys_open_their_records_and_never_seal() {
    let old = Cipher::from_base64(KEY).unwrap();
    let record = Uuid::new_v4();
    let sealed = old.seal(record, b"before the rotation").unwrap();

    let new_key = STANDARD.encode([9u8; 32]);
    let rotated = Cipher::from_base64(&new_key)
        .unwrap()
        .with_previous([KEY, KEY, new_key.as_str()])
        .unwrap();
    assert_eq!(rotated.previous_key_ids(), vec![old.key_id().to_owned()]);
    assert_eq!(
        rotated.open(record, &sealed).unwrap(),
        b"before the rotation"
    );

    let resealed = rotated.seal(record, b"after").unwrap();
    assert_eq!(resealed.key_id, rotated.key_id());
    assert_ne!(resealed.key_id, old.key_id());
    assert!(matches!(
        old.open(record, &resealed),
        Err(CipherError::UnknownKey(_))
    ));

    assert_eq!(
        Cipher::from_base64(&new_key)
            .unwrap()
            .with_previous(["not a key"])
            .unwrap_err(),
        CipherError::InvalidKey
    );
    let shown = format!("{rotated:?}");
    assert!(!shown.contains(KEY) && !shown.contains(&new_key));
    assert!(shown.contains(old.key_id()));
}

#[test]
fn two_seals_of_the_same_payload_differ() {
    let cipher = Cipher::from_base64(KEY).unwrap();
    let record = Uuid::new_v4();
    let a = cipher.seal(record, b"same").unwrap();
    let b = cipher.seal(record, b"same").unwrap();
    assert_ne!(a.nonce, b.nonce);
    assert_ne!(a.ciphertext, b.ciphertext);
}

#[test]
fn keys_must_be_32_bytes_of_base64() {
    for bad in ["", "not base64!", &STANDARD.encode([1u8; 16])] {
        assert_eq!(
            Cipher::from_base64(bad).unwrap_err(),
            CipherError::InvalidKey
        );
    }
    assert!(!format!("{:?}", Cipher::from_base64(KEY).unwrap()).contains(KEY));
}
