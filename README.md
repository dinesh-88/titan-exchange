# Titan Exchange

Research-grade electronic stock exchange in Rust. No real-money trading.

## First increment
GTC limit orders, price-time matching, partial fills, cancellation and instrument isolation. No financial risk enforcement yet.

```sh
cargo test --workspace --all-targets
cargo run -p titan-engine --example demo
```

## Storage foundation
Rust 1.89+; Linux local filesystem. DurableEngine provides a synced command journal and deterministic recovery. PostgreSQL 17 is a development query store, not the matching authority. Its schema is ready for the future projector; no automatic database population yet.

```sh
docker compose up -d --wait
docker compose exec -T db psql -U titan -d titan < storage/tests/smoke.sql
cargo test -p titan-storage
```

See [architecture](docs/architecture/HLD.md), [storage design](docs/architecture/storage.md) and [market rules](docs/market-rules.md).
