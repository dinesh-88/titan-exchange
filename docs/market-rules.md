# Initial simulated market rules

- One-cent price ticks, positive whole-share quantities.
- GTC limit orders only; continuous matching.
- Best opposite price first, then FIFO by exchange-assigned order ID.
- Trade at resting order price. Partial fills retain maker priority.
- Unfilled incoming quantity rests at its limit.
- Cancel only active orders owned by the requesting participant.
- Instruments are isolated; unknown instruments are rejected.
- Self-trading is allowed for now. No financial limits, fees, short-sale controls or actual jurisdictional compliance.
- IDs are unique only within a running engine instance. No persistence or idempotency yet.
