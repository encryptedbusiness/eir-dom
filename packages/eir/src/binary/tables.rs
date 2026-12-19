//! String, style, condition, and conditional-style tables.

use std::collections::BTreeMap;

use super::reader::{MAX_BLOB_BYTES, MAX_ITEMS, Reader};
use super::writer::Writer;
use crate::{DecodeError, EncodeError};

/// Encode-side string table index. The table is sorted by UTF-8 bytes and
/// unique, so it is canonical across platforms and builds.
pub(crate) struct StringIndex<'a> {
    index: BTreeMap<&'a str, u64>,
}

impl<'a> StringIndex<'a> {
    pub(crate) fn new(strings: &'a [String]) -> Self {
        let index = strings
            .iter()
            .enumerate()
            .map(|(index, value)| (value.as_str(), index as u64))
            .collect();
        Self { index }
    }

    pub(crate) fn id(&self, value: &str) -> Result<u64, EncodeError> {
        self.index
            .get(value)
            .copied()
            .ok_or_else(|| EncodeError::StringNotCollected(value.to_owned()))
    }
}

/// Decode-side string table.
pub(crate) struct StringTable {
    strings: Vec<String>,
}

impl StringTable {
    pub(crate) fn new(strings: Vec<String>) -> Self {
        Self { strings }
    }

    pub(crate) fn get(&self, index: u64) -> Result<&str, DecodeError> {
        let index = usize::try_from(index).map_err(|_| DecodeError::BadStringReference(index))?;
        self.strings
            .get(index)
            .map(String::as_str)
            .ok_or(DecodeError::BadStringReference(index as u64))
    }
}

const STRING_TABLE_RAW: u64 = 0;
const STRING_TABLE_TOKEN_DICTIONARY: u64 = 1;
const MAX_STRING_TOKENS: usize = 4095;
const MAX_TOKEN_ATOMS: usize = 250_000;

/// Writes the canonical string table.
///
/// The encoder deterministically chooses between the raw table and a shared
/// token-dictionary table, whichever is smaller. The dictionary is lossless
/// and uncompressed: strings expand to the exact original UTF-8 bytes, and
/// dictionary token IDs are bit-packed at a fixed width.
pub(crate) fn encode_string_table(
    strings: &[String],
    writer: &mut Writer,
) -> Result<(), EncodeError> {
    let raw = encode_raw_string_table(strings)?;
    if let Some(tokenized) = encode_tokenized_string_table(strings)?
        && tokenized.len() < raw.len()
    {
        writer.write_bytes(&tokenized);
    } else {
        writer.write_bytes(&raw);
    }
    Ok(())
}

fn encode_raw_string_table(strings: &[String]) -> Result<Vec<u8>, EncodeError> {
    if strings.len() > MAX_ITEMS {
        return Err(EncodeError::LimitExceeded("string table"));
    }
    let mut writer = Writer::new();
    writer.varint(STRING_TABLE_RAW);
    writer.length(strings.len(), "string table")?;
    for value in strings {
        writer.blob(value.as_bytes(), "string bytes")?;
    }
    Ok(writer.into_bytes())
}

#[derive(Debug, Clone)]
enum Element {
    Token(usize),
    Literal(Vec<u8>),
}

fn varint_len(value: u64) -> usize {
    let mut bytes = 1;
    let mut value = value >> 7;
    while value != 0 {
        bytes += 1;
        value >>= 7;
    }
    bytes
}

/// Number of bits needed for values in `0..symbols`; at least one bit so a
/// literal-only stream is still representable.
fn bit_width(symbols: usize) -> u8 {
    if symbols <= 1 {
        return 1;
    }
    let max_value = usize::BITS - (symbols - 1).leading_zeros();
    max_value as u8
}

/// Splits a UTF-8 string into deterministic lexical atoms without relying on
/// version-dependent Unicode classification tables: ASCII letter runs, single
/// ASCII digits, ASCII whitespace runs, and single other characters.
fn lexical_atoms(value: &str) -> Vec<&str> {
    let mut atoms = Vec::new();
    let mut chars = value.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let mut end = start + ch.len_utf8();
        if ch.is_ascii_alphabetic() {
            while let Some(&(next_index, next)) = chars.peek() {
                if next.is_ascii_alphabetic() {
                    chars.next();
                    end = next_index + next.len_utf8();
                } else {
                    break;
                }
            }
        } else if ch.is_ascii_digit() {
            // Single digit atom so repeated numeric templates share tokens.
        } else if ch.is_ascii_whitespace() {
            while let Some(&(next_index, next)) = chars.peek() {
                if next.is_ascii_whitespace() {
                    chars.next();
                    end = next_index + next.len_utf8();
                } else {
                    break;
                }
            }
        }
        atoms.push(&value[start..end]);
    }
    atoms
}

