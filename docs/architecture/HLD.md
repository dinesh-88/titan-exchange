# High-level design v0.1

```mermaid
flowchart TD
    A[FIX / WebSocket / REST] --> S[Command sequencer]
    S --> R[Market and jurisdiction policies]
    R --> P[Pre-trade risk and reservations]
    P --> M[Matching engine and order book]
    M --> L[Accounting and post-trade risk]
    L --> J[Durable commit and journal]
    J --> O[Output gateway]
    O --> E[Private execution reports]
    O --> D[Public market data]
    O --> C[Clearing and authorized reporting]
```

## Boundaries
- Access: protocol normalization, authenticated participant identity, sessions, throttling, backpressure.
- Core: synchronous single writer; rules, reservations, matching and accounting must form one consistent transition. Rules are versioned by jurisdiction, venue and instrument; replay uses the original policy and ordered inputs.
- Output: publish only committed events, isolate private and public streams, recover gaps and prevent slow clients blocking matching.
- Persistence: durable acknowledgement semantics and deterministic replay are future milestones.

## Current implementation
Only common contracts, order book and matching/orchestration for simulated GTC limit orders. Risk, policy enforcement, accounting, durability and external gateways are NOT implemented. Do not expose this starter to real funds or untrusted clients.

## Next milestones
Sequenced command/event envelopes, risk-aware reservations and accounting, cancellation/replacement, protected market/IOC/FOK orders, property/differential tests, versioned market rules, recovery, then network gateways.
