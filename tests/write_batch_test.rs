//! Storage-level tests for ordered, atomic batch writes.

use locci_kv::config::Config;
use locci_kv::storage::rocksdb_storage::RocksDBStorage;
use locci_kv::storage::{BatchOp, Storage};

#[tokio::test]
async fn write_batch_applies_puts_and_deletes_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let storage = RocksDBStorage::new(dir.path(), &Config::default().storage.rocksdb).unwrap();
    storage.put(b"gone", b"old").await.unwrap();

    storage
        .write_batch(vec![
            BatchOp::Put(b"a".to_vec(), b"1".to_vec()),
            BatchOp::Put(b"b".to_vec(), b"2".to_vec()),
            BatchOp::Delete(b"gone".to_vec()),
            // Later ops win: the batch keeps log order.
            BatchOp::Put(b"a".to_vec(), b"3".to_vec()),
            BatchOp::Put(b"c".to_vec(), b"4".to_vec()),
            BatchOp::Delete(b"c".to_vec()),
        ])
        .await
        .unwrap();

    assert_eq!(storage.get(b"a").await.unwrap(), Some(b"3".to_vec()));
    assert_eq!(storage.get(b"b").await.unwrap(), Some(b"2".to_vec()));
    assert_eq!(storage.get(b"gone").await.unwrap(), None);
    assert_eq!(storage.get(b"c").await.unwrap(), None);
}

#[tokio::test]
async fn empty_write_batch_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let storage = RocksDBStorage::new(dir.path(), &Config::default().storage.rocksdb).unwrap();
    storage.write_batch(vec![]).await.unwrap();
    assert_eq!(storage.stats().await.unwrap().total_keys, 0);
}
