//! Custom-widget layout: gallery grid, table grid, and unknown fallback.

use crate::model::{
    AspectRatio, CustomWidget, GalleryItem, Length, TableColumn, TableRow, TextAlign, WidgetPayload,
};

use super::fragment::{FragmentRect, GalleryItemLayout, TableCellLayout, TextLayout, WidgetLayout};
use super::image::{compute_image_layout, natural_size};
use super::inline::{InlineOps, TextSpec, layout_plain_text};
use super::tree::FlatNode;
use super::units::{LayoutEnv, quantize_px, resolve_length};

pub(crate) struct WidgetResult {
    pub width: f32,
    pub height: f32,
    pub layout: Option<WidgetLayout>,
}

fn widget_text_spec(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    node: usize,
    align: Option<TextAlign>,
    weight: Option<u16>,
) -> TextSpec {
    let mut spec = TextSpec::for_node(flat, env, node);
    spec.text_align = align.unwrap_or(TextAlign::Start);
    spec.text_indent = Length::zero();
    spec.text_transform = crate::model::TextTransform::None;
    spec.white_space = crate::model::WhiteSpace::Normal;
    spec.word_break = crate::model::WordBreak::Normal;
    spec.overflow_wrap = crate::model::OverflowWrap::BreakWord;
    spec.vertical_align = crate::model::VerticalAlign::Baseline;
    spec.underline = false;
    spec.strikethrough = false;
    if let Some(weight) = weight {
        spec.weight = weight;
    }
    spec
}

fn ratio_height(ratio: AspectRatio, width: f32) -> f32 {
    if ratio.width == 0 || width <= 0.0 {
        0.0
    } else {
        width * ratio.height as f32 / ratio.width as f32
    }
}

fn fallback_ratio(widget: &CustomWidget) -> AspectRatio {
    widget
        .fallback
        .aspect_ratio
        .unwrap_or(AspectRatio::new(1, 1))
}

