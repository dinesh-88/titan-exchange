//! Synchronous, in-memory matching core. No financial risk enforcement yet.
use std::collections::BTreeMap;
use titan_orderbook::{BookError, OrderBook, RestingOrder};
use titan_types::{CancelOrder, Command, Event, InstrumentId, NewOrder, OrderId, Quantity, RejectReason, Trade, TradeId};

#[derive(Debug)]
pub struct ExchangeEngine {
    books: BTreeMap<InstrumentId, OrderBook>,
    next_order_id: u64,
}

impl ExchangeEngine {
    pub fn new(instruments: impl IntoIterator<Item = InstrumentId>) -> Self {
        Self {
            books: instruments.into_iter().map(|id| (id, OrderBook::default())).collect(),
            next_order_id: 1,
        }
    }

    pub fn book(&self, instrument: InstrumentId) -> Option<&OrderBook> {
        self.books.get(&instrument)
    }

    pub fn process(&mut self, command: Command) -> Vec<Event> {
        match command {
            Command::Submit(order) => self.submit(order),
            Command::Cancel(order) => self.cancel(order),
        }
    }

    fn submit(&mut self, order: NewOrder) -> Vec<Event> {
        let Some(book) = self.books.get_mut(&order.instrument) else {
            return vec![Event::Rejected(RejectReason::UnknownInstrument)];
        };
        let Some(next) = self.next_order_id.checked_add(1) else {
            return vec![Event::Rejected(RejectReason::OrderIdExhausted)];
        };
        let order_id = OrderId(self.next_order_id);
        self.next_order_id = next;
        // Future boundary: validate rules and reserve cash/inventory before matching.
        let mut events = vec![Event::Accepted { order_id }];
        let mut remaining = order.quantity.get();
        let mut fill_index = 0;
        while let Some(wanted) = Quantity::new(remaining) {
            let Some(fill) = book.match_one(order.side, order.price, wanted) else {
                break;
            };
            fill_index += 1;
            remaining -= fill.quantity.get();
            events.push(Event::Trade(Trade {
                id: TradeId { taker: order_id, fill_index },
                instrument: order.instrument,
                maker_order: fill.maker.id,
                taker_order: order_id,
                maker_participant: fill.maker.participant,
                taker_participant: order.participant,
                taker_side: order.side,
                price: fill.maker.price,
                quantity: fill.quantity,
            }));
            if fill.maker_filled {
                events.push(Event::Filled { order_id: fill.maker.id });
            }
        }
        if let Some(quantity) = Quantity::new(remaining) {
            book.insert(RestingOrder { id: order_id, participant: order.participant, side: order.side, price: order.price, remaining: quantity }).expect("unique exchange ID");
            events.push(Event::Rested { order_id, remaining: quantity });
        } else {
            events.push(Event::Filled { order_id });
        }
        // Future boundary: settle fills and reconcile reservations before publication.
        events
    }

    fn cancel(&mut self, command: CancelOrder) -> Vec<Event> {
        let Some(book) = self.books.get_mut(&command.instrument) else {
            return vec![Event::Rejected(RejectReason::UnknownInstrument)];
        };
        match book.cancel(command.order_id, command.participant) {
            Ok(order) => vec![Event::Cancelled { order_id: order.id, remaining: order.remaining }],
            Err(BookError::OrderNotFound) => vec![Event::Rejected(RejectReason::OrderNotFound)],
            Err(BookError::UnauthorizedParticipant) => vec![Event::Rejected(RejectReason::UnauthorizedParticipant)],
            Err(BookError::DuplicateOrder) => unreachable!("cancel cannot insert orders"),
        }
    }
}
