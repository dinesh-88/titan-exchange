use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use titan_storage::DurableEngine;
use titan_types::*;

static NEXT: AtomicU64 = AtomicU64::new(0);
struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("titan-storage-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn journal(&self) -> PathBuf { self.0.join("commands.bin") }
}
impl Drop for TestDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

const IDS: [InstrumentId; 1] = [InstrumentId(1)];

fn order(participant: u64, side: Side, price: u64, quantity: u64) -> Command {
    Command::Submit(NewOrder {
        instrument: IDS[0], participant: ParticipantId(participant), side,
        price: Price::from_ticks(price).unwrap(), quantity: Quantity::new(quantity).unwrap(),
    })
}

#[test]
fn restores_book_events_and_id_sequences() {
    let dir = TestDir::new();
    let mut engine = DurableEngine::open(dir.journal(), &IDS).unwrap();
    let commands = [
        order(1, Side::Sell, 100, 20),
        order(2, Side::Buy, 101, 5),
        Command::Cancel(CancelOrder { instrument: IDS[0], participant: ParticipantId(2), order_id: OrderId(1) }),
    ];
    let batches: Vec<_> = commands.into_iter().map(|c| engine.process(c).unwrap()).collect();
    drop(engine);
    let mut replayed = Vec::new();
    let mut recovered = DurableEngine::open_with_replay(dir.journal(), &IDS, |batch| {
        replayed.push((batch.command_sequence, batch.events.clone()));
        Ok(())
    }).unwrap();
    assert_eq!(replayed, batches.into_iter().map(|b| (b.command_sequence, b.events)).collect::<Vec<_>>());
    assert_eq!(recovered.last_sequence(), 3);
    assert_eq!(recovered.engine().book(IDS[0]).unwrap().get(OrderId(1)).unwrap().remaining.get(), 15);
    let batch = recovered.process(order(3, Side::Buy, 100, 15)).unwrap();
    assert_eq!(batch.command_sequence, 4);
    assert!(matches!(batch.events[0], Event::Accepted { order_id: OrderId(3) }));
    assert!(recovered.engine().book(IDS[0]).unwrap().validate_invariants().is_ok());
}

#[test]
fn refuses_second_writer() {
    let dir = TestDir::new();
    let _first = DurableEngine::open(dir.journal(), &IDS).unwrap();
    assert!(DurableEngine::open(dir.journal(), &IDS).is_err());
}

#[test]
fn refuses_changed_instruments() {
    let dir = TestDir::new();
    drop(DurableEngine::open(dir.journal(), &IDS).unwrap());
    assert!(DurableEngine::open(dir.journal(), &[InstrumentId(2)]).is_err());
}

#[test]
fn refuses_incomplete_tail() {
    let dir = TestDir::new();
    let mut engine = DurableEngine::open(dir.journal(), &IDS).unwrap();
    engine.process(order(1, Side::Buy, 100, 10)).unwrap();
    drop(engine);
    let mut file = OpenOptions::new().append(true).open(dir.journal()).unwrap();
    file.write_all(&[1, 2, 3]).unwrap();
    drop(file);
    assert!(DurableEngine::open(dir.journal(), &IDS).is_err());
}

#[test]
fn refuses_corrupt_checksum() {
    let dir = TestDir::new();
    let mut engine = DurableEngine::open(dir.journal(), &IDS).unwrap();
    engine.process(order(1, Side::Buy, 100, 10)).unwrap();
    drop(engine);
    let mut file = OpenOptions::new().read(true).write(true).open(dir.journal()).unwrap();
    file.seek(SeekFrom::End(-1)).unwrap();
    let mut byte = [0];
    file.read_exact(&mut byte).unwrap();
    file.seek(SeekFrom::End(-1)).unwrap();
    file.write_all(&[byte[0] ^ 1]).unwrap();
    drop(file);
    assert!(DurableEngine::open(dir.journal(), &IDS).is_err());
}