#[allow(clippy::too_many_arguments)]
fn layout_gallery(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    node: usize,
    widget: &CustomWidget,
    columns: u16,
    gap: Length,
    items: &[GalleryItem],
    available_width: Option<f32>,
    origin: Option<(f32, f32)>,
    ops: &mut dyn InlineOps,
) -> WidgetResult {
    let columns = columns.max(1) as usize;
    let entry = &flat[node];
    let ctx = entry.unit_ctx();
    let count = items.len();
    let rows = count.div_ceil(columns);

    let natural_item_width = items
        .iter()
        .map(|item| {
            natural_size(&item.image, env.zoom)
                .map(|(w, _)| w)
                .or_else(|| {
                    item.image
                        .intrinsic_size
                        .map(|s| s.width.to_px() * env.zoom)
                })
                .unwrap_or(0.0)
        })
        .fold(0.0f32, f32::max);

    let content_width = match available_width {
        Some(width) => width.max(0.0),
        None => {
            let fallback_width = widget
                .fallback
                .reserved_width
                .map(|w| w.to_px() * env.zoom)
                .unwrap_or(0.0);
            let item_width = if natural_item_width > 0.0 {
                natural_item_width
            } else {
                fallback_width
            };
            let gap_guess = resolve_length(env, ctx, gap, item_width * columns as f32);
            let gaps = gap_guess.max(0.0) * (columns.saturating_sub(1)) as f32;
            (item_width * columns as f32 + gaps).max(0.0)
        }
    };
    let gap_px = resolve_length(env, ctx, gap, content_width).max(0.0);
    let column_width = if columns > 1 {
        ((content_width - gap_px * (columns - 1) as f32) / columns as f32).max(0.0)
    } else {
        content_width
    };
    let origin_x = origin.map(|(x, _)| x).unwrap_or(0.0);
    let origin_y = origin.map(|(_, y)| y).unwrap_or(0.0);

    struct PendingItem {
        index: usize,
        row: usize,
        col: usize,
        image_height: f32,
        image: crate::model::ImageNode,
        caption: Option<String>,
        caption_layout: Option<TextLayout>,
        link: Option<String>,
    }

    let mut pending: Vec<PendingItem> = Vec::with_capacity(count);
    let mut item_heights: Vec<f32> = vec![0.0; count];
    let fallback_aspect = fallback_ratio(widget);

    for (index, item) in items.iter().enumerate() {
        let row = index / columns;
        let col = index % columns;
        let cell_x = origin_x + col as f32 * (column_width + gap_px);
        let cell_y = origin_y;
        let image_height = match natural_size(&item.image, env.zoom) {
            Some((w, h)) if w > 0.0 => column_width * h / w,
            _ => ratio_height(fallback_aspect, column_width),
        };
        let image_rect = FragmentRect::from_f32(cell_x, cell_y, column_width, image_height);
        let _ = image_rect;
        let caption_spec = widget_text_spec(flat, env, node, Some(TextAlign::Start), None);
        let mut caption_layout = None;
        let mut caption_height = 0.0f32;
        if let Some(caption) = &item.caption
            && !caption.is_empty()
        {
            let (layout, height) = layout_plain_text(
                env,
                ops,
                &caption_spec,
                caption,
                column_width,
                cell_x,
                cell_y + image_height,
            );
            caption_height = height;
            if origin.is_some() {
                caption_layout = Some(layout);
            }
        }
        item_heights[index] = image_height + caption_height;
        pending.push(PendingItem {
            index,
            row,
            col,
            image_height,
            image: item.image.clone(),
            caption: item.caption.clone(),
            caption_layout,
            link: item.link.clone(),
        });
    }

    let mut row_heights = vec![0.0f32; rows];
    for item in &pending {
        row_heights[item.row] = row_heights[item.row].max(item_heights[item.index]);
    }
    let total_height = if rows == 0 {
        0.0
    } else {
        row_heights.iter().sum::<f32>() + gap_px * (rows - 1) as f32
    };

    let layout = origin.map(|(_, oy)| {
        let mut row_tops = vec![0.0f32; rows];
        let mut y = oy;
        for (row, height) in row_heights.iter().enumerate() {
            row_tops[row] = y;
            y += *height + gap_px;
        }
        let layout_items = pending
            .into_iter()
            .map(|item| {
                let row_top = row_tops[item.row];
                let cell_x = origin_x + item.col as f32 * (column_width + gap_px);
                let row_height = row_heights[item.row];
                // Reposition the image and caption to the final row top.
                let image_rect =
                    FragmentRect::from_f32(cell_x, row_top, column_width, item.image_height);
                let image_layout = compute_image_layout(&item.image, image_rect, env, ctx);
                let caption_layout = match (&item.caption, item.caption_layout) {
                    (Some(_), Some(old)) => {
                        let delta =
                            row_top - old.lines.first().map(|l| l.y.to_px()).unwrap_or(row_top);
                        if delta.abs() < 0.0001 {
                            Some(old)
                        } else if let Some(caption) = &item.caption {
                            let spec =
                                widget_text_spec(flat, env, node, Some(TextAlign::Start), None);
                            let (layout, _) = layout_plain_text(
                                env,
                                ops,
                                &spec,
                                caption,
                                column_width,
                                cell_x,
                                row_top + item.image_height,
                            );
                            Some(layout)
                        } else {
                            Some(old)
                        }
                    }
                    (_, other) => other,
                };
                GalleryItemLayout {
                    index: item.index as u32,
                    rect: FragmentRect::from_f32(cell_x, row_top, column_width, row_height),
                    image: image_layout,
                    caption: caption_layout,
                    link: item.link,
                }
            })
            .collect();
        WidgetLayout::Gallery {
            columns: columns as u16,
            gap: quantize_px(gap_px),
            items: layout_items,
        }
    });

    WidgetResult {
        width: content_width,
        height: total_height,
        layout,
    }
}

struct PlacedCell<'a> {
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
    cell: &'a crate::model::TableCell,
}

