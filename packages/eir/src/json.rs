//! Canonical EIR JSON mirror.
//!
//! Canonical JSON is compact (no insignificant whitespace), deterministic, and
//! contains no floats or map ordering: struct fields follow declaration order,
//! enums use stable tags, and fixed-point values are raw integers. `to_json`
//! emits canonical JSON; `to_json_pretty` is for human debugging only.

use serde::de::{self, Visitor};
use serde::{Deserializer, Serializer};
use std::fmt;

use crate::error::JsonError;
use crate::model::document::EirDocument;

/// Serializes canonical EIR JSON for the given document.
pub fn to_json(document: &EirDocument) -> Result<String, JsonError> {
    document.validate().map_err(JsonError::Validation)?;
    serde_json::to_string(document).map_err(JsonError::Serialize)
}

/// Serializes pretty-printed EIR JSON for debugging (not canonical).
pub fn to_json_pretty(document: &EirDocument) -> Result<String, JsonError> {
    document.validate().map_err(JsonError::Validation)?;
    serde_json::to_string_pretty(document).map_err(JsonError::Serialize)
}

/// Parses EIR JSON and validates the resulting document.
pub fn from_json(json: &str) -> Result<EirDocument, JsonError> {
    let document: EirDocument = serde_json::from_str(json).map_err(JsonError::Parse)?;
    document.validate().map_err(JsonError::Validation)?;
    Ok(document)
}

pub(crate) mod hex_bytes {
    use super::*;

    pub(crate) fn serialize<S>(bytes: &Vec<u8>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut encoded = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            use fmt::Write as _;
            let _ = write!(encoded, "{byte:02x}");
        }
        serializer.serialize_str(&encoded)
    }

    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct HexVisitor;

        impl Visitor<'_> for HexVisitor {
            type Value = Vec<u8>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a lowercase hexadecimal byte string")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if !value.len().is_multiple_of(2) {
                    return Err(E::custom("hex string must have an even length"));
                }
                let mut decoded = Vec::with_capacity(value.len() / 2);
                for chunk in value.as_bytes().as_chunks::<2>().0 {
                    let high =
                        hex_nibble(chunk[0]).ok_or_else(|| E::custom("invalid hex digit"))?;
                    let low = hex_nibble(chunk[1]).ok_or_else(|| E::custom("invalid hex digit"))?;
                    decoded.push((high << 4) | low);
                }
                Ok(decoded)
            }
        }

        deserializer.deserialize_str(HexVisitor)
    }

    fn hex_nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
}
