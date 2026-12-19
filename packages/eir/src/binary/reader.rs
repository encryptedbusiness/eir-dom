//! Low-level canonical binary reader with strict validation and limits.

use crate::DecodeError;

pub(crate) const MAX_DEPTH: usize = 128;
pub(crate) const MAX_ITEMS: usize = 500_000;
pub(crate) const MAX_NODES: usize = 500_000;
pub(crate) const MAX_BLOB_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
    depth: usize,
    nodes: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            position: 0,
            depth: 0,
            nodes: 0,
        }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }

    pub(crate) fn ensure_end(&self) -> Result<(), DecodeError> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(DecodeError::TrailingBytes)
        }
    }

    pub(crate) fn read_byte(&mut self) -> Result<u8, DecodeError> {
        let byte = self
            .bytes
            .get(self.position)
            .copied()
            .ok_or(DecodeError::UnexpectedEof)?;
        self.position += 1;
        Ok(byte)
    }

    pub(crate) fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], DecodeError> {
        if len > self.remaining() {
            return Err(DecodeError::UnexpectedEof);
        }
        let start = self.position;
        self.position += len;
        Ok(&self.bytes[start..self.position])
    }

    /// Reads a minimal LEB128 varint and rejects overlong encodings.
    pub(crate) fn varint(&mut self) -> Result<u64, DecodeError> {
        let mut result = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_byte()?;
            let payload = u64::from(byte & 0x7f);
            if shift == 63 && payload > 1 {
                return Err(DecodeError::InvalidVarint);
            }
            result |= payload
                .checked_shl(shift)
                .ok_or(DecodeError::InvalidVarint)?;
            if byte & 0x80 == 0 {
                if shift > 0 && byte == 0 {
                    return Err(DecodeError::NonMinimalVarint);
                }
                return Ok(result);
            }
            shift += 7;
            if shift >= 64 {
                return Err(DecodeError::InvalidVarint);
            }
        }
    }

    pub(crate) fn zigzag_i32(&mut self) -> Result<i32, DecodeError> {
        let zigzag = self.varint()?;
        let wide = ((zigzag >> 1) as i64) ^ -((zigzag & 1) as i64);
        i32::try_from(wide).map_err(|_| DecodeError::IntegerOverflow("i32"))
    }

    pub(crate) fn bool(&mut self) -> Result<bool, DecodeError> {
        match self.read_byte()? {
            0 => Ok(false),
            1 => Ok(true),
            byte => Err(DecodeError::InvalidBool(byte)),
        }
    }

    pub(crate) fn presence(&mut self) -> Result<bool, DecodeError> {
        match self.read_byte()? {
            0 => Ok(false),
            1 => Ok(true),
            byte => Err(DecodeError::InvalidPresence(byte)),
        }
    }

    /// Reads a collection count and checks it against the remaining input.
    pub(crate) fn read_len(&mut self, what: &'static str) -> Result<usize, DecodeError> {
        let raw = self.read_len_raw(what, MAX_ITEMS)?;
        if raw > self.remaining() {
            return Err(DecodeError::LimitExceeded(what));
        }
        Ok(raw)
    }

    /// Validates an externally carried collection count against limits.
    pub(crate) fn check_len(&self, raw: u64, what: &'static str) -> Result<usize, DecodeError> {
        let len = usize::try_from(raw).map_err(|_| DecodeError::LimitExceeded(what))?;
        if len > MAX_ITEMS || len > self.remaining() {
            return Err(DecodeError::LimitExceeded(what));
        }
        Ok(len)
    }

    /// Reads a byte-blob length and checks it against the remaining input.
    pub(crate) fn read_blob_len(&mut self, what: &'static str) -> Result<usize, DecodeError> {
        let raw = self.read_len_raw(what, MAX_BLOB_BYTES)?;
        if raw > self.remaining() {
            return Err(DecodeError::LimitExceeded(what));
        }
        Ok(raw)
    }

    fn read_len_raw(&mut self, what: &'static str, max: usize) -> Result<usize, DecodeError> {
        let raw = self.varint()?;
        let len = usize::try_from(raw).map_err(|_| DecodeError::LimitExceeded(what))?;
        if len > max {
            return Err(DecodeError::LimitExceeded(what));
        }
        Ok(len)
    }

    /// Runs `f` one nesting level deeper, enforcing [`MAX_DEPTH`].
    pub(crate) fn nested<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError> {
        if self.depth >= MAX_DEPTH {
            return Err(DecodeError::RecursionLimit);
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    pub(crate) fn bump_node(&mut self) -> Result<(), DecodeError> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(DecodeError::LimitExceeded("nodes"));
        }
        Ok(())
    }
}
