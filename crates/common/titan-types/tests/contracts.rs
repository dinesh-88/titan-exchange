use std::num::NonZeroU64;
use titan_types::*;

fn money(n: i128) -> Money { Money::from_minor_units(n, "EUR".parse().unwrap()) }
fn seq(n: u64) -> NonZeroU64 { NonZeroU64::new(n).unwrap() }
fn command() -> CommandEnvelope {
    CommandEnvelope {
        stream: StreamId(u128::MAX),
        sequence: CommandSequence(seq(u64::MAX)),
        timestamp: ExchangeTimestamp(i64::MIN),
        trade_date: TradingDate::from_ymd_opt(2026, 12, 12).unwrap(),
        request: AuthenticatedRequest {
            request_id: RequestId(u128::MAX),
            participant: ParticipantId(u64::MAX),
            account: AccountId(u64::MAX),
            command: Command::Submit(NewOrder { instrument: InstrumentId(1), participant: ParticipantId(u64::MAX), side: Side::Buy, price: Price::from_ticks(u64::MAX).unwrap(), quantity: Quantity::new(u64::MAX).unwrap() }),
        },
    }
}

#[test]
fn cash_is_not_double_deducted_and_receivables_are_not_spendable() {
    let b = CashBalance::new(money(20000), money(3000), money(15000), money(60000)).unwrap();
    assert_eq!(b.available(), money(2000));
    assert_eq!(b.unsettled_payable(), money(15000));
    assert_eq!(b.unsettled_receivable(), money(60000));
    assert_eq!(CashBalance::new(money(1), money(1), money(1), money(0)), Err(BalanceError::OverReserved));
    assert_eq!(CashBalance::new(money(1), money(-1), money(0), money(0)), Err(BalanceError::NegativeAmount));
    assert_eq!(CashBalance::new(money(i128::MAX), money(i128::MAX), money(1), money(0)), Err(BalanceError::Overflow));
    assert_eq!(CashBalance::new(money(1), money(0), money(0), Money::from_minor_units(0, "USD".parse().unwrap())), Err(BalanceError::CurrencyMismatch));
}

#[test]
fn inventory_invariants() {
    let id = InstrumentId(1);
    let b = SecuritiesPosition::new(id, 200, 10, 100, 40).unwrap();
    assert_eq!(b.available(), 90);
    assert_eq!(b.unsettled_payable(), 100);
    assert_eq!(SecuritiesPosition::new(id, 0, 0, 0, 0).unwrap().available(), 0);
    assert_eq!(SecuritiesPosition::new(id, 10, 5, 6, 0), Err(BalanceError::OverReserved));
    assert_eq!(SecuritiesPosition::new(id, u64::MAX, u64::MAX, 1, 0), Err(BalanceError::Overflow));
}

#[test]
fn event_correlation_and_sequence_boundaries() {
    let c = command();
    let events = vec![Event::Accepted { order_id: OrderId(1) }, Event::Filled { order_id: OrderId(1) }];
    let batch = c.event_batch(EventSequence(seq(42)), events.clone()).unwrap();
    assert_eq!(batch[0].event_index, 0);
    assert_eq!(batch[1].event_index, 1);
    assert_eq!(batch[1].sequence, EventSequence(seq(43)));
    assert_eq!(batch[1].command_sequence, c.sequence);
    assert_eq!(batch[1].request_id, c.request.request_id);
    assert_eq!(batch[1].timestamp, c.timestamp);
    assert_eq!(c.event_batch(EventSequence(seq(u64::MAX)), events), Err(EnvelopeError::SequenceOverflow));
    assert_eq!(c.event_batch(EventSequence(seq(1)), vec![]), Err(EnvelopeError::EmptyBatch));
}

#[test]
fn rejects_identity_mismatch() {
    let mut c = command();
    c.request.participant = ParticipantId(2);
    assert_eq!(c.validate(), Err(EnvelopeError::ParticipantMismatch));
    c = command();
    c.stream = StreamId(0);
    assert_eq!(c.validate(), Err(EnvelopeError::ZeroIdentity));
}

#[test]
fn exact_json_round_trip_and_invalid_payloads() {
    let c = command();
    let bytes = wire::encode_command(c).unwrap();
    assert_eq!(wire::decode_command(&bytes).unwrap(), c);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("\"18446744073709551615\""));
    assert!(text.contains("\"340282366920938463463374607431768211455\""));
    assert!(matches!(wire::decode_command(text.replace("\"schema_version\":1", "\"schema_version\":2").as_bytes()), Err(wire::WireError::UnsupportedVersion(2))));
    assert!(wire::decode_command(text.replace("\"price\":\"18446744073709551615\"", "\"price\":\"0\"").as_bytes()).is_err());
    assert!(wire::decode_command(text.replace("\"price\":\"18446744073709551615\"", "\"price\":18446744073709551615").as_bytes()).is_err());
    assert!(wire::decode_command(text.replace("\"price\":\"18446744073709551615\"", "\"price\":\"01\"").as_bytes()).is_err());
    assert!(wire::decode_command(b"{").is_err());
    assert!(matches!(wire::decode_command(&vec![0; wire::MAX_MESSAGE_BYTES+1]), Err(wire::WireError::TooLarge)));
    let event = c.event_batch(EventSequence(seq(1)), vec![Event::Filled { order_id: OrderId(u64::MAX) }]).unwrap()[0];
    assert_eq!(wire::decode_event(&wire::encode_event(event).unwrap()).unwrap(), event);
}

#[test]
fn utc_timestamp_boundary_roundtrip() {
    for value in [i64::MIN, 0, i64::MAX] {
        let t = ExchangeTimestamp(value);
        assert_eq!(ExchangeTimestamp::from_utc(t.to_utc()), Some(t));
    }
}

#[test]
fn money_wire_preserves_signed_i128_and_validates_currency() {
    let m = money(i128::MIN);
    let json = serde_json::to_string(&m).unwrap();
    assert!(json.contains("\"-170141183460469231731687303715884105728\""));
    assert_eq!(serde_json::from_str::<Money>(&json).unwrap(), m);
    assert!(serde_json::from_str::<Money>(&json.replace("EUR", "eur")).is_err());
    assert!(serde_json::from_str::<Money>(r#"{"minor_units":1,"currency":"EUR"}"#).is_err());
}
