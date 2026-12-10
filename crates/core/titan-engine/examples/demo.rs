use titan_engine::ExchangeEngine;
use titan_types::*;

fn main() {
    let mut engine = ExchangeEngine::new([InstrumentId(1)]);
    for (participant, side, price, quantity) in [
        (1, Side::Sell, 10_000, 100),
        (2, Side::Sell, 10_001, 200),
        (3, Side::Buy, 10_005, 150),
    ] {
        let events = engine.process(Command::Submit(NewOrder {
            instrument: InstrumentId(1),
            participant: ParticipantId(participant),
            side,
            price: Price::from_ticks(price).unwrap(),
            quantity: Quantity::new(quantity).unwrap(),
        }));
        for event in events {
            println!("{event:?}");
        }
    }
    println!("Remaining asks: {:?}", engine.book(InstrumentId(1)).unwrap().orders(Side::Sell));
}
