use super::*;

#[tokio::test]
async fn writes_under_the_url_path_of_a_folder() {
    let dir = std::env::temp_dir().join(format!("donka-storage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = ObjectStorage::from_url(
        &format!("file://{}", dir.display()),
        Vec::<(String, String)>::new(),
    )
    .unwrap();
    store
        .put("staging/credit-pme", b"zip".to_vec())
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(dir.join("staging/credit-pme")).unwrap(),
        b"zip"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_bad_url_is_a_configuration_error() {
    let err = ObjectStorage::from_url("not a url", Vec::<(String, String)>::new());
    assert!(matches!(err, Err(StoreError::Config(_))));
}

#[tokio::test]
async fn the_memory_store_can_fail_on_purpose() {
    let store = MemoryStore::default();
    store.fail_next(1);
    assert!(store.put("a", vec![1]).await.is_err());
    store.put("a", vec![2]).await.unwrap();
    assert_eq!(store.get("a"), Some(vec![2]));
}
