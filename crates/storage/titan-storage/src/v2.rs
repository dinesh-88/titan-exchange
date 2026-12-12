//! V2 journal with recorded request identity and time. V1 is unchanged.
use crate::codec;
use chrono::{Datelike, NaiveDate};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::num::NonZeroU64;
use std::path::Path;
use titan_engine::ExchangeEngine;
use titan_types::{AccountId, AuthenticatedRequest, Command, CommandEnvelope, CommandSequence, EventEnvelope, EventSequence, ExchangeTimestamp, InstrumentId, ParticipantId, RequestId, StreamId};

const MAGIC: &[u8; 8] = b"TITANJ02";
// Embedded V1 command record + request ID + account ID + UTC nanos + CE date + CRC.
const BODY: usize = codec::RECORD_SIZE + 16 + 8 + 8 + 4;
const RECORD: usize = BODY + 4;

fn header(stream: StreamId, ids: &[InstrumentId]) -> io::Result<Vec<u8>> {
    if stream.0 == 0 { return Err(codec::invalid("zero stream identity")); }
    let mut bytes = MAGIC.to_vec();
    bytes.extend(stream.0.to_le_bytes());
    bytes.extend(codec::header(ids)?);
    let crc = codec::crc32(&bytes);
    bytes.extend(crc.to_le_bytes());
    Ok(bytes)
}

fn encode(envelope: CommandEnvelope) -> [u8; RECORD] {
    let mut bytes = [0; RECORD];
    bytes[..42].copy_from_slice(&codec::encode(envelope.sequence.0.get(), envelope.request.command));
    bytes[42..58].copy_from_slice(&envelope.request.request_id.0.to_le_bytes());
    bytes[58..66].copy_from_slice(&envelope.request.account.0.to_le_bytes());
    bytes[66..74].copy_from_slice(&envelope.timestamp.0.to_le_bytes());
    bytes[74..78].copy_from_slice(&envelope.trade_date.num_days_from_ce().to_le_bytes());
    let crc = codec::crc32(&bytes[..BODY]);
    bytes[BODY..].copy_from_slice(&crc.to_le_bytes());
    bytes
}

