//! Deterministic, coverage-bounded settlement calendar. No wall-clock reads.
use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};
use chrono_tz::Tz;
use std::{collections::BTreeSet, fmt, num::NonZeroU64};
use titan_types::{ExchangeTimestamp, JurisdictionId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalendarError { InvalidCoverage, InvalidOverride, NoBusinessDays, OutsideCoverage, ClosedSameDay, CutoffPassed, DateOverflow, CalendarMismatch, TradeDateMismatch }
impl fmt::Display for CalendarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") }
}
impl std::error::Error for CalendarError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarKey { pub id: u64, pub version: NonZeroU64 }

/// Separate instances may be used for trading, cash and securities calendars.
/// Explicit open exceptions take precedence over recurring weekends.
#[derive(Debug, Clone)]
pub struct BusinessCalendar {
    key: CalendarKey,
    start: NaiveDate,
    end: NaiveDate,
    weekends: [bool; 7],
    closed: BTreeSet<NaiveDate>,
    open: BTreeSet<NaiveDate>,
}
impl BusinessCalendar {
    pub fn new(key: CalendarKey, start: NaiveDate, end: NaiveDate, weekends: &[Weekday], closed: BTreeSet<NaiveDate>, open: BTreeSet<NaiveDate>) -> Result<Self, CalendarError> {
        if start > end { return Err(CalendarError::InvalidCoverage); }
        if closed.iter().chain(open.iter()).any(|d| *d < start || *d > end) || !closed.is_disjoint(&open) {
            return Err(CalendarError::InvalidOverride);
        }
        let mut mask = [false; 7];
        for day in weekends { mask[day.num_days_from_monday() as usize] = true; }
        if mask.iter().all(|closed| *closed) && open.is_empty() { return Err(CalendarError::NoBusinessDays); }
        Ok(Self { key, start, end, weekends: mask, closed, open })
    }
    pub fn key(&self) -> CalendarKey { self.key }
    fn check_coverage(&self, date: NaiveDate) -> Result<(), CalendarError> {
        if date < self.start || date > self.end { Err(CalendarError::OutsideCoverage) } else { Ok(()) }
    }
    pub fn is_business_day(&self, date: NaiveDate) -> Result<bool, CalendarError> {
        self.check_coverage(date)?;
        Ok(self.open.contains(&date) || (!self.closed.contains(&date) && !self.weekends[date.weekday().num_days_from_monday() as usize]))
    }
    /// T+N counts eligible days strictly after T; T+0 requires an open day.
    /// A trade date may be a closed settlement day for N > 0.
    pub fn settlement_date(&self, trade_date: NaiveDate, cycle: u16) -> Result<NaiveDate, CalendarError> {
        self.check_coverage(trade_date)?;
        if cycle == 0 {
            return if self.is_business_day(trade_date)? { Ok(trade_date) } else { Err(CalendarError::ClosedSameDay) };
        }
        let mut date = trade_date;
        let mut remaining = cycle;
        while remaining != 0 {
            date = date.succ_opt().ok_or(CalendarError::DateOverflow)?;
            if self.is_business_day(date)? { remaining -= 1; }
        }
        Ok(date)
    }
}

/// Initial simulated policy: scheduled gross DvP; T+0 cutoff is exclusive.
/// No automatic roll to next day. Future policy changes use new versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementPolicy {
    pub jurisdiction: JurisdictionId,
    pub version: NonZeroU64,
    pub cycle: u16,
    pub calendar: CalendarKey,
    pub timezone: Tz,
    pub same_day_cutoff: NaiveTime,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementTerms {
    pub jurisdiction: JurisdictionId,
    pub policy_version: NonZeroU64,
    pub calendar: CalendarKey,
    pub cycle: u16,
    pub trade_date: NaiveDate,
    pub intended_date: NaiveDate,
}
impl SettlementPolicy {
    /// This initial daytime-market contract requires local calendar date = trade date.
    /// Overnight session-date assignment is a separate future market-rule concern.
    pub fn resolve(self, timestamp: ExchangeTimestamp, trade_date: NaiveDate, calendar: &BusinessCalendar) -> Result<SettlementTerms, CalendarError> {
        if self.calendar != calendar.key() { return Err(CalendarError::CalendarMismatch); }
        let local = timestamp.to_utc().with_timezone(&self.timezone);
        if local.date_naive() != trade_date { return Err(CalendarError::TradeDateMismatch); }
        if self.cycle == 0 && local.time() >= self.same_day_cutoff { return Err(CalendarError::CutoffPassed); }
        let intended_date = calendar.settlement_date(trade_date, self.cycle)?;
        Ok(SettlementTerms { jurisdiction: self.jurisdiction, policy_version: self.version, calendar: self.calendar, cycle: self.cycle, trade_date, intended_date })
    }
}
