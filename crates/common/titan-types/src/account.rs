//! Financial contracts only: accounting owns state and risk authorizes mutations.
use crate::{CurrencyCode, InstrumentId, Money, ParticipantId};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AccountId(#[serde(with = "crate::wire::decimal")] pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VenueId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JurisdictionId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountStatus { Active, Suspended, Closed }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountType { Cash, Margin, MarketMaker, Clearing }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub participant: ParticipantId,
    pub account_type: AccountType,
    pub status: AccountStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceError { CurrencyMismatch, NegativeAmount, OverReserved, Overflow }
impl fmt::Display for BalanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") }
}
impl std::error::Error for BalanceError {}

/// Fully funded cash balance. A settlement reservation is also the payable;
/// it is not subtracted twice. Receivables are never spendable in this model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CashBalance {
    settled: Money,
    orders: Money,
    settlement: Money,
    receivable: Money,
}
impl CashBalance {
    pub fn new(settled: Money, orders: Money, settlement: Money, receivable: Money) -> Result<Self, BalanceError> {
        for amount in [settled, orders, settlement, receivable] {
            if amount.currency() != settled.currency() { return Err(BalanceError::CurrencyMismatch); }
            if amount.minor_units() < 0 { return Err(BalanceError::NegativeAmount); }
        }
        let locked = orders.minor_units().checked_add(settlement.minor_units()).ok_or(BalanceError::Overflow)?;
        if locked > settled.minor_units() { return Err(BalanceError::OverReserved); }
        Ok(Self { settled, orders, settlement, receivable })
    }
    pub fn currency(self) -> CurrencyCode { self.settled.currency() }
    pub fn settled(self) -> Money { self.settled }
    pub fn reserved_for_orders(self) -> Money { self.orders }
    pub fn reserved_for_settlement(self) -> Money { self.settlement }
    pub fn unsettled_payable(self) -> Money { self.settlement }
    pub fn unsettled_receivable(self) -> Money { self.receivable }
    pub fn available(self) -> Money {
        Money::from_minor_units(self.settled.minor_units() - self.orders.minor_units() - self.settlement.minor_units(), self.currency())
    }
}

/// Whole-share quantities; zero is valid for balances, unlike order Quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecuritiesPosition {
    instrument: InstrumentId,
    settled: u64,
    orders: u64,
    settlement: u64,
    receivable: u64,
}
impl SecuritiesPosition {
    pub fn new(instrument: InstrumentId, settled: u64, orders: u64, settlement: u64, receivable: u64) -> Result<Self, BalanceError> {
        let locked = orders.checked_add(settlement).ok_or(BalanceError::Overflow)?;
        if locked > settled { return Err(BalanceError::OverReserved); }
        Ok(Self { instrument, settled, orders, settlement, receivable })
    }
    pub fn instrument(self) -> InstrumentId { self.instrument }
    pub fn settled(self) -> u64 { self.settled }
    pub fn reserved_for_orders(self) -> u64 { self.orders }
    pub fn reserved_for_settlement(self) -> u64 { self.settlement }
    pub fn unsettled_payable(self) -> u64 { self.settlement }
    pub fn unsettled_receivable(self) -> u64 { self.receivable }
    pub fn available(self) -> u64 { self.settled - self.orders - self.settlement }
}