fn update_best(best: &mut Option<Vec<u8>>, candidate: Vec<u8>) {
    if best
        .as_ref()
        .is_none_or(|existing| candidate.len() < existing.len())
    {
        *best = Some(candidate);
    }
}

fn build_tokenized_bytes(
    strings: &[String],
    raw_token_bytes: &[&[u8]],
    pair_defs: &[(usize, usize)],
    sequences: &[Vec<Element>],
) -> Result<Vec<u8>, EncodeError> {
    let token_count = raw_token_bytes.len() + pair_defs.len();
    let bits = bit_width(token_count + 1);
    let literal_code = token_count as u32;
    let mut writer = Writer::new();
    writer.varint(STRING_TABLE_TOKEN_DICTIONARY);
    writer.length(strings.len(), "string table")?;
    writer.length(token_count, "string tokens")?;
    writer.length(raw_token_bytes.len(), "string token raw entries")?;
    for bytes in raw_token_bytes {
        writer.blob(bytes, "string token bytes")?;
    }
    for &(left, right) in pair_defs {
        writer.varint(left as u64);
        writer.varint(right as u64);
    }
    let mut bit_writer = BitWriter::new();
    let mut literal_writer = Writer::new();
    for sequence in sequences {
        writer.length(sequence.len(), "string tokens")?;
        for element in sequence {
            match element {
                Element::Token(token) => bit_writer.write(*token as u32, bits),
                Element::Literal(bytes) => {
                    bit_writer.write(literal_code, bits);
                    literal_writer.blob(bytes, "string literal")?;
                }
            }
        }
    }
    let bitstream = bit_writer.finish();
    writer.length(bitstream.len(), "string token bits")?;
    writer.write_bytes(&bitstream);
    writer.write_bytes(&literal_writer.into_bytes());
    Ok(writer.into_bytes())
}

fn encode_tokenized_string_table(strings: &[String]) -> Result<Option<Vec<u8>>, EncodeError> {
    if strings.len() > 100_000 {
        return Ok(None);
    }
    let mut atom_lists: Vec<Vec<&str>> = Vec::with_capacity(strings.len());
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    let mut total_atoms = 0usize;
    for value in strings {
        let atoms = lexical_atoms(value);
        total_atoms = total_atoms.saturating_add(atoms.len());
        for atom in &atoms {
            *counts.entry(atom).or_insert(0) += 1;
        }
        atom_lists.push(atoms);
    }
    if total_atoms > MAX_TOKEN_ATOMS || total_atoms == 0 {
        return Ok(None);
    }

    let mut raw_tokens: Vec<(&str, u64)> = counts
        .iter()
        .filter(|(_, count)| **count >= 2)
        .map(|(atom, count)| (*atom, *count))
        .collect();
    raw_tokens.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.as_bytes().cmp(b.0.as_bytes()))
    });
    if raw_tokens.len() > MAX_STRING_TOKENS {
        raw_tokens.truncate(MAX_STRING_TOKENS);
    }
    if raw_tokens.is_empty() {
        return Ok(None);
    }
    let raw_token_bytes: Vec<&[u8]> = raw_tokens.iter().map(|(atom, _)| atom.as_bytes()).collect();
    let token_of: BTreeMap<&str, usize> = raw_tokens
        .iter()
        .enumerate()
        .map(|(index, (atom, _))| (*atom, index))
        .collect();

    let mut sequences: Vec<Vec<Element>> = Vec::with_capacity(strings.len());
    for atoms in &atom_lists {
        let mut sequence: Vec<Element> = Vec::new();
        for atom in atoms {
            if let Some(&token) = token_of.get(atom) {
                sequence.push(Element::Token(token));
            } else if let Some(Element::Literal(literal)) = sequence.last_mut() {
                literal.extend_from_slice(atom.as_bytes());
            } else {
                sequence.push(Element::Literal(atom.as_bytes().to_vec()));
            }
        }
        sequences.push(sequence);
    }

    let mut pair_defs: Vec<(usize, usize)> = Vec::new();
    let mut best: Option<Vec<u8>> = None;
    let mut last_evaluated: Option<usize> = None;
    loop {
        let token_count = raw_token_bytes.len() + pair_defs.len();
        if (token_count + 1).is_power_of_two() && last_evaluated != Some(token_count) {
            update_best(
                &mut best,
                build_tokenized_bytes(strings, &raw_token_bytes, &pair_defs, &sequences)?,
            );
            last_evaluated = Some(token_count);
        }
        if token_count >= MAX_STRING_TOKENS {
            break;
        }
        let mut pair_counts: BTreeMap<(usize, usize), u64> = BTreeMap::new();
        for sequence in &sequences {
            let mut previous: Option<usize> = None;
            for element in sequence {
                match element {
                    Element::Token(token) => {
                        if let Some(prev) = previous {
                            *pair_counts.entry((prev, *token)).or_insert(0) += 1;
                        }
                        previous = Some(*token);
                    }
                    Element::Literal(_) => previous = None,
                }
            }
        }
        let Some((pair, count)) = pair_counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(pair, count)| (*pair, *count))
        else {
            break;
        };
        let (left, right) = pair;
        if count < 2 {
            break;
        }
        let new_id = token_count;
        let old_cost = varint_len(left as u64) + varint_len(right as u64);
        let new_cost = varint_len(new_id as u64);
        if count.saturating_mul(old_cost.saturating_sub(new_cost) as u64) <= old_cost as u64 {
            break;
        }
        pair_defs.push((left, right));
        for sequence in &mut sequences {
            let mut replaced: Vec<Element> = Vec::with_capacity(sequence.len());
            let mut index = 0usize;
            while index < sequence.len() {
                let merges = index + 1 < sequence.len()
                    && matches!(sequence[index], Element::Token(token) if token == left)
                    && matches!(sequence[index + 1], Element::Token(token) if token == right);
                if merges {
                    replaced.push(Element::Token(new_id));
                    index += 2;
                } else {
                    replaced.push(sequence[index].clone());
                    index += 1;
                }
            }
            *sequence = replaced;
        }
    }
    let token_count = raw_token_bytes.len() + pair_defs.len();
    if last_evaluated != Some(token_count) || best.is_none() {
        update_best(
            &mut best,
            build_tokenized_bytes(strings, &raw_token_bytes, &pair_defs, &sequences)?,
        );
    }
    Ok(best)
}

