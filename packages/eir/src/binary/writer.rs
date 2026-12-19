//! Low-level canonical binary writer helpers.

use crate::EncodeError;

pub(crate) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    pub(crate) fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub(crate) fn write_byte(&mut self, byte: u8) {
        self.bytes.push(byte);
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Writes a minimal unsigned LEB128 varint.
    pub(crate) fn varint(&mut self, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            self.bytes.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    /// Writes a signed 32-bit value using zigzag encoding + varint.
    pub(crate) fn zigzag_i32(&mut self, value: i32) {
        let wide = i64::from(value);
        let zigzag = ((wide << 1) ^ (wide >> 63)) as u64;
        self.varint(zigzag);
    }

    pub(crate) fn length(&mut self, value: usize, what: &'static str) -> Result<(), EncodeError> {
        let value = u64::try_from(value).map_err(|_| EncodeError::LimitExceeded(what))?;
        self.varint(value);
        Ok(())
    }

    pub(crate) fn blob(&mut self, bytes: &[u8], what: &'static str) -> Result<(), EncodeError> {
        self.length(bytes.len(), what)?;
        self.write_bytes(bytes);
        Ok(())
    }
}
