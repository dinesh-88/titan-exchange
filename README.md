# Titan Exchange

Research-grade electronic stock exchange in Rust. No real-money trading.

## First increment
GTC limit orders, price-time matching, partial fills, cancellation and instrument isolation. No financial risk enforcement yet.

```sh
cargo test --workspace --all-targets
cargo run -p titan-engine --example demo
```

See [architecture](docs/architecture/HLD.md) and [market rules](docs/market-rules.md).

## License

Licensed under the [MIT License](LICENSE).
