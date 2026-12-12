//! Versioned external JSON contract. This is not the authoritative journal codec.
use crate::{CommandEnvelope, EnvelopeError, EventEnvelope};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const SCHEMA_VERSION: u16 = 1;
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;

pub(crate) mod decimal {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use std::{fmt::Display, str::FromStr};
    pub fn serialize<T: Display, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }
    pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
    where T: FromStr + Display, D: Deserializer<'de> {
        let text = String::deserialize(deserializer)?;
        let value: T = text.parse().map_err(|_| D::Error::custom("invalid decimal integer"))?;
        if value.to_string() != text { return Err(D::Error::custom("noncanonical decimal integer")); }
        Ok(value)
    }
}

#[derive(Debug)]
pub enum WireError { TooLarge, UnsupportedVersion(u16), Json(serde_json::Error), InvalidEnvelope(EnvelopeError) }
impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{self:?}") }
}
impl std::error::Error for WireError {}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Message<T> { schema_version: u16, payload: T }

fn encode<T: Serialize>(payload: T) -> Result<Vec<u8>, WireError> {
    let bytes = serde_json::to_vec(&Message { schema_version: SCHEMA_VERSION, payload }).map_err(WireError::Json)?;
    if bytes.len() > MAX_MESSAGE_BYTES { return Err(WireError::TooLarge); }
    Ok(bytes)
}
fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, WireError> {
    if bytes.len() > MAX_MESSAGE_BYTES { return Err(WireError::TooLarge); }
    let message: Message<T> = serde_json::from_slice(bytes).map_err(WireError::Json)?;
    if message.schema_version != SCHEMA_VERSION { return Err(WireError::UnsupportedVersion(message.schema_version)); }
    Ok(message.payload)
}

pub fn encode_command(value: CommandEnvelope) -> Result<Vec<u8>, WireError> {
    value.validate().map_err(WireError::InvalidEnvelope)?;
    encode(value)
}
pub fn decode_command(bytes: &[u8]) -> Result<CommandEnvelope, WireError> {
    let value: CommandEnvelope = decode(bytes)?;
    value.validate().map_err(WireError::InvalidEnvelope)?;
    Ok(value)
}
pub fn encode_event(value: EventEnvelope) -> Result<Vec<u8>, WireError> {
    value.validate().map_err(WireError::InvalidEnvelope)?;
    encode(value)
}
pub fn decode_event(bytes: &[u8]) -> Result<EventEnvelope, WireError> {
    let value: EventEnvelope = decode(bytes)?;
    value.validate().map_err(WireError::InvalidEnvelope)?;
    Ok(value)
}
