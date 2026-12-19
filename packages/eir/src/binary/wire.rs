//! Binary `Wire` trait and implementations for model value types.
//!
//! Tables and the node tree itself are encoded in `binary/mod.rs`; everything
//! that fits in a self-contained value is encoded here.

use super::reader::Reader;
use super::tables::{StringIndex, StringTable};
use super::writer::Writer;
use crate::model::condition::{
    Condition, ContainerFeature, ContainerQuery, MediaFeature, MediaQuery,
};
use crate::model::custom::{GalleryItem, TableCell, TableColumn, TableRow};
use crate::model::geometry::{
    AspectRatio, Color, Corners, Dimension, Edges, Fixed256, FontWeight, Length, Position2D, Size2D,
};
use crate::model::image::{ImageNode, ImageRendering, ObjectFit};
use crate::model::meta::{
    Accessibility, Control, ControlKind, ControlOption, Interaction, NodeMeta,
};
use crate::model::style::{
    BackgroundSize, FontFamily, GridLine, GridPlacement, GridTrack, LineHeight, TextDecoration,
    VerticalAlign,
};
use crate::{DecodeError, EncodeError};

pub(crate) trait Wire: Sized {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError>;

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError>;
}

impl Wire for bool {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.write_byte(u8::from(*self));
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        reader.bool()
    }
}

impl Wire for u8 {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.write_byte(*self);
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        reader.read_byte()
    }
}

impl Wire for u16 {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.varint(u64::from(*self));
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        let value = reader.varint()?;
        u16::try_from(value).map_err(|_| DecodeError::IntegerOverflow("u16"))
    }
}

impl Wire for u32 {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.varint(u64::from(*self));
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        let value = reader.varint()?;
        u32::try_from(value).map_err(|_| DecodeError::IntegerOverflow("u32"))
    }
}

impl Wire for i16 {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.zigzag_i32(i32::from(*self));
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        let value = reader.zigzag_i32()?;
        i16::try_from(value).map_err(|_| DecodeError::IntegerOverflow("i16"))
    }
}

impl Wire for i32 {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.zigzag_i32(*self);
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        reader.zigzag_i32()
    }
}

impl Wire for Fixed256 {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.zigzag_i32(self.raw());
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self::new(reader.zigzag_i32()?))
    }
}

impl Wire for String {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        writer.varint(strings.id(self)?);
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let id = reader.varint()?;
        Ok(strings.get(id)?.to_owned())
    }
}

impl<T: Wire> Wire for Option<T> {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            None => writer.write_byte(0),
            Some(value) => {
                writer.write_byte(1);
                value.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        if reader.presence()? {
            Ok(Some(T::decode(reader, strings)?))
        } else {
            Ok(None)
        }
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        writer.length(self.len(), "list")?;
        for item in self {
            item.encode(writer, strings)?;
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let count = reader.read_len("list")?;
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(T::decode(reader, strings)?);
        }
        Ok(items)
    }
}

impl<T: Wire> Wire for Box<T> {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        T::encode(self, writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Box::new(T::decode(reader, strings)?))
    }
}

impl<T: Wire> Wire for Edges<T> {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.top.encode(writer, strings)?;
        self.right.encode(writer, strings)?;
        self.bottom.encode(writer, strings)?;
        self.left.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            top: T::decode(reader, strings)?,
            right: T::decode(reader, strings)?,
            bottom: T::decode(reader, strings)?,
            left: T::decode(reader, strings)?,
        })
    }
}

impl<T: Wire> Wire for Corners<T> {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.top_left.encode(writer, strings)?;
        self.top_right.encode(writer, strings)?;
        self.bottom_right.encode(writer, strings)?;
        self.bottom_left.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            top_left: T::decode(reader, strings)?,
            top_right: T::decode(reader, strings)?,
            bottom_right: T::decode(reader, strings)?,
            bottom_left: T::decode(reader, strings)?,
        })
    }
}