fn place_table_cells(
    rows: &[TableRow],
    column_count: usize,
) -> (Vec<PlacedCell<'_>>, usize, usize) {
    // Occupancy grid; track max occupied row/col.
    let max_cols_bound = rows
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| c.colspan as usize)
                .sum::<usize>()
                .max(column_count)
        })
        .max()
        .unwrap_or(column_count)
        .max(1);
    let mut occupied: Vec<Vec<bool>> = vec![vec![false; max_cols_bound]; rows.len() + 1];
    let ensure_grid = |occupied: &mut Vec<Vec<bool>>, row: usize, col: usize| {
        while occupied.len() <= row {
            occupied.push(vec![false; max_cols_bound]);
        }
        for r in occupied.iter_mut() {
            if r.len() <= col {
                r.resize(col + 1, false);
            }
        }
    };
    let mut placed = Vec::new();
    let mut total_rows = rows.len();
    let mut total_cols = column_count.max(1);
    for (row, table_row) in rows.iter().enumerate() {
        let mut col = 0usize;
        for cell in &table_row.cells {
            ensure_grid(&mut occupied, row, col);
            while col < occupied[row].len() && occupied[row][col] {
                col += 1;
            }
            let row_span = cell.rowspan.max(1) as usize;
            let col_span = cell.colspan.max(1) as usize;
            ensure_grid(&mut occupied, row + row_span - 1, col + col_span - 1);
            for r in row..row + row_span {
                ensure_grid(&mut occupied, r, col + col_span - 1);
                for cell_occupied in &mut occupied[r][col..col + col_span] {
                    *cell_occupied = true;
                }
            }
            total_rows = total_rows.max(row + row_span);
            total_cols = total_cols.max(col + col_span);
            placed.push(PlacedCell {
                row,
                col,
                row_span,
                col_span,
                cell,
            });
            col += col_span;
        }
    }
    (placed, total_rows, total_cols)
}

fn shape_metrics(ops: &mut dyn InlineOps, spec: &TextSpec, text: &str) -> (f32, f32) {
    if text.is_empty() {
        return (0.0, 0.0);
    }
    let shaped = ops.shape(spec, text);
    let max_width = if shaped.width > 0.0 {
        shaped.width
    } else {
        shaped.glyphs.iter().map(|g| g.advance).sum()
    };
    let min_width = text
        .split_whitespace()
        .map(|word| {
            let s = ops.shape(spec, word);
            if s.width > 0.0 {
                s.width
            } else {
                s.glyphs.iter().map(|g| g.advance).sum()
            }
        })
        .fold(0.0f32, f32::max);
    (max_width, min_width.min(max_width))
}

