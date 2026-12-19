//! Internal macro helpers.

/// Defines a fieldless enum with stable declaration-order binary tags,
/// snake_case JSON strings, and an `ALL` slice for exhaustive tests.
macro_rules! fieldless_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $(#[$first_meta:meta])*
            $first:ident
            $(
                ,
                $(#[$variant_meta:meta])*
                $variant:ident
            )*
            $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            Hash,
            Default,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(rename_all = "snake_case")]
        #[repr(u32)]
        pub enum $name {
            $(#[$first_meta])*
            #[default]
            $first
            $(
                ,
                $(#[$variant_meta])*
                $variant
            )*
        }

        impl $name {
            /// Every variant of this enum, in declaration (wire tag) order.
            pub const ALL: &'static [Self] = &[
                Self::$first
                $(
                    , Self::$variant
                )*
            ];

            pub(crate) const fn tag(self) -> u32 {
                self as u32
            }

            pub(crate) fn from_tag(tag: u64) -> Option<Self> {
                usize::try_from(tag)
                    .ok()
                    .and_then(|index| Self::ALL.get(index).copied())
            }
        }

        impl $crate::binary::wire::Wire for $name {
            fn encode(
                &self,
                writer: &mut $crate::binary::writer::Writer,
                _strings: &$crate::binary::tables::StringIndex,
            ) -> Result<(), $crate::EncodeError> {
                writer.varint(u64::from(self.tag()));
                Ok(())
            }

            fn decode(
                reader: &mut $crate::binary::reader::Reader<'_>,
                _strings: &$crate::binary::tables::StringTable,
            ) -> Result<Self, $crate::DecodeError> {
                let tag = reader.varint()?;
                Self::from_tag(tag).ok_or($crate::DecodeError::UnknownEnumVariant {
                    type_name: stringify!($name),
                    tag,
                })
            }
        }
    };
}

/// Defines the resolved `Style` struct and the matching sparse
/// `StyleProperty` declaration type used by conditional style overrides.
macro_rules! define_style {
    (
        $(
            $(#[$meta:meta])*
            $variant:ident : $field:ident : $ty:ty = $default:expr
        ),+ $(,)?
    ) => {
        #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct Style {
            $(
                $(#[$meta])*
                pub $field: $ty,
            )+
        }

        impl Default for Style {
            fn default() -> Self {
                Self {
                    $(
                        $field: $default,
                    )+
                }
            }
        }

        /// A single resolved style declaration. Used for conditional overrides
        /// (media queries, container queries) while keeping the base style fully
        /// resolved and typed.
        #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        #[serde(tag = "property", content = "value", rename_all = "snake_case")]
        pub enum StyleProperty {
            $(
                $variant($ty),
            )+
        }

        impl StyleProperty {
            /// Property names in declaration (wire tag) order.
            pub const NAMES: &'static [&'static str] = &[$(stringify!($field)),+];

            /// The JSON/canonical field name of this property.
            pub fn name(&self) -> &'static str {
                match self {
                    $(
                        Self::$variant(_) => stringify!($field),
                    )+
                }
            }

            /// The stable binary tag of this property.
            pub fn tag(&self) -> u32 {
                Self::NAMES
                    .iter()
                    .position(|name| *name == self.name())
                    .map_or(0, |index| index as u32)
            }

            pub fn into_set_on(self, style: &mut Style) {
                match self {
                    $(
                        Self::$variant(value) => style.$field = value,
                    )+
                }
            }

            pub(crate) fn decode_with_tag(
                tag: u64,
                reader: &mut $crate::binary::reader::Reader<'_>,
                strings: &$crate::binary::tables::StringTable,
            ) -> Result<Self, $crate::DecodeError> {
                let index = usize::try_from(tag)
                    .map_err(|_| $crate::DecodeError::UnknownStyleProperty(tag))?;
                let name = Self::NAMES
                    .get(index)
                    .copied()
                    .ok_or($crate::DecodeError::UnknownStyleProperty(tag))?;
                match name {
                    $(
                        stringify!($field) => Ok(Self::$variant(
                            <$ty as $crate::binary::wire::Wire>::decode(reader, strings)?
                        )),
                    )+
                    _ => Err($crate::DecodeError::UnknownStyleProperty(tag)),
                }
            }

            pub(crate) fn encode_value(
                &self,
                writer: &mut $crate::binary::writer::Writer,
                strings: &$crate::binary::tables::StringIndex,
            ) -> Result<(), $crate::EncodeError> {
                match self {
                    $(
                        Self::$variant(value) => {
                            <$ty as $crate::binary::wire::Wire>::encode(value, writer, strings)
                        }
                    )+
                }
            }
        }

        impl Style {
            /// Returns every property that differs from the default style, in
            /// declaration order. This is the canonical sparse encoding used by
            /// the style table and by tests checking all fields.
            pub fn non_default_properties(&self) -> Vec<StyleProperty> {
                let defaults = Style::default();
                let mut properties = Vec::new();
                $(
                    if self.$field != defaults.$field {
                        properties.push(StyleProperty::$variant(self.$field.clone()));
                    }
                )+
                properties
            }

            pub fn is_default(&self) -> bool {
                *self == Style::default()
            }

            pub fn set_property(&mut self, property: StyleProperty) {
                property.into_set_on(self);
            }

            /// Returns the properties whose values differ from `base`, in
            /// declaration order. Used to compile conditional style deltas.
            pub fn diff_properties(base: &Style, other: &Style) -> Vec<StyleProperty> {
                let mut properties = Vec::new();
                $(
                    if base.$field != other.$field {
                        properties.push(StyleProperty::$variant(other.$field.clone()));
                    }
                )+
                properties
            }
        }

        impl $crate::binary::wire::Wire for StyleProperty {
            fn encode(
                &self,
                writer: &mut $crate::binary::writer::Writer,
                strings: &$crate::binary::tables::StringIndex,
            ) -> Result<(), $crate::EncodeError> {
                writer.varint(u64::from(self.tag()));
                self.encode_value(writer, strings)
            }

            fn decode(
                reader: &mut $crate::binary::reader::Reader<'_>,
                strings: &$crate::binary::tables::StringTable,
            ) -> Result<Self, $crate::DecodeError> {
                let tag = reader.varint()?;
                Self::decode_with_tag(tag, reader, strings)
            }
        }
    };
}
