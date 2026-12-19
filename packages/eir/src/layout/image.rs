//! Intrinsic sizing and replaced-element placement for image nodes.

use crate::model::{ImageNode, Length, ObjectFit, Size2D};

use super::fragment::{FragmentRect, ImageLayout};
use super::units::{LayoutEnv, UnitContext, quantize_px, resolve_length};

/// Natural image size in layout px (intrinsic size scaled by zoom).
pub(crate) fn natural_size(image: &ImageNode, zoom: f32) -> Option<(f32, f32)> {
    let size = image.intrinsic_size?;
    let width = size.width.to_px() * zoom;
    let height = size.height.to_px() * zoom;
    if width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite() {
        Some((width, height))
    } else {
        None
    }
}

/// Intrinsic width/height aspect ratio, when known.
pub(crate) fn intrinsic_aspect_ratio(image: &ImageNode) -> Option<f32> {
    let size = image.intrinsic_size?;
    if size.width.raw() > 0 && size.height.raw() > 0 {
        let ratio = size.width.to_px() / size.height.to_px();
        if ratio.is_finite() && ratio > 0.0 {
            Some(ratio)
        } else {
            None
        }
    } else {
        None
    }
}

fn position_offset(length: Length, free_space: f32, env: &LayoutEnv<'_>, ctx: UnitContext) -> f32 {
    let free = free_space.max(0.0);
    resolve_length(env, ctx, length, free)
}

/// Computes the destination rectangle and source crop for an image content box.
pub(crate) fn compute_image_layout(
    image: &ImageNode,
    content_rect: FragmentRect,
    env: &LayoutEnv<'_>,
    ctx: UnitContext,
) -> ImageLayout {
    let natural = natural_size(image, env.zoom);
    let intrinsic_size = natural.map(|(w, h)| Size2D::new(quantize_px(w), quantize_px(h)));
    let cw = content_rect.width.to_px().max(0.0);
    let ch = content_rect.height.to_px().max(0.0);
    let cx = content_rect.x.to_px();
    let cy = content_rect.y.to_px();

    let (dest, crop) = match natural {
        None => (FragmentRect::from_f32(cx, cy, cw, ch), FragmentRect::ZERO),
        Some((iw, ih)) => {
            let full_crop = FragmentRect::from_f32(0.0, 0.0, iw, ih);
            match image.object_fit {
                ObjectFit::Fill => (FragmentRect::from_f32(cx, cy, cw, ch), full_crop),
                ObjectFit::Contain => {
                    let scale = (cw / iw).min(ch / ih);
                    let rw = iw * scale;
                    let rh = ih * scale;
                    let free_x = cw - rw;
                    let free_y = ch - rh;
                    let ox = position_offset(image.object_position.x, free_x, env, ctx);
                    let oy = position_offset(image.object_position.y, free_y, env, ctx);
                    (FragmentRect::from_f32(cx + ox, cy + oy, rw, rh), full_crop)
                }
                ObjectFit::Cover => {
                    let scale = (cw / iw).max(ch / ih);
                    let (crop_w, crop_h) = if scale > 0.0 {
                        ((cw / scale).min(iw), (ch / scale).min(ih))
                    } else {
                        (iw, ih)
                    };
                    let free_x = iw - crop_w;
                    let free_y = ih - crop_h;
                    let ox = position_offset(image.object_position.x, free_x, env, ctx);
                    let oy = position_offset(image.object_position.y, free_y, env, ctx);
                    (
                        FragmentRect::from_f32(cx, cy, cw, ch),
                        FragmentRect::from_f32(ox, oy, crop_w, crop_h),
                    )
                }
                ObjectFit::None => {
                    let free_x = cw - iw;
                    let free_y = ch - ih;
                    let ox = position_offset(image.object_position.x, free_x, env, ctx);
                    let oy = position_offset(image.object_position.y, free_y, env, ctx);
                    (FragmentRect::from_f32(cx + ox, cy + oy, iw, ih), full_crop)
                }
                ObjectFit::ScaleDown => {
                    if iw <= cw && ih <= ch {
                        let free_x = cw - iw;
                        let free_y = ch - ih;
                        let ox = position_offset(image.object_position.x, free_x, env, ctx);
                        let oy = position_offset(image.object_position.y, free_y, env, ctx);
                        (FragmentRect::from_f32(cx + ox, cy + oy, iw, ih), full_crop)
                    } else {
                        let scale = (cw / iw).min(ch / ih);
                        let rw = iw * scale;
                        let rh = ih * scale;
                        let free_x = cw - rw;
                        let free_y = ch - rh;
                        let ox = position_offset(image.object_position.x, free_x, env, ctx);
                        let oy = position_offset(image.object_position.y, free_y, env, ctx);
                        (FragmentRect::from_f32(cx + ox, cy + oy, rw, rh), full_crop)
                    }
                }
            }
        }
    };

    ImageLayout {
        source: image.source.clone(),
        alt: image.alt.clone(),
        intrinsic_size,
        dest,
        fit: image.object_fit,
        position: image.object_position,
        rendering: image.image_rendering,
        source_crop: crop,
    }
}
