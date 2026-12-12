//! Shared domain contracts. Prices are positive instrument-relative ticks; quantities are whole shares.
//! The legacy matching engine uses one-cent ticks and does not enforce instrument specifications.
mod financial;
pub use financial::{CurrencyCode, CurrencyRegistry, CurrencySpec, FinancialError, InstrumentSpec, Money};
use std::num::NonZeroU64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Price(NonZeroU64);

impl Price {
    pub fn from_ticks(ticks: u64) -> Option<Self> {
        NonZeroU64::new(ticks).map(Self)
    }

    pub fn ticks(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Quantity(NonZeroU64);

impl Quantity {
    pub fn new(shares: u64) -> Option<Self> {
        NonZeroU64::new(shares).map(Self)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstrumentId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParticipantId(pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OrderId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Self::Buy => Self::Sell,
            Self::Sell => Self::Buy,
        }
    }

    pub fn crosses(self, limit: Price, resting: Price) -> bool {
        match self {
            Self::Buy => limit >= resting,
            Self::Sell => limit <= resting,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewOrder {
    pub instrument: InstrumentId,
    pub participant: ParticipantId,
    pub side: Side,
    pub price: Price,
    pub quantity: Quantity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelOrder {
    pub instrument: InstrumentId,
    pub participant: ParticipantId,
    pub order_id: OrderId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Submit(NewOrder),
    Cancel(CancelOrder),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TradeId {
    pub taker: OrderId,
    pub fill_index: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trade {
    pub id: TradeId,
    pub instrument: InstrumentId,
    pub maker_order: OrderId,
    pub taker_order: OrderId,
    pub maker_participant: ParticipantId,
    pub taker_participant: ParticipantId,
    pub taker_side: Side,
    pub price: Price,
    pub quantity: Quantity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    UnknownInstrument,
    OrderNotFound,
    UnauthorizedParticipant,
    OrderIdExhausted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Rejected(RejectReason),
    Accepted { order_id: OrderId },
    Trade(Trade),
    Filled { order_id: OrderId },
    Rested { order_id: OrderId, remaining: Quantity },
    Cancelled { order_id: OrderId, remaining: Quantity },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_zero() {
        assert_eq!(Price::from_ticks(0), None);
        assert_eq!(Quantity::new(0), None);
    }
}