fn decode(stream: StreamId, bytes: &[u8; RECORD]) -> io::Result<CommandEnvelope> {
    if codec::crc32(&bytes[..BODY]) != u32::from_le_bytes(bytes[BODY..].try_into().unwrap()) {
        return Err(codec::invalid("v2 record checksum mismatch"));
    }
    let (sequence, command) = codec::decode(bytes[..42].try_into().unwrap())?;
    let participant = match command { Command::Submit(o) => o.participant, Command::Cancel(o) => o.participant };
    let envelope = CommandEnvelope {
        stream,
        sequence: CommandSequence(NonZeroU64::new(sequence).ok_or_else(|| codec::invalid("zero command sequence"))?),
        timestamp: ExchangeTimestamp(i64::from_le_bytes(bytes[66..74].try_into().unwrap())),
        trade_date: NaiveDate::from_num_days_from_ce_opt(i32::from_le_bytes(bytes[74..78].try_into().unwrap())).ok_or_else(|| codec::invalid("invalid trade date"))?,
        request: AuthenticatedRequest {
            request_id: RequestId(u128::from_le_bytes(bytes[42..58].try_into().unwrap())),
            participant,
            account: AccountId(u64::from_le_bytes(bytes[58..66].try_into().unwrap())),
            command,
        },
    };
    envelope.validate().map_err(|_| codec::invalid("invalid command envelope"))?;
    Ok(envelope)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeBatch {
    pub command: CommandEnvelope,
    pub events: Vec<EventEnvelope>,
}

/// Single writer, local filesystem. Retry identity is scoped by stream and
/// participant. Duplicate requests return the original batch; callers must
/// not republish it as new events. Account authorization is external for now.
pub struct EnvelopeEngine {
    file: File,
    engine: ExchangeEngine,
    stream: StreamId,
    next_command: u64,
    next_event: u64,
    history: HashMap<(ParticipantId, RequestId), EnvelopeBatch>,
    poisoned: bool,
}

impl EnvelopeEngine {
    pub fn open(path: impl AsRef<Path>, stream: StreamId, instruments: &[InstrumentId]) -> io::Result<Self> {
        Self::open_with_replay(path, stream, instruments, |_| Ok(()))
    }

    pub fn open_with_replay(path: impl AsRef<Path>, stream: StreamId, instruments: &[InstrumentId], mut visitor: impl FnMut(&EnvelopeBatch) -> io::Result<()>) -> io::Result<Self> {
        let path = path.as_ref();
        let mut ids = instruments.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let expected = header(stream, &ids)?;
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        file.try_lock().map_err(io::Error::from)?;
        if file.metadata()?.len() == 0 {
            file.write_all(&expected)?;
            file.sync_all()?;
        } else {
            let mut actual = vec![0; expected.len()];
            file.read_exact(&mut actual)?;
            if actual != expected { return Err(codec::invalid("v2 journal stream, version or instrument mismatch")); }
        }
        let directory = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        File::open(directory)?.sync_all()?;
        let mut this = Self { file, engine: ExchangeEngine::new(ids), stream, next_command: 1, next_event: 1, history: HashMap::new(), poisoned: false };
        loop {
            let mut record = [0; RECORD];
            if this.file.read(&mut record[..1])? == 0 { break; }
            this.file.read_exact(&mut record[1..])?;
            let envelope = decode(stream, &record)?;
            if envelope.sequence.0.get() != this.next_command { return Err(codec::invalid("non-contiguous v2 command sequence")); }
            if this.history.contains_key(&envelope.request.idempotency_key()) { return Err(codec::invalid("duplicate v2 journal request")); }
            this.check_capacity(envelope.request.command)?;
            let batch = this.apply(envelope)?;
            visitor(&batch)?;
        }
        Ok(this)
    }

    pub fn engine(&self) -> &ExchangeEngine { &self.engine }
    pub fn last_command_sequence(&self) -> u64 { self.next_command - 1 }
    pub fn last_event_sequence(&self) -> u64 { self.next_event - 1 }

    // One accept, up to two events per maker, and one terminal taker event.
    // Check BEFORE durable append and mutation, including room for next counters.
    fn check_capacity(&self, command: Command) -> io::Result<()> {
        self.next_command.checked_add(1).ok_or_else(|| io::Error::other("command sequence exhausted"))?;
        let upper = match command {
            Command::Submit(order) => match self.engine.book(order.instrument) {
                Some(book) => {
                    let count = u64::try_from(book.active_order_count()).unwrap_or(u64::MAX).min(order.quantity.get());
                    count.checked_mul(2).and_then(|v| v.checked_add(2)).ok_or_else(|| io::Error::other("event capacity exceeded"))?
                }
                None => 1,
            },
            Command::Cancel(_) => 1,
        };
        if upper > u64::from(u32::MAX) + 1 { return Err(io::Error::other("event index capacity exceeded")); }
        self.next_event.checked_add(upper).ok_or_else(|| io::Error::other("event sequence exhausted"))?;
        Ok(())
    }

    fn apply(&mut self, envelope: CommandEnvelope) -> io::Result<EnvelopeBatch> {
        let events = self.engine.process(envelope.request.command);
        let first = EventSequence(NonZeroU64::new(self.next_event).ok_or_else(|| io::Error::other("zero event sequence"))?);
        let events = envelope.event_batch(first, events).map_err(|_| io::Error::other("event metadata invariant failure"))?;
        self.next_event = events.last().ok_or_else(|| io::Error::other("empty event batch"))?.sequence.0.get().checked_add(1).ok_or_else(|| io::Error::other("event sequence exhausted"))?;
        self.next_command = self.next_command.checked_add(1).ok_or_else(|| io::Error::other("command sequence exhausted"))?;
        let batch = EnvelopeBatch { command: envelope, events };
        self.history.insert(envelope.request.idempotency_key(), batch.clone());
        Ok(batch)
    }

    /// Returns (batch, replayed_duplicate). Timestamp/date are supplied by the
    /// authoritative caller, never read from the clock during replay.
    /// On an I/O failure stop and recover; do not keep using the poisoned writer.
    pub fn process(&mut self, request: AuthenticatedRequest, timestamp: ExchangeTimestamp, trade_date: NaiveDate) -> io::Result<(EnvelopeBatch, bool)> {
        if self.poisoned { return Err(io::Error::other("v2 journal poisoned; restart and recover")); }
        request.validate().map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid authenticated request"))?;
        if let Some(previous) = self.history.get(&request.idempotency_key()) {
            if previous.command.request != request { return Err(io::Error::new(io::ErrorKind::InvalidInput, "request identity conflict")); }
            return Ok((previous.clone(), true));
        }
        self.check_capacity(request.command)?;
        let envelope = CommandEnvelope {
            stream: self.stream,
            sequence: CommandSequence(NonZeroU64::new(self.next_command).ok_or_else(|| io::Error::other("zero command sequence"))?),
            timestamp, trade_date, request,
        };
        self.poisoned = true;
        self.file.write_all(&encode(envelope))?;
        self.file.sync_all()?;
        let batch = self.apply(envelope)?;
        self.poisoned = false;
        Ok((batch, false))
    }
}
