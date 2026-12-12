//! Durable command journal for a single engine on a local Linux filesystem.
//! A successful process call means the input is synced and applied in memory.
//! An I/O error is an ambiguous outcome: stop and recover, never blindly retry.
mod codec;
mod v2;
pub use v2::{EnvelopeBatch, EnvelopeEngine};

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use titan_engine::ExchangeEngine;
use titan_types::{Command, Event, InstrumentId};

#[derive(Debug, PartialEq, Eq)]
pub struct CommittedBatch {
    pub command_sequence: u64,
    pub events: Vec<Event>,
}

pub struct DurableEngine {
    file: File,
    engine: ExchangeEngine,
    next_sequence: u64,
    poisoned: bool,
}

impl DurableEngine {
    pub fn open(path: impl AsRef<Path>, instruments: &[InstrumentId]) -> io::Result<Self> {
        Self::open_with_replay(path, instruments, |_| Ok(()))
    }

    /// Calls visitor for each replayed batch, including rejected commands.
    /// Visitors must be idempotent; an error later in replay does not undo prior visits.
    pub fn open_with_replay(
        path: impl AsRef<Path>,
        instruments: &[InstrumentId],
        mut visitor: impl FnMut(&CommittedBatch) -> io::Result<()>,
    ) -> io::Result<Self> {
        let path = path.as_ref();
        let mut ids = instruments.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let header = codec::header(&ids)?;
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        file.try_lock().map_err(io::Error::from)?;
        if file.metadata()?.len() == 0 {
            file.write_all(&header)?;
            file.sync_all()?;
        } else {
            let mut actual = vec![0; header.len()];
            file.read_exact(&mut actual)?;
            if actual != header {
                return Err(codec::invalid("journal version or instrument configuration mismatch"));
            }
        }
        // Persist the directory entry as well as file contents on local Linux.
        let directory = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        File::open(directory)?.sync_all()?;
        let mut engine = ExchangeEngine::new(ids);
        let mut next_sequence = 1u64;
        loop {
            let mut record = [0; codec::RECORD_SIZE];
            if file.read(&mut record[..1])? == 0 {
                break;
            }
            // Incomplete tail is an error, not silently discarded.
            file.read_exact(&mut record[1..])?;
            let (sequence, command) = codec::decode(&record)?;
            if sequence != next_sequence {
                return Err(codec::invalid("non-contiguous journal sequence"));
            }
            next_sequence = next_sequence.checked_add(1).ok_or_else(|| codec::invalid("sequence exhausted"))?;
            let batch = CommittedBatch { command_sequence: sequence, events: engine.process(command) };
            visitor(&batch)?;
        }
        Ok(Self { file, engine, next_sequence, poisoned: false })
    }

    pub fn engine(&self) -> &ExchangeEngine {
        &self.engine
    }

    pub fn last_sequence(&self) -> u64 {
        self.next_sequence - 1
    }

    /// Persist before matching. The returned event batch is safe to publish only on success.
    /// Do not use the underlying non-durable engine for trading in a durable deployment.
    pub fn process(&mut self, command: Command) -> io::Result<CommittedBatch> {
        if self.poisoned {
            return Err(io::Error::other("journal poisoned; restart and recover"));
        }
        let sequence = self.next_sequence;
        let next = sequence.checked_add(1).ok_or_else(|| io::Error::other("sequence exhausted"))?;
        self.poisoned = true;
        self.file.write_all(&codec::encode(sequence, command))?;
        self.file.sync_all()?;
        let events = self.engine.process(command);
        self.next_sequence = next;
        self.poisoned = false;
        Ok(CommittedBatch { command_sequence: sequence, events })
    }
}
