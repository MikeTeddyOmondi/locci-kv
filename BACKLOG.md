# locci-kv — Backlog

Deferred / future work. Completed items graduate to [README.md](./README.md).

---

## Operations

### CI images from prebuilt binaries
- [x] `docker.yml` and `nightly.yml` copy binaries cross-built with `cargo zigbuild` (`linux-binaries.yml`) into `docker/Dockerfile.release`, instead of compiling under QEMU for 1.5 to 2.5 hours.
- [x] Dropped the Docker Hub description step (the push token cannot edit descriptions); keep the description on Docker Hub in step with the README by hand.
- [ ] `release.yml` and the nightly binaries still link on Ubuntu 24.04 (glibc 2.39) and cross-compile arm64 with gcc; build them with zigbuild too if the archives must run on older distributions.

### Export endpoint

There is no way to dump the whole store in one call. Backups read `GET /keys`
and then `GET /kv/{key}` for each key, so an export is not one point in time,
and values that are not UTF-8 cannot be read at all. A `GET /export` that
streams a RocksDB snapshot iterator (or writes a checkpoint) as JSON lines
would fix both. Not needed while the store holds a few dozen keys with rare
writes.

---

## Performance

### ~~Prefix-Based Key Listing (`feat/kv-prefix-list`)~~ — DONE

Shipped: `GET /keys/:prefix` plus real RocksDB prefix iteration in
`RocksDBStorage::list_keys`. See [README.md](./README.md#list-keys-by-prefix).
Remaining follow-up: benchmark prefix vs full scan at production data sizes.

<details>
<summary>Original entry</summary>

**Problem:** `GET /keys` scans the entire RocksDB store, causing 42-192 ms latency spikes per invocation.
Client SDKs calling this endpoint twice per request for namespace validation amplifies the bottleneck.

Current latency:
- Full scan: 42-192 ms (varies with data size)
- No filtering: returns all keys in store

**Solution:**

Add `/keys/:prefix` endpoint for efficient prefix-scoped listing:

```rust
.route("/keys/:prefix", get(list_keys_with_prefix))

async fn list_keys_with_prefix(
    State(state): State<AppState>,
    Path(prefix): Path<String>,
) -> Result<Json<ListResponse>> {
    let prefix_bytes = prefix.as_bytes();
    let keys_bytes = state.storage.list_keys(Some(prefix_bytes)).await?;
    // Decode and return only keys matching prefix
    let keys: Vec<String> = keys_bytes
        .into_iter()
        .filter_map(|k| String::from_utf8(k).ok())
        .collect();
    
    Ok(Json(ListResponse { keys, count: keys.len() }))
}
```

**Implementation checklist:**

- [x] Add `/keys/:prefix` route to `src/api/http.rs`
- [x] Verify `storage.list_keys(Some(prefix))` uses RocksDB prefix iteration (not full scan + filter)
- [x] Test: `GET /keys/locci-functions:proj_xyz` returns only keys with that prefix
- [ ] Benchmark: prefix scan vs full scan latency at various data sizes

**Expected outcome:**
- Prefix scan latency: 0-2 ms (vs 42-192 ms for full scan)
- Clients can query project-scoped keys efficiently
- Safe to merge Raft Phase 2 afterward (prefix queries won't bottleneck leader)

</details>

---

## Phase 2: Raft Consensus

**Status:** In progress on branch `feat/raft-phase-2`

Leader-follower replication for data availability and durability. No longer
blocked — prefix listing has shipped.

**Note:** Once Raft is live, all writes serialize through leader.

Raft mode forms a cluster, replicates writes and deletes through the leader,
serves reads from any node, and reloads its log on restart. 0.1.2 made it
fast and fixed a crash under concurrent writes, but these gaps remain before
it can run in production. The first four block that; the rest are nice to have.

### Automated cluster test (blocking)

No test starts a Raft cluster; `benches/bench-raft-cluster.sh` is the only
check. The 0.1.2 crash (a write racing the event loop between `ready()` and
`advance()`) was only found by benchmarking. Add an integration test that
starts 3 nodes, writes concurrently, kills the leader mid-write, and checks
every node converges on the same data.

### Log compaction with real snapshots (blocking)

The Raft log is never compacted: every write is stored once as
`__raft_log_<index>` and once as the value, so the log grows forever on disk,
and every entry is cached in memory and reloaded on start. `snapshot()`
returns an empty snapshot, which is harmless only because nothing is ever
compacted. Compact after N applied entries and build snapshots from a RocksDB
checkpoint, so a lagging or new node can catch up.

### Linearizable reads (blocking)

`GET /kv/{key}` reads the local store, so a follower or a deposed leader can
return stale data. Use raft-rs ReadIndex (or serve reads only on the leader
with a lease) for reads that must see the latest write.

### Separate Raft metadata from user keys (blocking)

The log, hard state and conf state live in the user keyspace, so `GET /keys`
lists `__raft_log_*` and a client could overwrite them. Move them to their
own RocksDB column family.

### Proposal IDs are per node

Waiting writes are matched to committed entries by a counter local to each
node. After a leader change, a new leader's entry can carry an ID that
matches an older waiting write on another node, which would then get the
wrong answer. Make IDs unique cluster-wide (node id plus counter).

### Membership changes

There is no ConfChange handling, so nodes cannot be added or removed while
running; the peer list is fixed in config.

### Forward writes to the leader

Followers reject writes with "not leader" and the leader's id, so clients
must retry against the leader. Forwarding would hide that.
