use chrono::{NaiveDate, NaiveTime, Weekday};
use std::{collections::BTreeSet, num::NonZeroU64};
use titan_calendar::*;
use titan_types::{ExchangeTimestamp, JurisdictionId};

fn date(day: u32) -> NaiveDate { NaiveDate::from_ymd_opt(2027, 1, day).unwrap() }
fn version(n: u64) -> NonZeroU64 { NonZeroU64::new(n).unwrap() }
fn calendar() -> BusinessCalendar {
    BusinessCalendar::new(CalendarKey { id: 1, version: version(1) }, date(1), date(31), &[Weekday::Sat, Weekday::Sun], BTreeSet::from([date(11)]), BTreeSet::new()).unwrap()
}
fn time(hour: u32, minute: u32) -> ExchangeTimestamp {
    ExchangeTimestamp::from_utc(date(8).and_hms_opt(hour, minute, 0).unwrap().and_utc()).unwrap()
}
fn policy(cycle: u16) -> SettlementPolicy {
    SettlementPolicy { jurisdiction: JurisdictionId(1), version: version(1), cycle, calendar: calendar().key(), timezone: chrono_tz::Europe::Tallinn, same_day_cutoff: NaiveTime::from_hms_opt(16, 0, 0).unwrap() }
}
#[test]
fn arbitrary_business_day_cycles_skip_weekends_and_holidays() {
    let c = calendar();
    assert_eq!(c.settlement_date(date(8), 0), Ok(date(8)));
    assert_eq!(c.settlement_date(date(8), 1), Ok(date(12)));
    assert_eq!(c.settlement_date(date(8), 2), Ok(date(13)));
    assert_eq!(c.settlement_date(date(8), 5), Ok(date(18)));
    assert_eq!(c.settlement_date(date(9), 0), Err(CalendarError::ClosedSameDay));
    assert_eq!(c.settlement_date(date(9), 1), Ok(date(12)));
    assert_eq!(c.settlement_date(date(29), 1), Err(CalendarError::OutsideCoverage));
}
#[test]
fn different_weekends_and_exceptional_open_days() {
    let c = BusinessCalendar::new(calendar().key(), date(1), date(31), &[Weekday::Fri, Weekday::Sat], BTreeSet::new(), BTreeSet::from([date(9)])).unwrap();
    assert_eq!(c.settlement_date(date(7), 1), Ok(date(9)));
    assert_eq!(c.settlement_date(date(7), 2), Ok(date(10)));
}
#[test]
fn rejects_invalid_calendar() {
    let key = calendar().key();
    assert!(matches!(BusinessCalendar::new(key, date(2), date(1), &[], BTreeSet::new(), BTreeSet::new()), Err(CalendarError::InvalidCoverage)));
    assert!(matches!(BusinessCalendar::new(key, date(2), date(31), &[], BTreeSet::from([date(1)]), BTreeSet::new()), Err(CalendarError::InvalidOverride)));
    assert!(matches!(BusinessCalendar::new(key, date(1), date(31), &[], BTreeSet::from([date(1)]), BTreeSet::from([date(1)])), Err(CalendarError::InvalidOverride)));
}
#[test]
fn policy_cutoff_and_versions_are_explicit() {
    let c = calendar();
    assert_eq!(policy(0).resolve(time(13, 59), date(8), &c).unwrap().intended_date, date(8));
    assert_eq!(policy(0).resolve(time(14, 0), date(8), &c), Err(CalendarError::CutoffPassed));
    let original = policy(2).resolve(time(15, 0), date(8), &c).unwrap();
    let mut updated = policy(1);
    updated.version = version(2);
    assert_eq!(updated.resolve(time(15, 0), date(8), &c).unwrap().intended_date, date(12));
    assert_eq!(original.intended_date, date(13));
    assert_eq!(original.policy_version, version(1));
    updated.calendar.version = version(2);
    assert_eq!(updated.resolve(time(15, 0), date(8), &c), Err(CalendarError::CalendarMismatch));
    assert_eq!(policy(2).resolve(time(23, 0), date(8), &c), Err(CalendarError::TradeDateMismatch));
}