struct BitWriter {
    bytes: Vec<u8>,
    buffer: u64,
    buffered_bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            buffer: 0,
            buffered_bits: 0,
        }
    }

    fn write(&mut self, value: u32, bits: u8) {
        self.buffer |= (value as u64) << self.buffered_bits;
        self.buffered_bits += u32::from(bits);
        while self.buffered_bits >= 8 {
            self.bytes.push((self.buffer & 0xff) as u8);
            self.buffer >>= 8;
            self.buffered_bits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.buffered_bits > 0 {
            self.bytes.push((self.buffer & 0xff) as u8);
        }
        self.bytes
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    bit_position: usize,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            bit_position: 0,
        }
    }

    fn read(&mut self, bits: u8) -> Result<u32, DecodeError> {
        let mut value = 0u32;
        let mut remaining = u32::from(bits);
        let mut shift = 0u32;
        while remaining > 0 {
            let byte_index = self.bit_position / 8;
            let bit_index = self.bit_position % 8;
            let Some(&byte) = self.bytes.get(byte_index) else {
                return Err(DecodeError::UnexpectedEof);
            };
            let available = 8 - bit_index;
            let take = (remaining as usize).min(available);
            let mask = ((1u16 << take) - 1) as u8;
            let chunk = (byte >> bit_index) & mask;
            value |= u32::from(chunk) << shift;
            self.bit_position += take;
            remaining -= take as u32;
            shift += take as u32;
        }
        Ok(value)
    }
}

/// Decodes either string-table mode.
pub(crate) fn decode_string_table(reader: &mut Reader<'_>) -> Result<StringTable, DecodeError> {
    let mode = reader.varint()?;
    match mode {
        STRING_TABLE_RAW => decode_raw_string_table(reader),
        STRING_TABLE_TOKEN_DICTIONARY => decode_tokenized_string_table(reader),
        other => Err(DecodeError::UnknownEnumVariant {
            type_name: "string table mode",
            tag: other,
        }),
    }
}

fn read_utf8_blob<'a>(reader: &mut Reader<'a>, what: &'static str) -> Result<&'a str, DecodeError> {
    let len = reader.read_blob_len(what)?;
    let bytes = reader.read_bytes(len)?;
    std::str::from_utf8(bytes).map_err(|_| DecodeError::InvalidUtf8)
}

