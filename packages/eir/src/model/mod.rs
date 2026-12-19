//! The EIR document model.

pub mod condition;
pub mod custom;
pub mod document;
pub mod geometry;
pub mod image;
pub mod meta;
pub mod node;
pub mod style;

pub use condition::{
    CompareOp, Condition, ConditionalStyle, ContainerFeature, ContainerQuery, MediaFeature,
    MediaQuery, MediaType, Orientation, PreferredColorScheme, ReducedMotionPreference,
};
pub use custom::{
    CustomFallback, CustomWidget, GALLERY_SCHEMA_VERSION, GALLERY_TYPE_ID, GalleryItem,
    TABLE_SCHEMA_VERSION, TABLE_TYPE_ID, TableCell, TableColumn, TableRow, WidgetPayload,
};
pub use document::EirDocument;
pub use geometry::{
    AspectRatio, Color, Corners, Dimension, Edges, Fixed256, FontWeight, Length, Position2D, Size2D,
};
pub use image::{ImageNode, ImageRendering, ObjectFit};
pub use meta::{
    Accessibility, Control, ControlKind, ControlOption, DocumentMetadata, Interaction, NodeMeta,
};
pub use node::{ElementNode, Node, NodeKind, TextNode};
pub use style::{
    AlignContent, AlignItems, AlignSelf, BackgroundRepeat, BackgroundSize, BorderStyle, BoxSizing,
    Clear, ContainerType, Direction, Display, FlexDirection, FlexWrap, Float, FontFamily,
    FontStyle, GenericFontFamily, GridAutoFlow, GridLine, GridPlacement, GridTrack, JustifyContent,
    LineHeight, Overflow, OverflowWrap, Position, Style, StyleProperty, TextAlign, TextDecoration,
    TextTransform, VerticalAlign, Visibility, WhiteSpace, WordBreak,
};
