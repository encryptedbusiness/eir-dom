use std::fmt;

/// A structural invariant of an [`crate::EirDocument`] was violated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    /// A custom widget payload does not match its `type_id` and schema version.
    WidgetPayloadMismatch {
        type_id: String,
        schema_version: u32,
    },
    /// A gallery widget declared zero columns.
    InvalidGalleryColumns(u16),
    /// A table widget declared more header rows than total rows.
    TableHeaderRowsOutOfRange {
        header_row_count: u16,
        row_count: usize,
    },
    /// A table cell used a zero colspan or rowspan.
    InvalidTableCellSpan { row: usize, cell: usize, span: u16 },
    /// An aspect ratio had a zero numerator or denominator.
    InvalidAspectRatio { width: u32, height: u32 },
    /// An opacity value fell outside `0..=256` (0..=1 in 1/256 units).
    InvalidOpacity(i32),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WidgetPayloadMismatch {
                type_id,
                schema_version,
            } => write!(
                f,
                "custom widget payload does not match type `{type_id}` schema version {schema_version}"
            ),
            Self::InvalidGalleryColumns(columns) => {
                write!(
                    f,
                    "gallery widget has {columns} columns; expected at least 1"
                )
            }
            Self::TableHeaderRowsOutOfRange {
                header_row_count,
                row_count,
            } => write!(
                f,
                "table widget has {header_row_count} header rows but only {row_count} rows"
            ),
            Self::InvalidTableCellSpan { row, cell, span } => write!(
                f,
                "table cell at row {row}, cell {cell} has invalid zero span ({span})"
            ),
            Self::InvalidAspectRatio { width, height } => {
                write!(f, "aspect ratio {width}:{height} must have non-zero sides")
            }
            Self::InvalidOpacity(opacity) => {
                write!(
                    f,
                    "opacity {opacity} is outside the 0..=256 fixed-point range"
                )
            }
        }
    }
}

impl std::error::Error for ValidationError {}

/// Errors returned while encoding a document into canonical binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// The document failed model validation.
    InvalidDocument(ValidationError),
    /// A string was not present in the collected string table. This indicates
    /// an internal collection bug, never malformed user input.
    StringNotCollected(String),
    /// A length could not be represented or exceeded a format limit.
    LimitExceeded(&'static str),
    /// An internal table collection invariant was broken.
    Internal(&'static str),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDocument(error) => write!(f, "invalid EIR document: {error}"),
            Self::StringNotCollected(value) => {
                write!(
                    f,
                    "string was not collected for the string table: {value:?}"
                )
            }
            Self::LimitExceeded(what) => write!(f, "EIR encoding limit exceeded: {what}"),
            Self::Internal(what) => write!(f, "EIR encoder internal error: {what}"),
        }
    }
}

impl std::error::Error for EncodeError {}

/// Errors returned while decoding canonical binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The input ended before the current value was complete.
    UnexpectedEof,
    /// A node requested an inherited style without a parent node.
    InvalidStyleInheritance,
    /// The four-byte magic did not match `EIR\0`.
    InvalidMagic([u8; 4]),
    /// The major format version is not supported by this decoder.
    UnsupportedVersion(u16),
    /// A varint was malformed or overflowed 64 bits.
    InvalidVarint,
    /// A varint used redundant continuation bytes.
    NonMinimalVarint,
    /// A count, index, or blob exceeded a decoder safety limit.
    LimitExceeded(&'static str),
    /// A byte that must be a boolean (`0` or `1`) had another value.
    InvalidBool(u8),
    /// An optional presence byte was neither `0` nor `1`.
    InvalidPresence(u8),
    /// A flag word contained bits not defined by this format version.
    UnknownFlags { context: &'static str, flags: u64 },
    /// A string table entry was not valid UTF-8.
    InvalidUtf8,
    /// String table entries were not strictly sorted and unique.
    StringTableNotSorted,
    /// A string table reference was out of bounds.
    BadStringReference(u64),
    /// A fieldless enum tag was out of range.
    UnknownEnumVariant { type_name: &'static str, tag: u64 },
    /// An integer did not fit in its destination type.
    IntegerOverflow(&'static str),
    /// A style property tag was out of range.
    UnknownStyleProperty(u64),
    /// A style table entry repeated or reordered a property tag.
    NonCanonicalStyleOrder(u64),
    /// A node kind tag was out of range.
    UnknownNodeKind(u64),
    /// A table reference was out of bounds.
    BadReference { table: &'static str, index: u64 },
    /// Recursive structures exceeded the nesting limit.
    RecursionLimit,
    /// Bytes remained after the root node was decoded.
    TrailingBytes,
    /// The decoded document failed model validation.
    InvalidDocument(ValidationError),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of EIR input"),
            Self::InvalidStyleInheritance => {
                write!(f, "inherited style requested without a parent node")
            }
            Self::InvalidMagic(bytes) => write!(f, "invalid EIR magic: {bytes:02x?}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported EIR format version {version}")
            }
            Self::InvalidVarint => write!(f, "invalid varint"),
            Self::NonMinimalVarint => write!(f, "non-minimal varint"),
            Self::LimitExceeded(what) => write!(f, "EIR decoder limit exceeded: {what}"),
            Self::InvalidBool(byte) => write!(f, "invalid boolean byte {byte}"),
            Self::InvalidPresence(byte) => write!(f, "invalid optional presence byte {byte}"),
            Self::UnknownFlags { context, flags } => {
                write!(f, "unknown flags {flags:#x} in {context}")
            }
            Self::InvalidUtf8 => write!(f, "string table contains invalid UTF-8"),
            Self::StringTableNotSorted => write!(f, "string table is not strictly sorted"),
            Self::BadStringReference(index) => {
                write!(f, "string table reference {index} is out of bounds")
            }
            Self::UnknownEnumVariant { type_name, tag } => {
                write!(f, "unknown {type_name} variant tag {tag}")
            }
            Self::IntegerOverflow(what) => write!(f, "integer out of range for {what}"),
            Self::UnknownStyleProperty(tag) => write!(f, "unknown style property tag {tag}"),
            Self::NonCanonicalStyleOrder(tag) => {
                write!(
                    f,
                    "style properties must be strictly ordered; saw tag {tag}"
                )
            }
            Self::UnknownNodeKind(tag) => write!(f, "unknown node kind tag {tag}"),
            Self::BadReference { table, index } => {
                write!(f, "{table} table reference {index} is out of bounds")
            }
            Self::RecursionLimit => write!(f, "EIR nesting exceeds the decoder recursion limit"),
            Self::TrailingBytes => write!(f, "trailing bytes after EIR document"),
            Self::InvalidDocument(error) => write!(f, "invalid EIR document: {error}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Errors returned by the canonical JSON mirror.
#[derive(Debug)]
pub enum JsonError {
    Serialize(serde_json::Error),
    Parse(serde_json::Error),
    Validation(ValidationError),
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serialize(error) => write!(f, "failed to serialize EIR JSON: {error}"),
            Self::Parse(error) => write!(f, "failed to parse EIR JSON: {error}"),
            Self::Validation(error) => write!(f, "invalid EIR document: {error}"),
        }
    }
}

impl std::error::Error for JsonError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Serialize(error) | Self::Parse(error) => Some(error),
            Self::Validation(error) => Some(error),
        }
    }
}
