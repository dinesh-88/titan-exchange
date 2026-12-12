use std::num::NonZeroU64;
use titan_types::{CurrencyCode, CurrencyRegistry, CurrencySpec, FinancialError as E, InstrumentId, InstrumentSpec, Money, Price, Quantity};

fn code(s: &str) -> CurrencyCode { s.parse().unwrap() }
fn spec(s: &str, precision: u8) -> CurrencySpec {
    CurrencySpec::new(code(s), precision, true).unwrap()
}

#[test]
fn currency_codes_are_validated() {
    assert_eq!(code("USD").to_string(), "USD");
    for bad in ["usd", "US", "USDD", "U$D", "éU", " USD", "123"] {
        assert_eq!(bad.parse::<CurrencyCode>(), Err(E::InvalidCurrencyCode));
    }
}

#[test]
fn currency_precision_and_registry() {
    let mut registry = CurrencyRegistry::default();
    let usd = spec("USD", 2);
    registry.register(usd).unwrap();
    assert_eq!(registry.get(code("USD")), Some(&usd));
    assert_eq!(registry.register(spec("USD", 3)), Err(E::DuplicateCurrency));
    assert_eq!(registry.get(code("USD")), Some(&usd));
    assert_eq!(registry.get(code("EUR")), None);
    assert_eq!(CurrencySpec::new(code("USD"), 39, true), Err(E::InvalidPrecision));
    assert_eq!(spec("XTS", 38).minor_units_per_major(), 10_i128.pow(38));
    assert!(!CurrencySpec::new(code("JPY"), 0, false).unwrap().enabled());
}

#[test]
fn decimal_precision_across_currencies() {
    for (currency, precision, input, minor, output) in [
        ("USD", 2, "150.5", 15050, "150.50"),
        ("EUR", 2, "-0.01", -1, "-0.01"),
        ("INR", 2, "1250.75", 125075, "1250.75"),
        ("JPY", 0, "1500", 1500, "1500"),
        ("KWD", 3, "10.250", 10250, "10.250"),
        ("USD", 2, "-0.00", 0, "0.00"),
    ] {
        let s = spec(currency, precision);
        let m = Money::parse_decimal(input, s).unwrap();
        assert_eq!(m.minor_units(), minor);
        assert_eq!(m.currency(), code(currency));
        assert_eq!(m.format_decimal(s).unwrap(), output);
    }
}

#[test]
fn rejects_malformed_and_inexact_amounts() {
    let s = spec("EUR", 2);
    for input in ["", "-", "+1", " 1", "1 ", ".1", "1.", "1e2", "1,000", "1.2.3", "NaN", "--1", "１２"] {
        assert_eq!(Money::parse_decimal(input, s), Err(E::InvalidDecimal), "{input}");
    }
    assert_eq!(Money::parse_decimal("1.001", s), Err(E::ExcessPrecision));
    assert_eq!(Money::parse_decimal("1.0", spec("JPY", 0)), Err(E::ExcessPrecision));
}

#[test]
fn signed_integer_boundaries_round_trip() {
    for precision in [0, 2, 3, 38] {
        let s = spec("XTS", precision);
        for amount in [i128::MIN, i128::MAX, -1, 0, 1] {
            let money = Money::from_minor_units(amount, s.code());
            let text = money.format_decimal(s).unwrap();
            assert_eq!(Money::parse_decimal(&text, s), Ok(money));
        }
    }
    let s = spec("XTS", 0);
    assert_eq!(Money::parse_decimal("170141183460469231731687303715884105728", s), Err(E::Overflow));
    assert_eq!(Money::parse_decimal("-170141183460469231731687303715884105729", s), Err(E::Overflow));
}

#[test]
fn money_arithmetic_and_currency_checks() {
    let eur = code("EUR");
    let a = Money::from_minor_units(100, eur);
    let b = Money::from_minor_units(25, eur);
    let usd = Money::from_minor_units(25, code("USD"));
    assert_eq!(a.checked_add(b).unwrap().minor_units(), 125);
    assert_eq!(a.checked_sub(b).unwrap().minor_units(), 75);
    assert_eq!(b.checked_sub(a).unwrap().minor_units(), -75);
    assert_eq!(b.checked_neg().unwrap().minor_units(), -25);
    assert_eq!(b.checked_mul(4).unwrap(), a);
    assert_eq!(a.checked_add(usd), Err(E::CurrencyMismatch));
    assert_eq!(a.checked_sub(usd), Err(E::CurrencyMismatch));
    assert_eq!(a.format_decimal(spec("USD", 2)), Err(E::CurrencyMismatch));
}