#[allow(clippy::too_many_arguments)]
fn layout_table(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    node: usize,
    widget: &CustomWidget,
    columns: &[TableColumn],
    rows: &[TableRow],
    header_row_count: u16,
    available_width: Option<f32>,
    origin: Option<(f32, f32)>,
    ops: &mut dyn InlineOps,
) -> WidgetResult {
    let entry = &flat[node];
    let ctx = entry.unit_ctx();
    let (placed, total_rows, total_cols) = place_table_cells(rows, columns.len());
    let column_count = total_cols.max(columns.len()).max(1);

    // Gather per-column preferred and minimum content widths.
    let mut min_widths = vec![0.0f32; column_count];
    let mut pref_widths = vec![0.0f32; column_count];
    for cell in &placed {
        let align = columns
            .get(cell.col)
            .map(|c| c.align)
            .unwrap_or(TextAlign::Start);
        let header = cell.row < header_row_count as usize;
        let spec = widget_text_spec(
            flat,
            env,
            node,
            Some(align),
            if header { Some(700) } else { None },
        );
        let (max_w, min_w) = shape_metrics(ops, &spec, &cell.cell.text);
        let span = cell.col_span.max(1) as f32;
        for c in cell.col..(cell.col + cell.col_span).min(column_count) {
            min_widths[c] = min_widths[c].max(min_w / span);
            pref_widths[c] = pref_widths[c].max(max_w / span);
        }
    }

    // Resolve explicit preferred column widths.
    let mut explicit: Vec<Option<f32>> = vec![None; column_count];
    for (c, explicit_width) in explicit.iter_mut().enumerate().take(column_count) {
        if let Some(column) = columns.get(c)
            && let Some(width) = column.width
        {
            let base = available_width.unwrap_or(0.0);
            let resolved = resolve_length(env, ctx, width, base);
            if resolved.is_finite()
                && resolved >= 0.0
                && (available_width.is_some() || !matches!(width, Length::Percent(_)))
            {
                *explicit_width = Some(resolved);
            }
        }
    }
    for c in 0..column_count {
        let min_w = min_widths[c].max(0.0);
        let pref_w = match explicit[c] {
            Some(width) => width.max(min_w),
            None => pref_widths[c].max(min_w),
        };
        min_widths[c] = min_w;
        pref_widths[c] = pref_w;
    }

    let sum_pref: f32 = pref_widths.iter().sum();
    let target_width = match available_width {
        Some(width) => width.max(0.0),
        None => {
            if sum_pref > 0.0 {
                sum_pref
            } else {
                widget
                    .fallback
                    .reserved_width
                    .map(|w| w.to_px() * env.zoom)
                    .unwrap_or(0.0)
            }
        }
    };
    let mut widths = vec![0.0f32; column_count];
    if column_count > 0 {
        if target_width >= sum_pref {
            let remaining = target_width - sum_pref;
            let auto_cols: Vec<usize> = (0..column_count)
                .filter(|c| explicit[*c].is_none())
                .collect();
            if !auto_cols.is_empty() {
                let share = remaining / auto_cols.len() as f32;
                for c in 0..column_count {
                    widths[c] = pref_widths[c] + if auto_cols.contains(&c) { share } else { 0.0 };
                }
            } else {
                let share = remaining / column_count as f32;
                for c in 0..column_count {
                    widths[c] = pref_widths[c] + share;
                }
            }
        } else {
            let excess = sum_pref - target_width;
            let shrinkable: f32 = pref_widths
                .iter()
                .zip(&min_widths)
                .map(|(p, m)| (p - m).max(0.0))
                .sum();
            if shrinkable > 0.0 {
                for c in 0..column_count {
                    let capacity = (pref_widths[c] - min_widths[c]).max(0.0);
                    widths[c] =
                        (pref_widths[c] - excess * capacity / shrinkable).max(min_widths[c]);
                }
            } else {
                widths = min_widths.clone();
            }
        }
    }

    // Measure cell text heights at their column-span widths.
    struct CellMeasure<'a> {
        placed: usize,
        width: f32,
        height: f32,
        text: String,
        align: TextAlign,
        header: bool,
        spec: TextSpec,
        cell: &'a crate::model::TableCell,
    }
    let mut cell_measures: Vec<CellMeasure<'_>> = Vec::with_capacity(placed.len());
    for (idx, cell) in placed.iter().enumerate() {
        let width: f32 = widths
            .iter()
            .skip(cell.col)
            .take(cell.col_span)
            .sum::<f32>()
            .max(0.0);
        let align = columns
            .get(cell.col)
            .map(|c| c.align)
            .unwrap_or(TextAlign::Start);
        let header = cell.row < header_row_count as usize;
        let spec = widget_text_spec(
            flat,
            env,
            node,
            Some(align),
            if header { Some(700) } else { None },
        );
        let text = cell.cell.text.clone();
        let (_, height) = layout_plain_text(env, ops, &spec, &text, width, 0.0, 0.0);
        cell_measures.push(CellMeasure {
            placed: idx,
            width,
            height,
            text,
            align,
            header,
            spec,
            cell: cell.cell,
        });
    }
    let mut row_heights = vec![0.0f32; total_rows.max(rows.len())];
    for measure in &cell_measures {
        let cell = measure.cell;
        if cell.rowspan <= 1 {
            let row = placed[measure.placed].row;
            row_heights[row] = row_heights[row].max(measure.height);
        }
    }
    for measure in &cell_measures {
        let pc = &placed[measure.placed];
        if pc.row_span > 1 {
            let start = pc.row;
            let end = (pc.row + pc.row_span).min(row_heights.len());
            if end > start {
                let spanned: f32 = row_heights[start..end].iter().sum();
                if measure.height > spanned {
                    let extra = (measure.height - spanned) / (end - start) as f32;
                    for height in &mut row_heights[start..end] {
                        *height += extra;
                    }
                }
            }
        }
    }
    let total_height: f32 = row_heights.iter().sum();
    let total_rows_count = total_rows.max(row_heights.len());
    if row_heights.len() < total_rows_count {
        row_heights.resize(total_rows_count, 0.0);
    }

    let layout = origin.map(|(ox, oy)| {
        let mut col_tops = vec![0.0f32; column_count];
        let mut x = ox;
        for (c, width) in widths.iter().enumerate() {
            col_tops[c] = x;
            x += *width;
        }
        let mut row_tops = vec![0.0f32; row_heights.len()];
        let mut y = oy;
        for (r, height) in row_heights.iter().enumerate() {
            row_tops[r] = y;
            y += *height;
        }
        let cells = cell_measures
            .iter()
            .map(|measure| {
                let pc = &placed[measure.placed];
                let cell_x = col_tops[pc.col];
                let cell_y = row_tops[pc.row];
                let cell_width = measure.width;
                let cell_height: f32 = row_heights.iter().skip(pc.row).take(pc.row_span).sum();
                let (text, _) = layout_plain_text(
                    env,
                    ops,
                    &measure.spec,
                    &measure.text,
                    cell_width,
                    cell_x,
                    cell_y,
                );
                TableCellLayout {
                    row: pc.row as u32,
                    column: pc.col as u32,
                    row_span: pc.row_span as u16,
                    column_span: pc.col_span as u16,
                    header: measure.header,
                    align: measure.align,
                    rect: FragmentRect::from_f32(cell_x, cell_y, cell_width, cell_height),
                    text,
                }
            })
            .collect();
        WidgetLayout::Table {
            column_widths: widths.iter().map(|w| quantize_px(*w)).collect(),
            row_heights: row_heights.iter().map(|h| quantize_px(*h)).collect(),
            header_row_count,
            cells,
        }
    });

    WidgetResult {
        width: target_width,
        height: total_height,
        layout,
    }
}

