//! Exact financial primitives. No floating-point arithmetic or implicit FX.
use crate::{InstrumentId, Price, Quantity};
use std::collections::{BTreeMap, btree_map::Entry};
use std::fmt;
use std::num::NonZeroU64;
use std::str::FromStr;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinancialError {
    InvalidCurrencyCode,
    InvalidPrecision,
    DuplicateCurrency,
    CurrencyMismatch,
    InvalidDecimal,
    ExcessPrecision,
    Overflow,
    InvalidTickSize,
    InvalidLotSize,
    OffTickPrice,
    OffLotQuantity,
    InvalidPrice,
}

impl fmt::Display for FinancialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidCurrencyCode => "currency code must be three uppercase ASCII letters",
            Self::InvalidPrecision => "currency precision must be between 0 and 38",
            Self::DuplicateCurrency => "currency is already registered",
            Self::CurrencyMismatch => "currency mismatch",
            Self::InvalidDecimal => "invalid decimal amount",
            Self::ExcessPrecision => "amount exceeds currency precision",
            Self::Overflow => "financial arithmetic overflow",
            Self::InvalidTickSize => "tick size must be positive",
            Self::InvalidLotSize => "lot size must be positive",
            Self::OffTickPrice => "price is not aligned to tick size",
            Self::OffLotQuantity => "quantity is not aligned to lot size",
            Self::InvalidPrice => "price must be positive",
        })
    }
}
impl std::error::Error for FinancialError {}

/// Syntactic currency identifier, not proof of ISO 4217 registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CurrencyCode([u8; 3]);

impl CurrencyCode {
    pub fn new(code: [u8; 3]) -> Result<Self, FinancialError> {
        if code.iter().all(u8::is_ascii_uppercase) {
            Ok(Self(code))
        } else {
            Err(FinancialError::InvalidCurrencyCode)
        }
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("validated ASCII currency code")
    }
}

impl FromStr for CurrencyCode {
    type Err = FinancialError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s.as_bytes().try_into().map_err(|_| FinancialError::InvalidCurrencyCode)?)
    }
}

impl Serialize for CurrencyCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for CurrencyCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Precision is fixed for the lifetime of a currency definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrencySpec {
    code: CurrencyCode,
    decimal_places: u8,
    enabled: bool,
}

impl CurrencySpec {
    pub fn new(code: CurrencyCode, decimal_places: u8, enabled: bool) -> Result<Self, FinancialError> {
        if decimal_places > 38 {
            return Err(FinancialError::InvalidPrecision);
        }
        Ok(Self { code, decimal_places, enabled })
    }

    pub fn code(self) -> CurrencyCode { self.code }
    pub fn decimal_places(self) -> u8 { self.decimal_places }
    pub fn enabled(self) -> bool { self.enabled }
    pub fn minor_units_per_major(self) -> i128 { 10_i128.pow(u32::from(self.decimal_places)) }
}

/// In-memory definitions; configuration loading and version activation are future work.
/// Duplicate codes are rejected rather than silently changing monetary precision.
#[derive(Debug, Default)]
pub struct CurrencyRegistry {
    specs: BTreeMap<CurrencyCode, CurrencySpec>,
}

impl CurrencyRegistry {
    pub fn register(&mut self, spec: CurrencySpec) -> Result<(), FinancialError> {
        match self.specs.entry(spec.code()) {
            Entry::Vacant(entry) => { entry.insert(spec); Ok(()) }
            Entry::Occupied(_) => Err(FinancialError::DuplicateCurrency),
        }
    }

    pub fn get(&self, code: CurrencyCode) -> Option<&CurrencySpec> {
        self.specs.get(&code)
    }
}

/// Signed integer minor units, with explicit currency identity.
/// Negative values are permitted for ledger entries; risk enforces balance rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Money {
    #[serde(with = "crate::wire::decimal")]
    minor_units: i128,
    currency: CurrencyCode,
}

impl Money {
    pub const fn from_minor_units(minor_units: i128, currency: CurrencyCode) -> Self {
        Self { minor_units, currency }
    }

    pub const fn minor_units(self) -> i128 { self.minor_units }
    pub const fn currency(self) -> CurrencyCode { self.currency }