impl Wire for Color {
    fn encode(&self, writer: &mut Writer, _strings: &StringIndex) -> Result<(), EncodeError> {
        writer.write_byte(self.r);
        writer.write_byte(self.g);
        writer.write_byte(self.b);
        writer.write_byte(self.a);
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, _strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            r: reader.read_byte()?,
            g: reader.read_byte()?,
            b: reader.read_byte()?,
            a: reader.read_byte()?,
        })
    }
}

impl Wire for FontWeight {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.0.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self(u16::decode(reader, strings)?))
    }
}

impl Wire for Size2D {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.width.encode(writer, strings)?;
        self.height.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            width: Fixed256::decode(reader, strings)?,
            height: Fixed256::decode(reader, strings)?,
        })
    }
}

impl Wire for AspectRatio {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.width.encode(writer, strings)?;
        self.height.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            width: u32::decode(reader, strings)?,
            height: u32::decode(reader, strings)?,
        })
    }
}

impl Wire for Position2D {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.x.encode(writer, strings)?;
        self.y.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            x: Length::decode(reader, strings)?,
            y: Length::decode(reader, strings)?,
        })
    }
}

impl Wire for TextDecoration {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        let mut flags = 0u64;
        if self.underline {
            flags |= 1 << 0;
        }
        if self.overline {
            flags |= 1 << 1;
        }
        if self.line_through {
            flags |= 1 << 2;
        }
        if self.color.is_some() {
            flags |= 1 << 3;
        }
        writer.varint(flags);
        if let Some(color) = self.color {
            color.encode(writer, strings)?;
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let flags = reader.varint()?;
        if flags & !0b1111 != 0 {
            return Err(DecodeError::UnknownFlags {
                context: "text decoration",
                flags,
            });
        }
        Ok(Self {
            underline: flags & 1 != 0,
            overline: flags & 2 != 0,
            line_through: flags & 4 != 0,
            color: if flags & 8 != 0 {
                Some(Color::decode(reader, strings)?)
            } else {
                None
            },
        })
    }
}

impl Wire for GridLine {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.start.encode(writer, strings)?;
        self.end.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            start: GridPlacement::decode(reader, strings)?,
            end: GridPlacement::decode(reader, strings)?,
        })
    }
}

impl Wire for Length {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        let tag = match self {
            Self::Px(_) => 0,
            Self::Percent(_) => 1,
            Self::Em(_) => 2,
            Self::Rem(_) => 3,
            Self::Ch(_) => 4,
            Self::Vw(_) => 5,
            Self::Vh(_) => 6,
            Self::Vmin(_) => 7,
            Self::Vmax(_) => 8,
        };
        writer.varint(tag);
        let value = match self {
            Self::Px(value)
            | Self::Percent(value)
            | Self::Em(value)
            | Self::Rem(value)
            | Self::Ch(value)
            | Self::Vw(value)
            | Self::Vh(value)
            | Self::Vmin(value)
            | Self::Vmax(value) => value,
        };
        value.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let tag = reader.varint()?;
        let value = Fixed256::decode(reader, strings)?;
        match tag {
            0 => Ok(Self::Px(value)),
            1 => Ok(Self::Percent(value)),
            2 => Ok(Self::Em(value)),
            3 => Ok(Self::Rem(value)),
            4 => Ok(Self::Ch(value)),
            5 => Ok(Self::Vw(value)),
            6 => Ok(Self::Vh(value)),
            7 => Ok(Self::Vmin(value)),
            8 => Ok(Self::Vmax(value)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "Length",
                tag,
            }),
        }
    }
}

impl Wire for Dimension {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Auto => writer.varint(0),
            Self::Length(length) => {
                writer.varint(1);
                length.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Auto),
            1 => Ok(Self::Length(Length::decode(reader, strings)?)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "Dimension",
                tag,
            }),
        }
    }
}

impl Wire for LineHeight {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Normal => writer.varint(0),
            Self::Number(value) => {
                writer.varint(1);
                value.encode(writer, strings)?;
            }
            Self::Length(length) => {
                writer.varint(2);
                length.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Normal),
            1 => Ok(Self::Number(Fixed256::decode(reader, strings)?)),
            2 => Ok(Self::Length(Length::decode(reader, strings)?)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "LineHeight",
                tag,
            }),
        }
    }
}