#[test]
fn arithmetic_overflow_is_explicit() {
    let c = code("EUR");
    let max = Money::from_minor_units(i128::MAX, c);
    let min = Money::from_minor_units(i128::MIN, c);
    let one = Money::from_minor_units(1, c);
    assert_eq!(max.checked_add(one), Err(E::Overflow));
    assert_eq!(min.checked_sub(one), Err(E::Overflow));
    assert_eq!(min.checked_neg(), Err(E::Overflow));
    assert_eq!(max.checked_mul(2), Err(E::Overflow));
    assert_eq!(min.checked_sub(min).unwrap().minor_units(), 0);
}

#[test]
fn instrument_notional_uses_shares_not_lots() {
    let eur = code("EUR");
    let instrument = InstrumentSpec::new(InstrumentId(1), eur, 5, 10).unwrap();
    let price = Price::from_ticks(3010).unwrap();
    let shares = instrument.quantity_from_lots(NonZeroU64::new(10).unwrap()).unwrap();
    assert_eq!(shares.get(), 100);
    assert_eq!(instrument.price_per_security(price).unwrap().minor_units(), 15050);
    let notional = instrument.notional(price, shares).unwrap();
    assert_eq!(notional.minor_units(), 1505000);
    assert_eq!(notional.currency(), eur);
    assert_eq!(notional.format_decimal(spec("EUR", 2)).unwrap(), "15050.00");
    assert_eq!(instrument.notional(price, Quantity::new(101).unwrap()), Err(E::OffLotQuantity));
}

#[test]
fn instrument_configuration_and_tick_alignment() {
    let eur = code("EUR");
    let id = InstrumentId(1);
    assert_eq!(InstrumentSpec::new(id, eur, 0, 1), Err(E::InvalidTickSize));
    assert_eq!(InstrumentSpec::new(id, eur, 1, 0), Err(E::InvalidLotSize));
    let instrument = InstrumentSpec::new(id, eur, 5, 1).unwrap();
    assert_eq!(instrument.price_from_money(Money::from_minor_units(15050, eur)), Price::from_ticks(3010).ok_or(E::InvalidPrice));
    assert_eq!(instrument.price_from_money(Money::from_minor_units(15051, eur)), Err(E::OffTickPrice));
    assert_eq!(instrument.price_from_money(Money::from_minor_units(0, eur)), Err(E::InvalidPrice));
    assert_eq!(instrument.price_from_money(Money::from_minor_units(-5, eur)), Err(E::InvalidPrice));
    assert_eq!(instrument.price_from_money(Money::from_minor_units(5, code("USD"))), Err(E::CurrencyMismatch));
    let single_tick = InstrumentSpec::new(id, eur, 1, 1).unwrap();
    assert_eq!(single_tick.price_from_money(Money::from_minor_units(i128::from(u64::MAX) + 1, eur)), Err(E::Overflow));
}

#[test]
fn notional_and_lot_conversion_overflow() {
    let c = code("EUR");
    let price = Price::from_ticks(u64::MAX).unwrap();
    let quantity = Quantity::new(u64::MAX).unwrap();
    let instrument = InstrumentSpec::new(InstrumentId(1), c, u64::MAX, 1).unwrap();
    assert_eq!(instrument.price_per_security(price), Err(E::Overflow));
    let instrument = InstrumentSpec::new(InstrumentId(1), c, 1, 1).unwrap();
    assert_eq!(instrument.notional(price, quantity), Err(E::Overflow));
    let instrument = InstrumentSpec::new(InstrumentId(1), c, 1, 2).unwrap();
    assert_eq!(instrument.quantity_from_lots(NonZeroU64::new(u64::MAX).unwrap()), Err(E::Overflow));
}