    fn require_currency(self, currency: CurrencyCode) -> Result<(), FinancialError> {
        if self.currency == currency { Ok(()) } else { Err(FinancialError::CurrencyMismatch) }
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, FinancialError> {
        self.require_currency(rhs.currency)?;
        self.minor_units.checked_add(rhs.minor_units)
            .map(|amount| Self::from_minor_units(amount, self.currency))
            .ok_or(FinancialError::Overflow)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, FinancialError> {
        self.require_currency(rhs.currency)?;
        self.minor_units.checked_sub(rhs.minor_units)
            .map(|amount| Self::from_minor_units(amount, self.currency))
            .ok_or(FinancialError::Overflow)
    }

    pub fn checked_neg(self) -> Result<Self, FinancialError> {
        self.minor_units.checked_neg()
            .map(|amount| Self::from_minor_units(amount, self.currency))
            .ok_or(FinancialError::Overflow)
    }

    pub fn checked_mul(self, factor: u64) -> Result<Self, FinancialError> {
        self.minor_units.checked_mul(i128::from(factor))
            .map(|amount| Self::from_minor_units(amount, self.currency))
            .ok_or(FinancialError::Overflow)
    }

    /// Parse a plain decimal with optional minus and at most the configured
    /// fractional digits. No whitespace, grouping, exponents or implicit rounding.
    pub fn parse_decimal(input: &str, spec: CurrencySpec) -> Result<Self, FinancialError> {
        let (negative, unsigned) = match input.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, input),
        };
        let (whole, fractional) = match unsigned.split_once('.') {
            Some((_, "")) => return Err(FinancialError::InvalidDecimal),
            Some((whole, fractional)) => (whole, fractional),
            None => (unsigned, ""),
        };
        if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit())
            || !fractional.bytes().all(|b| b.is_ascii_digit()) {
            return Err(FinancialError::InvalidDecimal);
        }
        let precision = usize::from(spec.decimal_places());
        if fractional.len() > precision {
            return Err(FinancialError::ExcessPrecision);
        }
        let mut amount = 0_i128;
        // Accumulate negative values directly so i128::MIN also round-trips.
        for digit in whole.bytes().chain(fractional.bytes())
            .chain(std::iter::repeat_n(b'0', precision - fractional.len())) {
            let digit = i128::from(digit - b'0');
            amount = amount.checked_mul(10)
                .and_then(|v| if negative { v.checked_sub(digit) } else { v.checked_add(digit) })
                .ok_or(FinancialError::Overflow)?;
        }
        Ok(Self::from_minor_units(amount, spec.code()))
    }

    /// Exact, locale-independent decimal output, including trailing zeros.
    pub fn format_decimal(self, spec: CurrencySpec) -> Result<String, FinancialError> {
        self.require_currency(spec.code())?;
        let magnitude = self.minor_units.unsigned_abs();
        let scale = spec.minor_units_per_major() as u128;
        let sign = if self.minor_units < 0 { "-" } else { "" };
        let whole = magnitude / scale;
        if spec.decimal_places() == 0 {
            Ok(format!("{sign}{whole}"))
        } else {
            let fractional = magnitude % scale;
            let width = usize::from(spec.decimal_places());
            Ok(format!("{sign}{whole}.{fractional:0width$}"))
        }
    }
}

/// Price is a count of ticks; Quantity is always a count of whole securities,
/// not lots. The lot size constrains admissible order quantities.
/// This specification is not yet attached to the legacy matching engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstrumentSpec {
    id: InstrumentId,
    currency: CurrencyCode,
    tick_size_minor: NonZeroU64,
    lot_size: NonZeroU64,
}

impl InstrumentSpec {
    pub fn new(id: InstrumentId, currency: CurrencyCode, tick_size_minor: u64, lot_size: u64)
        -> Result<Self, FinancialError> {
        Ok(Self {
            id,
            currency,
            tick_size_minor: NonZeroU64::new(tick_size_minor).ok_or(FinancialError::InvalidTickSize)?,
            lot_size: NonZeroU64::new(lot_size).ok_or(FinancialError::InvalidLotSize)?,
        })
    }

    pub fn id(self) -> InstrumentId { self.id }
    pub fn currency(self) -> CurrencyCode { self.currency }
    pub fn tick_size_minor(self) -> u64 { self.tick_size_minor.get() }
    pub fn lot_size(self) -> u64 { self.lot_size.get() }

    pub fn validate_quantity(self, quantity: Quantity) -> Result<(), FinancialError> {
        if quantity.get().is_multiple_of(self.lot_size()) {
            Ok(())
        } else {
            Err(FinancialError::OffLotQuantity)
        }
    }

    /// Convert a positive per-security money price to an exact number of ticks.
    pub fn price_from_money(self, price: Money) -> Result<Price, FinancialError> {
        price.require_currency(self.currency)?;
        let amount = price.minor_units();
        if amount <= 0 { return Err(FinancialError::InvalidPrice); }
        let tick = i128::from(self.tick_size_minor());
        if amount % tick != 0 { return Err(FinancialError::OffTickPrice); }
        let ticks = u64::try_from(amount / tick).map_err(|_| FinancialError::Overflow)?;
        Price::from_ticks(ticks).ok_or(FinancialError::InvalidPrice)
    }

    pub fn price_per_security(self, price: Price) -> Result<Money, FinancialError> {
        Money::from_minor_units(i128::from(price.ticks()), self.currency)
            .checked_mul(self.tick_size_minor())
    }

    /// Convert lots at an external boundary; internal quantities remain shares.
    pub fn quantity_from_lots(self, lots: NonZeroU64) -> Result<Quantity, FinancialError> {
        let shares = lots.get().checked_mul(self.lot_size()).ok_or(FinancialError::Overflow)?;
        Quantity::new(shares).ok_or(FinancialError::Overflow)
    }

    /// Exact trade/order notional, with lot-size and overflow validation.
    pub fn notional(self, price: Price, quantity: Quantity) -> Result<Money, FinancialError> {
        self.validate_quantity(quantity)?;
        self.price_per_security(price)?.checked_mul(quantity.get())
    }
}
