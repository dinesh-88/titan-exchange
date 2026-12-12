# Titan Exchange

Research-grade electronic stock exchange in Rust. No real-money trading.

## First increment
GTC limit orders, price-time matching, partial fills, cancellation and instrument isolation. No financial risk enforcement yet.

```sh
cargo test --workspace --all-targets
cargo run -p titan-engine --example demo
```

## Financial domain foundation

`titan-types` provides exact signed minor-unit money, validated currency specifications, and checked instrument tick/lot notional arithmetic. The existing matcher and journal retain their legacy semantics; risk enforcement and configurable settlement are not yet integrated. See [financial domain design](docs/architecture/financial-domain.md).

## Account, calendar and envelope contracts

The account/balance contracts and `titan-calendar` business-day engine model fully funded assets and configurable jurisdiction T+N settlement. `EnvelopeEngine` provides a separate V2 durable journal with recorded timestamps, event sequences and restart-safe request deduplication. V1 journals still use `DurableEngine`; no automatic migration or financial enforcement is provided. See [domain contracts](docs/architecture/domain-contracts.md).

## Storage foundation
Rust 1.89+; Linux local filesystem. DurableEngine provides a synced command journal and deterministic recovery. PostgreSQL 17 is a development query store, not the matching authority. Its schema is ready for the future projector; no automatic database population yet.

```sh
docker compose up -d --wait
docker compose exec -T db psql -U titan -d titan < storage/tests/smoke.sql
cargo test -p titan-storage
```

### Native setup (without Docker)

On Ubuntu/Debian Linux, run as your normal user:

```sh
./scripts/setup-native.sh
./scripts/setup-native.sh psql
./scripts/setup-native.sh stop
```

The script installs missing OS dependencies using sudo and prepares stable Rust with rustup. It uses PostgreSQL 14+ from your distribution (17 if installed and selected), creates an isolated user-owned cluster under `.titan-native/`, starts it with peer authentication over a private Unix socket, applies tracked migrations, builds the workspace and runs Rust/SQL checks. It is safe to rerun without dropping data. Docker remains optional; the native cluster has no TCP listener. For a shorter or external state directory set `TITAN_NATIVE_DIR`; to choose installed PostgreSQL binaries set `PG_BIN`.

```sh
./scripts/setup-native.sh start
./scripts/setup-native.sh status
./scripts/setup-native.sh test
cargo run -p titan-engine --example demo
```

This starts the database and builds/tests the current libraries. There is no exchange network server or PostgreSQL projector yet. The local database role is your OS username, not the Docker role. OS package installation may also create a distribution-managed PostgreSQL service; the script never uses or stops it.

See [architecture](docs/architecture/HLD.md), [storage design](docs/architecture/storage.md) and [market rules](docs/market-rules.md).

## License

Licensed under the [MIT License](LICENSE).
