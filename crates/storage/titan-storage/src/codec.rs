use std::io;
use titan_types::{CancelOrder, Command, InstrumentId, NewOrder, OrderId, ParticipantId, Price, Quantity, Side};

// Version 1 binds both command encoding and matching semantics.
const MAGIC: &[u8; 8] = b"TITANJ01";
const BODY_SIZE: usize = 38;
pub(crate) const RECORD_SIZE: usize = BODY_SIZE + 4;

pub(crate) fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

pub(crate) fn header(ids: &[InstrumentId]) -> io::Result<Vec<u8>> {
    if ids.len() > 100_000 {
        return Err(invalid("too many instruments"));
    }
    let count = u32::try_from(ids.len()).map_err(|_| invalid("too many instruments"))?;
    let mut bytes = MAGIC.to_vec();
    bytes.extend(count.to_le_bytes());
    for id in ids {
        bytes.extend(id.0.to_le_bytes());
    }
    let checksum = crc32(&bytes);
    bytes.extend(checksum.to_le_bytes());
    Ok(bytes)
}

pub(crate) fn encode(sequence: u64, command: Command) -> [u8; RECORD_SIZE] {
    let (tag, instrument, participant, side, value, quantity) = match command {
        Command::Submit(o) => (1, o.instrument, o.participant, match o.side { Side::Buy => 1, Side::Sell => 2 }, o.price.ticks(), o.quantity.get()),
        Command::Cancel(o) => (2, o.instrument, o.participant, 0, o.order_id.0, 0),
    };
    let mut bytes = [0; RECORD_SIZE];
    bytes[..8].copy_from_slice(&sequence.to_le_bytes());
    bytes[8] = tag;
    bytes[9..13].copy_from_slice(&instrument.0.to_le_bytes());
    bytes[13..21].copy_from_slice(&participant.0.to_le_bytes());
    bytes[21] = side;
    bytes[22..30].copy_from_slice(&value.to_le_bytes());
    bytes[30..38].copy_from_slice(&quantity.to_le_bytes());
    let checksum = crc32(&bytes[..BODY_SIZE]);
    bytes[BODY_SIZE..].copy_from_slice(&checksum.to_le_bytes());
    bytes
}

pub(crate) fn decode(bytes: &[u8; RECORD_SIZE]) -> io::Result<(u64, Command)> {
    let checksum = u32::from_le_bytes(bytes[BODY_SIZE..].try_into().unwrap());
    if checksum != crc32(&bytes[..BODY_SIZE]) {
        return Err(invalid("journal checksum mismatch"));
    }
    let sequence = u64::from_le_bytes(bytes[..8].try_into().unwrap());
    let instrument = InstrumentId(u32::from_le_bytes(bytes[9..13].try_into().unwrap()));
    let participant = ParticipantId(u64::from_le_bytes(bytes[13..21].try_into().unwrap()));
    let value = u64::from_le_bytes(bytes[22..30].try_into().unwrap());
    let quantity = u64::from_le_bytes(bytes[30..38].try_into().unwrap());
    let command = match bytes[8] {
        1 => Command::Submit(NewOrder {
            instrument,
            participant,
            side: match bytes[21] {
                1 => Side::Buy,
                2 => Side::Sell,
                _ => return Err(invalid("invalid order side")),
            },
            price: Price::from_ticks(value).ok_or_else(|| invalid("invalid price"))?,
            quantity: Quantity::new(quantity).ok_or_else(|| invalid("invalid quantity"))?,
        }),
        2 if bytes[21] == 0 && quantity == 0 => Command::Cancel(CancelOrder { instrument, participant, order_id: OrderId(value) }),
        _ => return Err(invalid("unknown or invalid command")),
    };
    Ok((sequence, command))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standard_crc_vector() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
    #[test]
    fn command_round_trip() {
        let command = Command::Cancel(CancelOrder { instrument: InstrumentId(42), participant: ParticipantId(u64::MAX), order_id: OrderId(7) });
        assert_eq!(decode(&encode(12, command)).unwrap(), (12, command));
    }
}
