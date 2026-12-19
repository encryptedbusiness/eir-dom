//! Conditional style application and logical node style resolution.

use crate::model::{BorderStyle, ContainerQuery, ContainerType, Edges, Style};

use super::condition::{
    ContainerContext, MediaEnvironment, container_type_supports_query, evaluate_condition,
};
use super::tree::FlatNode;
use super::units::{LayoutEnv, compute_font_size};

/// Resolves styles for every node in preorder for one layout pass.
///
/// `previous_container_sizes` holds content-box `(width, height)` values for
/// container-type nodes measured in the previous pass (all `None` on the first
/// pass). Conditional declarations are applied in order.
pub(crate) fn resolve_styles(
    flat: &mut [FlatNode<'_>],
    env: &LayoutEnv<'_>,
    previous_container_sizes: &[Option<(f32, f32)>],
) {
    let media = MediaEnvironment::from_env(env);
    for index in 0..flat.len() {
        let base = flat[index].node.style.clone();
        let mut style = base.clone();

        // Apply conditional style overrides in declaration order.
        for conditional in &flat[index].node.conditional_styles {
            let parent = flat[index].parent;
            let matched = {
                let flat_ref: &[FlatNode<'_>] = flat;
                let mut lookup = |query: &ContainerQuery| -> Option<ContainerContext> {
                    find_container_context(flat_ref, parent, query, previous_container_sizes)
                };
                evaluate_condition(&conditional.condition, env, media, &mut lookup)
            };
            if matched {
                for declaration in &conditional.declarations {
                    style.set_property(declaration.clone());
                }
            }
        }

        let parent = flat[index].parent;
        let parent_declared = parent.map(|p| flat[p].style.font_size);
        let parent_computed = parent.map(|p| flat[p].font_size);
        let root_computed = if index == 0 {
            None
        } else {
            Some(flat[0].font_size)
        };
        let font_size = compute_font_size(
            env,
            style.font_size,
            parent_declared,
            parent_computed,
            root_computed,
        );
        let root_font_size = if index == 0 {
            font_size
        } else {
            flat[0].root_font_size
        };
        let hidden = style.display == crate::model::Display::None
            || parent.map(|p| flat[p].hidden).unwrap_or(false);

        let entry = &mut flat[index];
        entry.style = style;
        entry.font_size = font_size;
        entry.root_font_size = root_font_size;
        entry.hidden = hidden;
    }
}

fn find_container_context(
    flat: &[FlatNode<'_>],
    start_parent: Option<usize>,
    query: &ContainerQuery,
    previous_container_sizes: &[Option<(f32, f32)>],
) -> Option<ContainerContext> {
    let mut current = start_parent;
    while let Some(ancestor) = current {
        let entry = &flat[ancestor];
        if entry.style.container_type != ContainerType::Normal {
            let name_matches = match query.name.as_deref() {
                Some(required) => entry.style.container_name.as_deref() == Some(required),
                None => true,
            };
            if name_matches && container_type_supports_query(entry.style.container_type, query) {
                let (width, height) = (*previous_container_sizes.get(ancestor)?)?;
                let supports_block_axis = matches!(entry.style.container_type, ContainerType::Size);
                // Relative lengths in container queries resolve against the
                // queried container's own font context.
                let font_size = entry.font_size;
                return Some(ContainerContext {
                    width,
                    height,
                    supports_block_axis,
                    font_size,
                    root_font_size: entry.root_font_size,
                });
            }
        }
        current = entry.parent;
    }
    None
}

/// Resolves effective border widths (zero for `none`/`hidden` styles).
pub(crate) fn effective_border_widths(
    style: &Style,
    env: &LayoutEnv<'_>,
    ctx: super::units::UnitContext,
) -> Edges<f32> {
    let width_for = |width: crate::model::Length, border_style: BorderStyle| -> f32 {
        if matches!(border_style, BorderStyle::None | BorderStyle::Hidden) {
            0.0
        } else {
            super::units::resolve_length(env, ctx, width, 0.0).max(0.0)
        }
    };
    Edges::new(
        width_for(style.border_width.top, style.border_style.top),
        width_for(style.border_width.right, style.border_style.right),
        width_for(style.border_width.bottom, style.border_style.bottom),
        width_for(style.border_width.left, style.border_style.left),
    )
}