impl Wire for VerticalAlign {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Baseline => writer.varint(0),
            Self::Top => writer.varint(1),
            Self::Middle => writer.varint(2),
            Self::Bottom => writer.varint(3),
            Self::TextTop => writer.varint(4),
            Self::TextBottom => writer.varint(5),
            Self::Sub => writer.varint(6),
            Self::Super => writer.varint(7),
            Self::Length(length) => {
                writer.varint(8);
                length.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Baseline),
            1 => Ok(Self::Top),
            2 => Ok(Self::Middle),
            3 => Ok(Self::Bottom),
            4 => Ok(Self::TextTop),
            5 => Ok(Self::TextBottom),
            6 => Ok(Self::Sub),
            7 => Ok(Self::Super),
            8 => Ok(Self::Length(Length::decode(reader, strings)?)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "VerticalAlign",
                tag,
            }),
        }
    }
}

impl Wire for GridTrack {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Fixed(length) => {
                writer.varint(0);
                length.encode(writer, strings)?;
            }
            Self::Auto => writer.varint(1),
            Self::MinContent => writer.varint(2),
            Self::MaxContent => writer.varint(3),
            Self::Fr(fraction) => {
                writer.varint(4);
                fraction.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Fixed(Length::decode(reader, strings)?)),
            1 => Ok(Self::Auto),
            2 => Ok(Self::MinContent),
            3 => Ok(Self::MaxContent),
            4 => Ok(Self::Fr(Fixed256::decode(reader, strings)?)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "GridTrack",
                tag,
            }),
        }
    }
}

impl Wire for GridPlacement {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Auto => writer.varint(0),
            Self::Line(line) => {
                writer.varint(1);
                line.encode(writer, strings)?;
            }
            Self::Span(span) => {
                writer.varint(2);
                span.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Auto),
            1 => Ok(Self::Line(i16::decode(reader, strings)?)),
            2 => Ok(Self::Span(u16::decode(reader, strings)?)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "GridPlacement",
                tag,
            }),
        }
    }
}

impl Wire for FontFamily {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Named(name) => {
                writer.varint(0);
                name.encode(writer, strings)?;
            }
            Self::Generic(family) => {
                writer.varint(1);
                family.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Named(String::decode(reader, strings)?)),
            1 => Ok(Self::Generic(
                crate::model::style::GenericFontFamily::decode(reader, strings)?,
            )),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "FontFamily",
                tag,
            }),
        }
    }
}

impl Wire for BackgroundSize {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Auto => writer.varint(0),
            Self::Cover => writer.varint(1),
            Self::Contain => writer.varint(2),
            Self::Explicit { width, height } => {
                writer.varint(3);
                width.encode(writer, strings)?;
                height.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Auto),
            1 => Ok(Self::Cover),
            2 => Ok(Self::Contain),
            3 => Ok(Self::Explicit {
                width: Length::decode(reader, strings)?,
                height: Length::decode(reader, strings)?,
            }),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "BackgroundSize",
                tag,
            }),
        }
    }
}

impl Wire for MediaQuery {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.media_type.encode(writer, strings)?;
        self.features.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            media_type: Option::<crate::model::condition::MediaType>::decode(reader, strings)?,
            features: Vec::<MediaFeature>::decode(reader, strings)?,
        })
    }
}

