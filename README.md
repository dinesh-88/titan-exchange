# Titan Exchange

A research-grade electronic stock exchange written in Rust. Initial focus: deterministic price-time matching and limit order books. No real-money trading.

The target architecture separates access gateways (FIX, WebSocket, REST), a synchronous core (market rules, risk, matching, accounting), and output gateways (execution reports and market data).
