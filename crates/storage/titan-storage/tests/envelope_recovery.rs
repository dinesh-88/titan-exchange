use std::{fs, io::Write, path::PathBuf, sync::atomic::{AtomicU64, Ordering}};
use titan_storage::{DurableEngine, EnvelopeEngine};
use titan_types::*;

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("titan-v2-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn journal(&self) -> PathBuf { self.0.join("journal") }
}
impl Drop for Dir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
const IDS: [InstrumentId; 1] = [InstrumentId(1)];
const STREAM: StreamId = StreamId(123);
fn date() -> TradingDate { TradingDate::from_ymd_opt(2027, 1, 8).unwrap() }
fn request(id: u128, participant: u64, side: Side) -> AuthenticatedRequest {
    AuthenticatedRequest { request_id: RequestId(id), participant: ParticipantId(participant), account: AccountId(participant), command: Command::Submit(NewOrder { instrument: IDS[0], participant: ParticipantId(participant), side, price: Price::from_ticks(100).unwrap(), quantity: Quantity::new(10).unwrap() }) }
}
#[test]
fn replay_preserves_envelopes_and_deduplication() {
    let d = Dir::new();
    let mut e = EnvelopeEngine::open(d.journal(), STREAM, &IDS).unwrap();
    let sell = request(1, 1, Side::Sell);
    let buy = request(1, 2, Side::Buy);
    let (a, duplicate) = e.process(sell, ExchangeTimestamp(10), date()).unwrap();
    assert!(!duplicate);
    let (b, duplicate) = e.process(buy, ExchangeTimestamp(20), date()).unwrap();
    assert!(!duplicate);
    assert_eq!(b.events[0].sequence.0.get(), a.events.last().unwrap().sequence.0.get() + 1);
    assert_eq!(e.process(buy, ExchangeTimestamp(30), date()).unwrap(), (b.clone(), true));
    let end = e.last_event_sequence();
    assert_eq!(e.last_command_sequence(), 2);
    drop(e);
    let mut replayed = Vec::new();
    let mut e = EnvelopeEngine::open_with_replay(d.journal(), STREAM, &IDS, |batch| { replayed.push(batch.clone()); Ok(()) }).unwrap();
    assert_eq!(replayed, vec![a, b.clone()]);
    assert_eq!(e.last_event_sequence(), end);
    assert_eq!(e.process(buy, ExchangeTimestamp(40), date()).unwrap(), (b, true));
    assert!(e.process(request(1, 2, Side::Sell), ExchangeTimestamp(40), date()).is_err());
    assert_eq!(e.last_command_sequence(), 2);
    assert_eq!(e.engine().book(IDS[0]).unwrap().active_order_count(), 0);
    let (next, _) = e.process(request(2, 1, Side::Sell), ExchangeTimestamp(50), date()).unwrap();
    assert_eq!(next.command.sequence.0.get(), 3);
    assert_eq!(next.events[0].sequence.0.get(), end+1);
}
#[test]
fn v1_and_v2_never_silently_reinterpret_each_other() {
    let d = Dir::new();
    drop(DurableEngine::open(d.journal(), &IDS).unwrap());
    assert!(EnvelopeEngine::open(d.journal(), STREAM, &IDS).is_err());
    let d = Dir::new();
    drop(EnvelopeEngine::open(d.journal(), STREAM, &IDS).unwrap());
    assert!(DurableEngine::open(d.journal(), &IDS).is_err());
    assert!(EnvelopeEngine::open(d.journal(), StreamId(999), &IDS).is_err());
}
#[test]
fn v2_rejects_bad_identity_and_incomplete_tail() {
    let d = Dir::new();
    let mut e = EnvelopeEngine::open(d.journal(), STREAM, &IDS).unwrap();
    let mut r = request(1, 1, Side::Buy);
    r.participant = ParticipantId(2);
    assert!(e.process(r, ExchangeTimestamp(10), date()).is_err());
    assert_eq!(e.last_command_sequence(), 0);
    assert!(EnvelopeEngine::open(d.journal(), STREAM, &IDS).is_err());
    e.process(request(1, 1, Side::Buy), ExchangeTimestamp(10), date()).unwrap();
    drop(e);
    fs::OpenOptions::new().append(true).open(d.journal()).unwrap().write_all(&[1, 2, 3]).unwrap();
    assert!(EnvelopeEngine::open(d.journal(), STREAM, &IDS).is_err());
}