impl Wire for MediaFeature {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Width { op, value } => {
                writer.varint(0);
                op.encode(writer, strings)?;
                value.encode(writer, strings)?;
            }
            Self::Height { op, value } => {
                writer.varint(1);
                op.encode(writer, strings)?;
                value.encode(writer, strings)?;
            }
            Self::AspectRatio { op, ratio } => {
                writer.varint(2);
                op.encode(writer, strings)?;
                ratio.encode(writer, strings)?;
            }
            Self::Orientation { orientation } => {
                writer.varint(3);
                orientation.encode(writer, strings)?;
            }
            Self::Resolution { op, dppx } => {
                writer.varint(4);
                op.encode(writer, strings)?;
                dppx.encode(writer, strings)?;
            }
            Self::PrefersColorScheme { scheme } => {
                writer.varint(5);
                scheme.encode(writer, strings)?;
            }
            Self::PrefersReducedMotion { preference } => {
                writer.varint(6);
                preference.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Width {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                value: Fixed256::decode(reader, strings)?,
            }),
            1 => Ok(Self::Height {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                value: Fixed256::decode(reader, strings)?,
            }),
            2 => Ok(Self::AspectRatio {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                ratio: AspectRatio::decode(reader, strings)?,
            }),
            3 => Ok(Self::Orientation {
                orientation: crate::model::condition::Orientation::decode(reader, strings)?,
            }),
            4 => Ok(Self::Resolution {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                dppx: Fixed256::decode(reader, strings)?,
            }),
            5 => Ok(Self::PrefersColorScheme {
                scheme: crate::model::condition::PreferredColorScheme::decode(reader, strings)?,
            }),
            6 => Ok(Self::PrefersReducedMotion {
                preference: crate::model::condition::ReducedMotionPreference::decode(
                    reader, strings,
                )?,
            }),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "MediaFeature",
                tag,
            }),
        }
    }
}

impl Wire for ContainerQuery {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.name.encode(writer, strings)?;
        self.features.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            name: Option::<String>::decode(reader, strings)?,
            features: Vec::<ContainerFeature>::decode(reader, strings)?,
        })
    }
}

impl Wire for ContainerFeature {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Width { op, value } => {
                writer.varint(0);
                op.encode(writer, strings)?;
                value.encode(writer, strings)?;
            }
            Self::Height { op, value } => {
                writer.varint(1);
                op.encode(writer, strings)?;
                value.encode(writer, strings)?;
            }
            Self::InlineSize { op, value } => {
                writer.varint(2);
                op.encode(writer, strings)?;
                value.encode(writer, strings)?;
            }
            Self::BlockSize { op, value } => {
                writer.varint(3);
                op.encode(writer, strings)?;
                value.encode(writer, strings)?;
            }
            Self::AspectRatio { op, ratio } => {
                writer.varint(4);
                op.encode(writer, strings)?;
                ratio.encode(writer, strings)?;
            }
            Self::Orientation { orientation } => {
                writer.varint(5);
                orientation.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Width {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                value: Length::decode(reader, strings)?,
            }),
            1 => Ok(Self::Height {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                value: Length::decode(reader, strings)?,
            }),
            2 => Ok(Self::InlineSize {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                value: Length::decode(reader, strings)?,
            }),
            3 => Ok(Self::BlockSize {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                value: Length::decode(reader, strings)?,
            }),
            4 => Ok(Self::AspectRatio {
                op: crate::model::condition::CompareOp::decode(reader, strings)?,
                ratio: AspectRatio::decode(reader, strings)?,
            }),
            5 => Ok(Self::Orientation {
                orientation: crate::model::condition::Orientation::decode(reader, strings)?,
            }),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "ContainerFeature",
                tag,
            }),
        }
    }
}

impl Wire for Condition {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Always => writer.varint(0),
            Self::Not(condition) => {
                writer.varint(1);
                condition.encode(writer, strings)?;
            }
            Self::All(conditions) => {
                writer.varint(2);
                conditions.encode(writer, strings)?;
            }
            Self::Any(conditions) => {
                writer.varint(3);
                conditions.encode(writer, strings)?;
            }
            Self::Media(query) => {
                writer.varint(4);
                query.encode(writer, strings)?;
            }
            Self::Container(query) => {
                writer.varint(5);
                query.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        reader.nested(|reader| match reader.varint()? {
            0 => Ok(Self::Always),
            1 => Ok(Self::Not(Box::new(Condition::decode(reader, strings)?))),
            2 => Ok(Self::All(Vec::<Condition>::decode(reader, strings)?)),
            3 => Ok(Self::Any(Vec::<Condition>::decode(reader, strings)?)),
            4 => Ok(Self::Media(MediaQuery::decode(reader, strings)?)),
            5 => Ok(Self::Container(ContainerQuery::decode(reader, strings)?)),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "Condition",
                tag,
            }),
        })
    }
}

