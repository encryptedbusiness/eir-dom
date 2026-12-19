//! Condition evaluation for layout: media queries and container queries.

use crate::model::{
    CompareOp, Condition, ContainerFeature, ContainerQuery, ContainerType, MediaFeature,
    MediaQuery, MediaType, Orientation, PreferredColorScheme, ReducedMotionPreference,
};

use super::units::{LayoutEnv, UnitContext, resolve_length};

/// Media environment evaluated against viewport inputs and preferences.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MediaEnvironment {
    pub width: f32,
    pub height: f32,
    pub device_pixel_ratio: f32,
    pub media_type: MediaType,
    pub color_scheme: PreferredColorScheme,
    pub reduced_motion: ReducedMotionPreference,
}

impl MediaEnvironment {
    pub(crate) fn from_env(env: &LayoutEnv<'_>) -> Self {
        Self {
            width: env.viewport_width,
            height: env.viewport_height,
            device_pixel_ratio: env.options.device_pixel_ratio,
            media_type: env.options.media_type,
            color_scheme: env.options.prefers_color_scheme,
            reduced_motion: env.options.prefers_reduced_motion,
        }
    }
}

/// Size information for a query container from the previous layout pass.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ContainerContext {
    pub width: f32,
    pub height: f32,
    pub supports_block_axis: bool,
    pub font_size: f32,
    pub root_font_size: f32,
}

/// Evaluates a compiled condition.
///
/// `container_lookup` returns the nearest applicable ancestor container for a
/// container query; returning `None` means the query does not match (this
/// includes the first pass, where no previous container sizes exist yet).
pub(crate) fn evaluate_condition(
    condition: &Condition,
    env: &LayoutEnv<'_>,
    media: MediaEnvironment,
    container_lookup: &mut dyn FnMut(&ContainerQuery) -> Option<ContainerContext>,
) -> bool {
    match condition {
        Condition::Always => true,
        Condition::Not(inner) => !evaluate_condition(inner, env, media, container_lookup),
        Condition::All(conditions) => conditions
            .iter()
            .all(|c| evaluate_condition(c, env, media, container_lookup)),
        Condition::Any(conditions) => conditions
            .iter()
            .any(|c| evaluate_condition(c, env, media, container_lookup)),
        Condition::Media(query) => evaluate_media_query(query, media),
        Condition::Container(query) => match container_lookup(query) {
            Some(context) => evaluate_container_query(query, env, context),
            None => false,
        },
    }
}

fn compare_f32(left: f32, op: CompareOp, right: f32) -> bool {
    const EPSILON: f32 = 1e-4;
    match op {
        CompareOp::Less => left < right - EPSILON,
        CompareOp::LessOrEqual => left <= right + EPSILON,
        CompareOp::Equal => (left - right).abs() <= EPSILON,
        CompareOp::GreaterOrEqual => left >= right - EPSILON,
        CompareOp::Greater => left > right + EPSILON,
    }
}

fn compare_ratio(width: f32, height: f32, op: CompareOp, ratio: crate::model::AspectRatio) -> bool {
    let left = width * ratio.height as f32;
    let right = height * ratio.width as f32;
    compare_f32(left, op, right)
}

fn orientation_for(width: f32, height: f32) -> Orientation {
    if width > height {
        Orientation::Landscape
    } else {
        Orientation::Portrait
    }
}

fn evaluate_media_query(query: &MediaQuery, media: MediaEnvironment) -> bool {
    if let Some(media_type) = query.media_type
        && media.media_type != media_type
    {
        return false;
    }
    query.features.iter().all(|feature| match *feature {
        MediaFeature::Width { op, value } => compare_f32(media.width, op, value.to_px()),
        MediaFeature::Height { op, value } => compare_f32(media.height, op, value.to_px()),
        MediaFeature::AspectRatio { op, ratio } => {
            compare_ratio(media.width, media.height, op, ratio)
        }
        MediaFeature::Orientation { orientation } => {
            orientation_for(media.width, media.height) == orientation
        }
        MediaFeature::Resolution { op, dppx } => {
            compare_f32(media.device_pixel_ratio, op, dppx.to_number())
        }
        MediaFeature::PrefersColorScheme { scheme } => media.color_scheme == scheme,
        MediaFeature::PrefersReducedMotion { preference } => media.reduced_motion == preference,
    })
}

/// Returns whether a container query can be resolved against a container type.
pub(crate) fn container_type_supports_query(
    container_type: ContainerType,
    query: &ContainerQuery,
) -> bool {
    match container_type {
        ContainerType::Normal => false,
        ContainerType::Size => true,
        ContainerType::InlineSize => !query.features.iter().any(|feature| {
            matches!(
                feature,
                ContainerFeature::Height { .. }
                    | ContainerFeature::BlockSize { .. }
                    | ContainerFeature::AspectRatio { .. }
                    | ContainerFeature::Orientation { .. }
            )
        }),
    }
}

fn evaluate_container_query(
    query: &ContainerQuery,
    env: &LayoutEnv<'_>,
    context: ContainerContext,
) -> bool {
    if !context.supports_block_axis
        && query.features.iter().any(|feature| {
            matches!(
                feature,
                ContainerFeature::Height { .. }
                    | ContainerFeature::BlockSize { .. }
                    | ContainerFeature::AspectRatio { .. }
                    | ContainerFeature::Orientation { .. }
            )
        })
    {
        return false;
    }
    // Use the querying container's own font context when available.
    let unit_ctx = UnitContext::new(context.font_size, context.root_font_size);
    query.features.iter().all(|feature| match *feature {
        ContainerFeature::Width { op, value } => compare_f32(
            context.width,
            op,
            resolve_length(env, unit_ctx, value, context.width),
        ),
        ContainerFeature::Height { op, value } => compare_f32(
            context.height,
            op,
            resolve_length(env, unit_ctx, value, context.height),
        ),
        ContainerFeature::InlineSize { op, value } => compare_f32(
            context.width,
            op,
            resolve_length(env, unit_ctx, value, context.width),
        ),
        ContainerFeature::BlockSize { op, value } => compare_f32(
            context.height,
            op,
            resolve_length(env, unit_ctx, value, context.height),
        ),
        ContainerFeature::AspectRatio { op, ratio } => {
            compare_ratio(context.width, context.height, op, ratio)
        }
        ContainerFeature::Orientation { orientation } => {
            orientation_for(context.width, context.height) == orientation
        }
    })
}
