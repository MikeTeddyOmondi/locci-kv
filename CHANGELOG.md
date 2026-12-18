# Changelog

All notable changes to locci-kv are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Changed
- CI images (`docker.yml`, `nightly.yml`) are made from prebuilt binaries, as locci-payments does: `linux-binaries.yml` cross-builds amd64 and arm64 with `cargo zigbuild` against glibc 2.36, so the binaries fit the Debian 12 distroless runtime, and `docker/Dockerfile.release` only copies them in. No QEMU: a run that took 1.5 to 2.5 hours should take minutes. `docker/Dockerfile` still builds from source, for local use.
- `nightly.yml`: the image binaries job is `image-binaries`, not a second `binaries` (the archives job already has that name); GitHub rejected the file with two.
- `docker.yml` no longer updates the Docker Hub description: the push token can read and write the repository but not edit its description, so the step failed with Forbidden on every master run since August and turned runs red after a good push. Edit the description on Docker Hub by hand.

## [0.1.2] - 2026-12-17

Raft mode is much faster and no longer crashes under concurrent writes.
On a local 3-node cluster with 100 connections, writes went from 496/s
(p99 295 ms) to 4,805/s (p99 69 ms), a single write from about 180 ms to
under 1 ms, and reads from 55k/s to 213k/s. Single-node mode (Raft off)
gains the logging fix only.

### Fixed

- A node's Raft loop could panic under concurrent writes ("the last one of
  unstable.slice has different index"). HTTP handlers proposed straight into
  the Raft node while the loop was between `ready()` and `advance()`, which
  raft-rs forbids. Proposals now go through a channel that only the event
  loop drains, so nothing else touches the Raft node.
- The applied index now advances (`advance_apply()` after applying committed
  entries, as raft-rs requires).
- Logging honours `logging.level` from the config; `--log-level` or
  `LOCCI_KV_LOG_LEVEL` override it and `RUST_LOG` still wins. Per-request
  and per-message logs moved to debug: a 30-second write test had written
  1.85 GB of log per node.

### Changed

- The Raft loop handles Ready as soon as a proposal or message arrives
  instead of waiting for the next 100 ms tick. The tick now only drives
  election and heartbeat timers, whose timing is unchanged.
- Queued proposals and incoming Raft messages are taken in batches, and
  each Ready's log entries and committed entries are written to RocksDB in
  one atomic `WriteBatch` (new `Storage::write_batch`).
- Raft connections set `TCP_NODELAY`.
- The Docker workflow builds once per ref: a new push to a pull request
  cancels that PR's older image build, while master and tag builds queue
  rather than being cancelled mid-push.

## [0.1.1] - 2026-12-17

### Fixed

- RocksDB's info log no longer grows without bound. It only rotated on
  restart, and with statistics on it gained a stats dump every 10 minutes;
  in production `LOG` and `LOG.old.*` reached 213 MiB of a 352 MiB volume
  holding 18 MiB of data. The store now rolls the log at 10 MiB, keeps 3 old
  ones (about 40 MiB at most) and dumps statistics hourly. Existing oversized
  `LOG.old.*` files are only removed after 3 newer rolls; delete them by hand
  after upgrading.
- CI and release builds on GitHub's runners compile again: their newer GCC
  no longer pulls in `<cstdint>`, which the bundled RocksDB 8.10 needs, so
  the workflows pass `CXXFLAGS=-include cstdint`. The Docker image was not
  affected (it builds on `rust:1.88-slim`).

## [0.1.0] - 2026-08-27

### Added

- `GET /keys/:prefix` endpoint for prefix-scoped key listing. The prefix is a
  byte prefix rather than a path segment, so `proj_xyz` also matches
  `proj_xyzzy`; include the trailing separator to scope exactly. Prefixes
  containing `/` must be URL-encoded.

### Changed

- `RocksDBStorage::list_keys` now seeks directly to the requested prefix with
  `IteratorMode::From` and stops at the first non-matching key, instead of
  iterating the entire store and filtering. Prefix-scoped listing cost now
  scales with the number of matching keys rather than total store size. This
  also speeds up Raft log recovery, which reads via `RAFT_LOG_PREFIX`.

### Fixed

- Docker build failed at the `chef` stage: `cargo install cargo-chef` was
  unpinned and resolved transitive dependencies requiring rustc 1.91 against the
  pinned `rust:1.88-slim` base image. Now installed with `--locked`.

### Notes

- The server still defaults to binding `127.0.0.1:8080`, which is unreachable
  through a Docker port mapping or from a sibling Compose service. Set
  `LOCCI_KV_BIND_ADDR=0.0.0.0:8080` in containerized deployments.