impl Wire for ControlOption {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.label.encode(writer, strings)?;
        self.value.encode(writer, strings)?;
        self.selected.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            label: String::decode(reader, strings)?,
            value: String::decode(reader, strings)?,
            selected: bool::decode(reader, strings)?,
        })
    }
}

impl Wire for Control {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        writer.varint(u64::from(self.kind.tag()));
        let mut flags = 0u64;
        if self.name.is_some() {
            flags |= 1 << 0;
        }
        if self.initial_value.is_some() {
            flags |= 1 << 1;
        }
        if self.placeholder.is_some() {
            flags |= 1 << 2;
        }
        if self.checked {
            flags |= 1 << 3;
        }
        if self.disabled {
            flags |= 1 << 4;
        }
        if self.read_only {
            flags |= 1 << 5;
        }
        if self.required {
            flags |= 1 << 6;
        }
        if !self.options.is_empty() {
            flags |= 1 << 7;
        }
        writer.varint(flags);
        if let Some(name) = &self.name {
            name.encode(writer, strings)?;
        }
        if let Some(value) = &self.initial_value {
            value.encode(writer, strings)?;
        }
        if let Some(placeholder) = &self.placeholder {
            placeholder.encode(writer, strings)?;
        }
        if !self.options.is_empty() {
            self.options.encode(writer, strings)?;
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let kind_tag = reader.varint()?;
        let kind = ControlKind::from_tag(kind_tag).ok_or(DecodeError::UnknownEnumVariant {
            type_name: "ControlKind",
            tag: kind_tag,
        })?;
        let flags = reader.varint()?;
        if flags & !0xff != 0 {
            return Err(DecodeError::UnknownFlags {
                context: "control",
                flags,
            });
        }
        Ok(Self {
            kind,
            name: if flags & 1 != 0 {
                Some(String::decode(reader, strings)?)
            } else {
                None
            },
            initial_value: if flags & 2 != 0 {
                Some(String::decode(reader, strings)?)
            } else {
                None
            },
            placeholder: if flags & 4 != 0 {
                Some(String::decode(reader, strings)?)
            } else {
                None
            },
            checked: flags & 8 != 0,
            disabled: flags & 16 != 0,
            read_only: flags & 32 != 0,
            required: flags & 64 != 0,
            options: if flags & 128 != 0 {
                Vec::<ControlOption>::decode(reader, strings)?
            } else {
                Vec::new()
            },
        })
    }
}

impl Wire for Interaction {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        match self {
            Self::Link { href } => {
                writer.varint(0);
                href.encode(writer, strings)?;
            }
            Self::Control { control } => {
                writer.varint(1);
                control.encode(writer, strings)?;
            }
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        match reader.varint()? {
            0 => Ok(Self::Link {
                href: String::decode(reader, strings)?,
            }),
            1 => Ok(Self::Control {
                control: Control::decode(reader, strings)?,
            }),
            tag => Err(DecodeError::UnknownEnumVariant {
                type_name: "Interaction",
                tag,
            }),
        }
    }
}

impl Wire for NodeMeta {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        let accessibility = &self.accessibility;
        let mut flags = 0u64;
        if accessibility.role.is_some() {
            flags |= 1 << 0;
        }
        if accessibility.label.is_some() {
            flags |= 1 << 1;
        }
        if accessibility.description.is_some() {
            flags |= 1 << 2;
        }
        if accessibility.hidden {
            flags |= 1 << 3;
        }
        if self.anchor.is_some() {
            flags |= 1 << 4;
        }
        if self.interaction.is_some() {
            flags |= 1 << 5;
        }
        writer.varint(flags);
        if let Some(role) = &accessibility.role {
            role.encode(writer, strings)?;
        }
        if let Some(label) = &accessibility.label {
            label.encode(writer, strings)?;
        }
        if let Some(description) = &accessibility.description {
            description.encode(writer, strings)?;
        }
        if let Some(anchor) = &self.anchor {
            anchor.encode(writer, strings)?;
        }
        if let Some(interaction) = &self.interaction {
            interaction.encode(writer, strings)?;
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let flags = reader.varint()?;
        if flags & !0x3f != 0 {
            return Err(DecodeError::UnknownFlags {
                context: "node metadata",
                flags,
            });
        }
        Ok(Self {
            accessibility: Accessibility {
                role: if flags & 1 != 0 {
                    Some(String::decode(reader, strings)?)
                } else {
                    None
                },
                label: if flags & 2 != 0 {
                    Some(String::decode(reader, strings)?)
                } else {
                    None
                },
                description: if flags & 4 != 0 {
                    Some(String::decode(reader, strings)?)
                } else {
                    None
                },
                hidden: flags & 8 != 0,
            },
            anchor: if flags & 16 != 0 {
                Some(String::decode(reader, strings)?)
            } else {
                None
            },
            interaction: if flags & 32 != 0 {
                Some(Interaction::decode(reader, strings)?)
            } else {
                None
            },
        })
    }
}

