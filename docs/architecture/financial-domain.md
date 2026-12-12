# Financial domain foundation (F02-A/B)

## What and why
Shared exact monetary arithmetic and instrument metadata for future risk,
accounting, and configurable T+N settlement. All financial consumers must use
the same notional calculation; no floating point or implicit FX/rounding.

## Contracts
- CurrencyCode validates three uppercase ASCII letters, not ISO membership.
- CurrencySpec defines precision (0–38) and an enabled flag. CurrencyRegistry
  rejects duplicate definitions. Configuration loading, versioning, and enforcing
  enabled currencies at order entry are not part of this increment.
- Money stores signed i128 minor units and a currency code. Add/subtract require
  identical currency; negate/multiply are checked. Negative values are allowed
  for ledger entries, not necessarily spendable balances. A code must have
  consistent precision across all consumers; a future versioned configuration
  must not reinterpret existing minor units.
- Decimal parsing accepts plain digits with optional leading minus and decimal
  fraction; excess precision is rejected, never rounded. Formatting is exact.
- Price remains positive u64 ticks. Quantity remains positive u64 whole shares,
  NOT lots, preserving existing matching and journal semantics. Lot size is a
  divisibility constraint. Convert external lot counts explicitly.
- InstrumentSpec validates positive tick/lot sizes and provides checked price
  conversion and notional = ticks * minor units per tick * shares. Example:
  3010 ticks * 5 EUR cents * 100 shares = 1,505,000 cents (EUR 15,050.00).
- Errors are explicit. Fee/tax rounding and FX conversions are deferred.

## Compatibility and rollout
No new dependencies, SQL migrations, or changes to commands, events, or the
TITANJ01 codec. The current matcher still assumes its documented legacy
one-cent tick/whole-share convention and does NOT enforce InstrumentSpec or
currency policies. Do not enable new market configurations until instrument
definitions are durably versioned and enforced before order acceptance.
The future journal must persist the applicable configuration, not infer it from
live configuration on replay. Existing journals retain their original semantics.

## Next
Account identities, settled/unsettled balances, order and settlement reservations,
business calendars and T+N policy, command/event envelopes, journal compatibility,
and financial risk/accounting integration. No actual settlement or risk enforcement
is introduced by these value types.

## Verification
`cargo test -p titan-types` exercises currency validation, precision, exact
decimal round trips, signed boundaries, checked arithmetic, tick/lot alignment,
and notional overflow. Run the existing full workspace and database CI as a
regression gate.
