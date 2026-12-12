# F02-C through F02-F: domain contracts and durable envelopes

## Accounts and balances
Account, participant, venue and jurisdiction identities are distinct. CashBalance
and SecuritiesPosition validate currency, nonnegative amounts and sufficient
settled assets for order and settlement locks. Settlement payable equals the
settlement lock, not a second subtraction. Receivables are not spendable.
Accounting must eventually own individual reservation records and atomic updates.
These types do not create accounts, authorize trading or transfer assets.

## Time and settlement calendar
ExchangeTimestamp is signed UTC epoch nanoseconds. Ordering uses sequences, not
wall-clock timestamps. TradingDate is a chrono NaiveDate. BusinessCalendar has
identity/version, explicit coverage, recurring weekend closures, holidays and
exceptional open days. Unknown coverage is an error. Settlement calendars must
represent availability of both cash and securities legs. SettlementPolicy resolves
a u16 T+N cycle using eligible business days after T; T+0 requires an open date
and local time strictly before its cutoff. Local date must equal supplied trade
date in this initial daytime-session model. SettlementTerms retains cycle,
jurisdiction, policy/calendar versions and intended date. Configuration files,
policy activation, venue/instrument overrides, overnight sessions, calendar data
and DvP execution are future work. Timezone data must be versioned before policy
resolution enters replay.

## Envelopes
AuthenticatedRequest carries participant, account, request identity and command.
Participant must match the command. Actual authentication and account ownership
checks remain external. CommandEnvelope records stream, nonzero command sequence,
timestamp and trading date. EventEnvelope adds contiguous per-stream event
sequence, zero-based index and correlation. EnvelopeEngine allocates sequences,
uses the existing ExchangeEngine and returns complete committed batches.
Caller must supply trusted time/date and identity; no direct clock reads.

## Serialization and compatibility
wire command/event encode/decode use a bounded 16 KiB JSON message with
schema_version = 1 and payload. Large integers are canonical decimal strings;
nonzero price, quantity and sequences are validated. Money uses signed decimal
strings and validated currency codes. JSON is not the authoritative journal.
External gateways must filter private events. Schema changes require explicit
version changes.

DurableEngine retains TITANJ01 unchanged. EnvelopeEngine uses TITANJ02: magic,
128-bit stream identity, embedded V1 instrument header and outer CRC32.
Each 82-byte little-endian record contains the 42-byte V1 command record,
16-byte request ID, 8-byte account ID, 8-byte UTC nanoseconds, 4-byte CE day
count and 4-byte CRC32. Participant comes from the embedded command.
V2 replay regenerates events and request history in deterministic order.
A repeated (participant, request ID) within a stream returns the original batch
with duplicate=true; conflicting account/command fails without appending.
Do not republish duplicate responses as new events. Unique requests including
matching rejections are journaled before mutation. The writer fails closed on
I/O errors, corrupt/incomplete records, stream or instrument mismatch and
sequence gaps. Event capacity is checked conservatively before append.

V1 and V2 readers refuse each other's files. V1 journals remain recoverable with
DurableEngine. No automatic migration: old records lack account/request/time/stream
metadata. Use a new V2 stream and preserve V1 data. Explicit migration with verified
metadata is future work. No PostgreSQL migration or projector in this increment.
V2 retains all response batches in memory for deduplication; bounded retention,
snapshots and production replay policies remain future work. The matcher does
not yet enforce account, currency or settlement policies.

## Verification
Tests cover balance invariants, T+N holidays and exceptional open days, cutoff and
version behavior, exact JSON, sequence boundaries, V2 replay and duplicate
detection, truncated records and V1/V2 isolation. Existing matching and SQL
smoke tests are regression gates.