impl Wire for ImageNode {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.source.encode(writer, strings)?;
        let mut flags = 0u64;
        if !self.alt.is_empty() {
            flags |= 1 << 0;
        }
        if self.intrinsic_size.is_some() {
            flags |= 1 << 1;
        }
        if self.object_fit != ObjectFit::Fill {
            flags |= 1 << 2;
        }
        if self.object_position != Position2D::center() {
            flags |= 1 << 3;
        }
        if self.image_rendering != ImageRendering::Auto {
            flags |= 1 << 4;
        }
        writer.varint(flags);
        if !self.alt.is_empty() {
            self.alt.encode(writer, strings)?;
        }
        if let Some(size) = &self.intrinsic_size {
            size.encode(writer, strings)?;
        }
        if self.object_fit != ObjectFit::Fill {
            self.object_fit.encode(writer, strings)?;
        }
        if self.object_position != Position2D::center() {
            self.object_position.encode(writer, strings)?;
        }
        if self.image_rendering != ImageRendering::Auto {
            self.image_rendering.encode(writer, strings)?;
        }
        Ok(())
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        let source = String::decode(reader, strings)?;
        let flags = reader.varint()?;
        if flags & !0x1f != 0 {
            return Err(DecodeError::UnknownFlags {
                context: "image node",
                flags,
            });
        }
        Ok(Self {
            source,
            alt: if flags & 1 != 0 {
                String::decode(reader, strings)?
            } else {
                String::new()
            },
            intrinsic_size: if flags & 2 != 0 {
                Some(Size2D::decode(reader, strings)?)
            } else {
                None
            },
            object_fit: if flags & 4 != 0 {
                ObjectFit::decode(reader, strings)?
            } else {
                ObjectFit::Fill
            },
            object_position: if flags & 8 != 0 {
                Position2D::decode(reader, strings)?
            } else {
                Position2D::center()
            },
            image_rendering: if flags & 16 != 0 {
                ImageRendering::decode(reader, strings)?
            } else {
                ImageRendering::Auto
            },
        })
    }
}

impl Wire for GalleryItem {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.image.encode(writer, strings)?;
        self.caption.encode(writer, strings)?;
        self.link.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            image: ImageNode::decode(reader, strings)?,
            caption: Option::<String>::decode(reader, strings)?,
            link: Option::<String>::decode(reader, strings)?,
        })
    }
}

impl Wire for TableColumn {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.header.encode(writer, strings)?;
        self.width.encode(writer, strings)?;
        self.align.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            header: String::decode(reader, strings)?,
            width: Option::<Length>::decode(reader, strings)?,
            align: crate::model::style::TextAlign::decode(reader, strings)?,
        })
    }
}

impl Wire for TableCell {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.text.encode(writer, strings)?;
        self.colspan.encode(writer, strings)?;
        self.rowspan.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            text: String::decode(reader, strings)?,
            colspan: u16::decode(reader, strings)?,
            rowspan: u16::decode(reader, strings)?,
        })
    }
}

impl Wire for TableRow {
    fn encode(&self, writer: &mut Writer, strings: &StringIndex) -> Result<(), EncodeError> {
        self.cells.encode(writer, strings)
    }

    fn decode(reader: &mut Reader<'_>, strings: &StringTable) -> Result<Self, DecodeError> {
        Ok(Self {
            cells: Vec::<TableCell>::decode(reader, strings)?,
        })
    }
}