/// Measures or lays out a custom widget node's content.
///
/// When `origin` is `None`, only the content size is computed and `layout` is
/// `None`; when `origin` is `Some`, absolute widget layout is returned.
#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_widget(
    flat: &[FlatNode<'_>],
    env: &LayoutEnv<'_>,
    node: usize,
    widget: &CustomWidget,
    available_width: Option<f32>,
    origin: Option<(f32, f32)>,
    ops: &mut dyn InlineOps,
) -> WidgetResult {
    match &widget.payload {
        WidgetPayload::Gallery {
            columns,
            gap,
            items,
        } => layout_gallery(
            flat,
            env,
            node,
            widget,
            *columns,
            *gap,
            items,
            available_width,
            origin,
            ops,
        ),
        WidgetPayload::Table {
            columns,
            rows,
            header_row_count,
        } => layout_table(
            flat,
            env,
            node,
            widget,
            columns,
            rows,
            *header_row_count,
            available_width,
            origin,
            ops,
        ),
        WidgetPayload::Opaque { .. } => {
            let width = available_width.unwrap_or(0.0).max(0.0);
            let height = widget
                .fallback
                .aspect_ratio
                .map(|ratio| ratio_height(ratio, width))
                .unwrap_or(0.0);
            let layout = origin.map(|_| WidgetLayout::Fallback {
                type_id: widget.type_id.clone(),
                schema_version: widget.schema_version,
                accessible_text: widget.fallback.accessible_text.clone(),
                description: widget.fallback.description.clone(),
            });
            WidgetResult {
                width,
                height,
                layout,
            }
        }
    }
}
