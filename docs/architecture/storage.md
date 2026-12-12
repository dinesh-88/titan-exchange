# Storage architecture v0.1

## Authority and data flow
The matching engine remains in-memory. DurableEngine owns the command journal and engine. Every submitted command, including business rejections, receives an ordered journal sequence. It is encoded, written and fsynced before the engine applies it. A successful response contains the command sequence and deterministic events. A write/sync failure poisons the wrapper; stop, inspect and recover. A crash after sync but before acknowledgement may leave a committed command; exactly-once client retries require future idempotency keys.

The journal is the source of truth; PostgreSQL is a rebuildable query projection, not a second authority. No SQL calls in the matcher. The future projector receives command plus committed events (or decodes the journal on replay); it must write command, event and derived rows plus checkpoint atomically, in sequence, keyed by stream UUID and command/event identity. Replay visitor currently exposes events and sequence only; command payload access and projector integration are future work. Rejected orders may contain unknown instrument/participant identifiers in raw payloads.

## Journal format
Little-endian, magic TITANJ01, u32 instrument count, sorted unique u32 instrument IDs, CRC32 header. Fixed 42-byte records: u64 sequence, u8 tag, u32 instrument, u64 participant, u8 side, u64 price or cancel order ID, u64 quantity, u32 CRC32. CRC32 detects accidental corruption, not tampering. Version 1 binds encoding and matching semantics; incompatible engine changes require explicit migration/version dispatch.

Recovery replays from the beginning with the exact instrument set and matching semantics; visitor output must be idempotent. Local Linux filesystem and cooperative exclusive file locking only. Never replace, move or delete an open journal. Directory entry sync and per-command sync target local durability; storage device and filesystem assumptions apply. A short tail, invalid checksum, version/config mismatch or sequence gap fails closed. Preserve a copy for investigation; no automatic truncation. No snapshot, backup/restore, journal rotation, HA or group commit yet. Do not treat this as production recovery.

## PostgreSQL
Development-only Docker Compose with PostgreSQL 17, persistent named volume, localhost bind and intentionally non-production credentials. Initial migration defines stream, instruments, participants, command/event logs, orders, trades and projection checkpoints. The orders schema is for GTC submit/cancel only; replace requires schema evolution. Use integer ticks and exact numeric domains for Rust unsigned ranges; JSON payloads must preserve integer precision. The schema alone does not populate tables. Balances, reservations, immutable double-entry ledger and risk schema will be designed with the risk engine to avoid inconsistent duplicate authority.

Start:
    docker compose up -d --wait
    docker compose exec -T db psql -U titan -d titan < storage/tests/smoke.sql

Init scripts run only on a fresh volume; future migrations need an explicit versioned migration runner. Do not delete the volume to apply changes unless data is disposable.

## Native development setup

Run `./scripts/setup-native.sh` as a normal Ubuntu/Debian user. PostgreSQL binaries are selected from installed versions (14+); existing clusters require the same major version. Use `PG_BIN` to override selection. The private cluster is initialized in `.titan-native/pgdata` with a Unix socket at `.titan-native/socket`, port 55432, no TCP listener, and peer authentication as the local OS user. Data is retained across stop/start and setup runs. Use `TITAN_NATIVE_DIR` for a dedicated private directory on a local filesystem, particularly if socket paths are too long. Do not move an initialized cluster: its socket path is stored in its configuration.

The native migration runner applies lexically sorted SQL files with outer BEGIN/COMMIT lines. Each migration and SHA-256 ledger entry in titan_meta.schema_migrations commit in one transaction under a transaction-scoped advisory lock. Applied migrations are immutable; edit by adding a new numbered migration. Native and Docker clusters are separate; Docker's fresh-volume init path still uses the original SQL files directly. The smoke tests roll back. Never point the native runner at a production database.

## Next
1. Add command envelope idempotency and event metadata.
2. Implement PostgreSQL projector with transactional checkpoint and retry/replay tests.
3. Integrate risk/accounting with deterministic command application.
4. Implement snapshots, recovery tooling and durability benchmarks.

## V2 envelope journal

The separate `EnvelopeEngine` supports recorded request/account/time metadata, per-stream event sequences and restart-safe request deduplication. See [domain contracts](domain-contracts.md) for encoding, compatibility and limitations. The V1 `DurableEngine` remains available.
