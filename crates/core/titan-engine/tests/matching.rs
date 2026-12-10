use titan_engine::ExchangeEngine;
use titan_types::*;

fn submit(instrument: u32, participant: u64, side: Side, price: u64, quantity: u64) -> Command {
    Command::Submit(NewOrder {
        instrument: InstrumentId(instrument),
        participant: ParticipantId(participant),
        side,
        price: Price::from_ticks(price).unwrap(),
        quantity: Quantity::new(quantity).unwrap(),
    })
}

fn trades(events: &[Event]) -> Vec<Trade> {
    events.iter().filter_map(|e| match e {
        Event::Trade(t) => Some(*t),
        _ => None,
    }).collect()
}

#[test]
fn best_price_and_fifo() {
    let mut e = ExchangeEngine::new([InstrumentId(1)]);
    e.process(submit(1, 1, Side::Sell, 101, 10));
    e.process(submit(1, 2, Side::Sell, 100, 10));
    e.process(submit(1, 3, Side::Sell, 100, 10));
    let fills = trades(&e.process(submit(1, 4, Side::Buy, 102, 25)));
    assert_eq!(fills.iter().map(|t| t.maker_order.0).collect::<Vec<_>>(), vec![2, 3, 1]);
    assert_eq!(fills.iter().map(|t| t.quantity.get()).collect::<Vec<_>>(), vec![10, 10, 5]);
    assert_eq!(fills.iter().map(|t| t.price.ticks()).collect::<Vec<_>>(), vec![100, 100, 101]);
    let book = e.book(InstrumentId(1)).unwrap();
    assert_eq!(book.get(OrderId(1)).unwrap().remaining.get(), 5);
    assert!(book.validate_invariants().is_ok());
}

#[test]
fn sell_matches_highest_bid_and_rests_residual() {
    let mut e = ExchangeEngine::new([InstrumentId(1)]);
    e.process(submit(1, 1, Side::Buy, 99, 10));
    e.process(submit(1, 2, Side::Buy, 100, 10));
    let fills = trades(&e.process(submit(1, 3, Side::Sell, 99, 25)));
    assert_eq!(fills.iter().map(|t| t.price.ticks()).collect::<Vec<_>>(), vec![100, 99]);
    let book = e.book(InstrumentId(1)).unwrap();
    assert_eq!(book.get(OrderId(3)).unwrap().remaining.get(), 5);
    assert_eq!(book.best_price(Side::Buy), None);
    assert!(book.validate_invariants().is_ok());
}

#[test]
fn cancellation_checks_owner() {
    let mut e = ExchangeEngine::new([InstrumentId(1)]);
    e.process(submit(1, 7, Side::Buy, 100, 10));
    let cancel = |participant| Command::Cancel(CancelOrder {
        instrument: InstrumentId(1), participant: ParticipantId(participant), order_id: OrderId(1),
    });
    assert_eq!(e.process(cancel(8)), vec![Event::Rejected(RejectReason::UnauthorizedParticipant)]);
    assert!(e.book(InstrumentId(1)).unwrap().get(OrderId(1)).is_some());
    assert!(matches!(e.process(cancel(7)).as_slice(), [Event::Cancelled { .. }]));
    assert_eq!(e.process(cancel(7)), vec![Event::Rejected(RejectReason::OrderNotFound)]);
    assert!(e.book(InstrumentId(1)).unwrap().validate_invariants().is_ok());
}

#[test]
fn instruments_are_isolated() {
    let mut e = ExchangeEngine::new([InstrumentId(1), InstrumentId(2)]);
    e.process(submit(1, 1, Side::Sell, 100, 10));
    assert!(trades(&e.process(submit(2, 2, Side::Buy, 100, 10))).is_empty());
    assert_eq!(e.process(submit(3, 2, Side::Buy, 100, 10)), vec![Event::Rejected(RejectReason::UnknownInstrument)]);
}

#[test]
fn deterministic_replay() {
    let commands = [submit(1, 1, Side::Sell, 100, 10), submit(1, 2, Side::Buy, 101, 5)];
    let mut a = ExchangeEngine::new([InstrumentId(1)]);
    let mut b = ExchangeEngine::new([InstrumentId(1)]);
    for command in commands {
        assert_eq!(a.process(command), b.process(command));
    }
    assert_eq!(a.book(InstrumentId(1)).unwrap().orders(Side::Sell), b.book(InstrumentId(1)).unwrap().orders(Side::Sell));
}

#[test]
fn noncrossing_orders_do_not_execute() {
    let mut e = ExchangeEngine::new([InstrumentId(1)]);
    e.process(submit(1, 1, Side::Sell, 101, 10));
    assert!(trades(&e.process(submit(1, 2, Side::Buy, 100, 10))).is_empty());
    assert!(e.book(InstrumentId(1)).unwrap().validate_invariants().is_ok());
}
