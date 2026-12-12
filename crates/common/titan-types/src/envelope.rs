//! Authoritative metadata contracts. The sequencer supplies recorded UTC time.
use crate::{AccountId, Command, Event, ParticipantId};
use serde::{Deserialize, Serialize};
use std::{fmt, num::NonZeroU64};

pub type TradingDate = chrono::NaiveDate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StreamId(#[serde(with = "crate::wire::decimal")] pub u128);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RequestId(#[serde(with = "crate::wire::decimal")] pub u128);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CommandSequence(#[serde(with = "crate::wire::decimal")] pub NonZeroU64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EventSequence(#[serde(with = "crate::wire::decimal")] pub NonZeroU64);

/// Signed UTC nanoseconds since Unix epoch. Not a priority or latency clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExchangeTimestamp(#[serde(with = "crate::wire::decimal")] pub i64);
impl ExchangeTimestamp {
    pub fn to_utc(self) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::from_timestamp_nanos(self.0)
    }
    pub fn from_utc(value: chrono::DateTime<chrono::Utc>) -> Option<Self> {
        value.timestamp_nanos_opt().map(Self)
    }
}

/// Gateway-authenticated context. Construction is not itself authentication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthenticatedRequest {
    pub request_id: RequestId,
    pub participant: ParticipantId,
    pub account: AccountId,
    pub command: Command,
}
impl AuthenticatedRequest {
    pub fn validate(self) -> Result<(), EnvelopeError> {
        if self.request_id.0 == 0 { return Err(EnvelopeError::ZeroIdentity); }
        let participant = match self.command { Command::Submit(o) => o.participant, Command::Cancel(o) => o.participant };
        if participant != self.participant { return Err(EnvelopeError::ParticipantMismatch); }
        Ok(())
    }
    /// Durable retry scope. A repeated key with different command/account is a conflict.
    pub fn idempotency_key(self) -> (ParticipantId, RequestId) { (self.participant, self.request_id) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandEnvelope {
    pub stream: StreamId,
    pub sequence: CommandSequence,
    pub timestamp: ExchangeTimestamp,
    pub trade_date: TradingDate,
    pub request: AuthenticatedRequest,
}
impl CommandEnvelope {
    pub fn validate(self) -> Result<(), EnvelopeError> {
        if self.stream.0 == 0 { return Err(EnvelopeError::ZeroIdentity); }
        self.request.validate()
    }

    /// Build ordered events after a successful authoritative transition.
    /// Caller must reserve enough sequence space before committing state.
    pub fn event_batch(self, first: EventSequence, events: Vec<Event>) -> Result<Vec<EventEnvelope>, EnvelopeError> {
        self.validate()?;
        if events.is_empty() { return Err(EnvelopeError::EmptyBatch); }
        let last = u64::try_from(events.len() - 1).map_err(|_| EnvelopeError::SequenceOverflow)?;
        if last > u64::from(u32::MAX) { return Err(EnvelopeError::SequenceOverflow); }
        first.0.get().checked_add(last).ok_or(EnvelopeError::SequenceOverflow)?;
        events.into_iter().enumerate().map(|(index, event)| {
            let index = u32::try_from(index).map_err(|_| EnvelopeError::SequenceOverflow)?;
            let sequence = first.0.get().checked_add(u64::from(index)).and_then(NonZeroU64::new).ok_or(EnvelopeError::SequenceOverflow)?;
            Ok(EventEnvelope { stream: self.stream, sequence: EventSequence(sequence), command_sequence: self.sequence, event_index: index, request_id: self.request.request_id, timestamp: self.timestamp, event })
        }).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventEnvelope {
    pub stream: StreamId,
    pub sequence: EventSequence,
    pub command_sequence: CommandSequence,
    pub event_index: u32,
    pub request_id: RequestId,
    pub timestamp: ExchangeTimestamp,
    pub event: Event,
}
impl EventEnvelope {
    pub fn validate(self) -> Result<(), EnvelopeError> {
        if self.stream.0 == 0 || self.request_id.0 == 0 { return Err(EnvelopeError::ZeroIdentity); }
        if self.sequence.0.get() <= u64::from(self.event_index) { return Err(EnvelopeError::SequenceOverflow); }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeError { ZeroIdentity, ParticipantMismatch, EmptyBatch, SequenceOverflow }
impl fmt::Display for EnvelopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") }
}
impl std::error::Error for EnvelopeError {}