fn decode_raw_string_table(reader: &mut Reader<'_>) -> Result<StringTable, DecodeError> {
    let count = reader.read_len("string table")?;
    let mut strings = Vec::with_capacity(count);
    let mut previous: Option<String> = None;
    for _ in 0..count {
        let value = read_utf8_blob(reader, "string bytes")?.to_owned();
        if let Some(previous) = &previous
            && previous.as_str() >= value.as_str()
        {
            return Err(DecodeError::StringTableNotSorted);
        }
        previous = Some(value.clone());
        strings.push(value);
    }
    Ok(StringTable::new(strings))
}

fn decode_tokenized_string_table(reader: &mut Reader<'_>) -> Result<StringTable, DecodeError> {
    let string_count = reader.read_len("string table")?;
    let token_count = reader.read_len("string tokens")?;
    let raw_count = reader.read_len("string token raw entries")?;
    if raw_count > token_count {
        return Err(DecodeError::LimitExceeded("string tokens"));
    }
    let mut expanded_tokens: Vec<Vec<u8>> = Vec::with_capacity(token_count);
    let mut total_expanded: usize = 0;
    for _ in 0..raw_count {
        let value = read_utf8_blob(reader, "string token bytes")?;
        let owned = value.as_bytes().to_vec();
        total_expanded = total_expanded
            .checked_add(owned.len())
            .filter(|total| *total <= MAX_BLOB_BYTES)
            .ok_or(DecodeError::LimitExceeded("string token expansion"))?;
        expanded_tokens.push(owned);
    }
    for token_index in raw_count..token_count {
        let left = reader.varint()?;
        let right = reader.varint()?;
        let left = usize::try_from(left)
            .ok()
            .filter(|index| *index < token_index)
            .ok_or(DecodeError::BadReference {
                table: "string token",
                index: left,
            })?;
        let right = usize::try_from(right)
            .ok()
            .filter(|index| *index < token_index)
            .ok_or(DecodeError::BadReference {
                table: "string token",
                index: right,
            })?;
        let new_len = expanded_tokens[left]
            .len()
            .checked_add(expanded_tokens[right].len())
            .filter(|len| *len <= MAX_BLOB_BYTES)
            .ok_or(DecodeError::LimitExceeded("string token expansion"))?;
        total_expanded = total_expanded
            .checked_add(new_len)
            .filter(|total| *total <= MAX_BLOB_BYTES)
            .ok_or(DecodeError::LimitExceeded("string token expansion"))?;
        let mut bytes = Vec::with_capacity(new_len);
        bytes.extend_from_slice(&expanded_tokens[left]);
        bytes.extend_from_slice(&expanded_tokens[right]);
        expanded_tokens.push(bytes);
    }

    let mut counts: Vec<usize> = Vec::with_capacity(string_count);
    for _ in 0..string_count {
        counts.push(reader.read_len("string tokens")?);
    }
    let bitstream_len = reader.read_blob_len("string token bits")?;
    let bitstream = reader.read_bytes(bitstream_len)?;
    let mut bit_reader = BitReader::new(bitstream);
    let bits = bit_width(token_count + 1);
    let literal_code = token_count as u64;

    let mut strings = Vec::with_capacity(string_count);
    let mut total_string_bytes: usize = 0;
    let mut previous: Option<String> = None;
    for element_count in counts {
        let mut bytes: Vec<u8> = Vec::new();
        for _ in 0..element_count {
            let code = u64::from(bit_reader.read(bits)?);
            if code < literal_code {
                let token =
                    expanded_tokens
                        .get(code as usize)
                        .ok_or(DecodeError::BadReference {
                            table: "string token",
                            index: code,
                        })?;
                bytes.extend_from_slice(token);
            } else if code == literal_code {
                let literal = read_utf8_blob(reader, "string literal")?;
                bytes.extend_from_slice(literal.as_bytes());
            } else {
                return Err(DecodeError::BadReference {
                    table: "string token",
                    index: code,
                });
            }
            if bytes.len() > MAX_BLOB_BYTES {
                return Err(DecodeError::LimitExceeded("string table expansion"));
            }
        }
        total_string_bytes = total_string_bytes
            .checked_add(bytes.len())
            .filter(|total| *total <= MAX_BLOB_BYTES)
            .ok_or(DecodeError::LimitExceeded("string table expansion"))?;
        let value = String::from_utf8(bytes).map_err(|_| DecodeError::InvalidUtf8)?;
        if let Some(previous) = &previous
            && previous.as_str() >= value.as_str()
        {
            return Err(DecodeError::StringTableNotSorted);
        }
        previous = Some(value.clone());
        strings.push(value);
    }
    Ok(StringTable::new(strings))
}
