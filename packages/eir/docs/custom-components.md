# Custom components in EIR: research note

Status: implemented in Phase 4. The v1 envelope and initial payload schemas are
in `packages/eir/src/model/custom.rs` and `SPEC.md` §4; layout lives in
`packages/eir/src/layout/widgets.rs` and is covered by
`packages/eir/tests/layout.rs`.

## Problem

Encryb content includes blocks that are not generic inline/block HTML: image
galleries, data tables, and likely future rich blocks. If clients lay these out
themselves, the same document reflows differently across consumers, hit regions
and accessibility diverge, and every client accumulates layout code. Conversely,
embedding fixed geometry or scripting would make EIR non-reflowable and violate
the content contract.

**Decision:** represent genuinely custom content as typed, versioned EIR nodes
whose layout rules belong to the EIR engine. Consuming clients implement drawing
and interaction chrome only.

## Envelope and versioning

Every custom node decodes from a generic envelope:

```text
CustomWidget {
  type_id: String,
  schema_version: u32,
  payload: WidgetPayload,     // typed for known pairs, opaque otherwise
  fallback: CustomFallback,   // accessible text/description + reserved bounds
}
```

- `type_id` is a stable, namespaced identifier (`encryb.gallery`,
  `encryb.table`, …). `schema_version` versions that payload independently of
  the EIR binary major version.
- On the wire the payload is length-prefixed bytes. A decoder that knows the
  exact `(type_id, schema_version)` pair parses the typed payload; a decoder
  that does not preserves the bytes verbatim as `WidgetPayload::Opaque` and
  lays out the fallback instead. This lets a newer producer send a newer schema
  to an older consumer without breaking the document.
- Validation rejects a typed payload paired with a mismatched ID/version and
  rejects an opaque payload paired with a known built-in ID/version. An unknown
  future schema version of a known ID is valid and stays opaque.
- Initial built-in pairs:
  - `encryb.gallery` version `1`: `columns` (≥1), `gap`, `items[]` where each
    item has an `ImageNode` (source/alt/intrinsic size/fit/position/rendering),
    optional caption, and optional link.
  - `encryb.table` version `1`: `columns[]` (header, optional width, alignment),
    `rows[]` of cells with text/colspan/rowspan (non-zero spans), and
    `header_row_count` (≤ row count).

## Layout ownership and reflow

Gallery layout (implemented v1 rules):

- Laid out inside the node's resolved content box as a grid with `columns`
  equal-width tracks, `gap` spacing on both axes, and row-major item cells.
- Each item reserves image height from its image's intrinsic aspect ratio (or
  the widget fallback aspect ratio, defaulting to 1:1, when unknown), stays
  within the available track width, and places an optional caption below the
  image at the owner widget's text style. Row height is the tallest cell height.
- Item links emit `HitTarget::WidgetItem { item, href }` hit regions over the
  item cell; item captions and alt text emit synthetic accessibility entries
  with `gallery-item-{index}` ids referencing the widget node.
- Responsive column changes are expressed through the compiled conditional
  style mechanism or a future schema version, never client code.

Table layout (implemented v1 rules):

- Laid out as a table grid: explicit column widths are preferred widths, auto
  columns size from shaped content (max-content preferred, min-content
  minimum), and columns distribute remaining inline width inside the widget
  content box (auto columns absorb extra space; when width is tight, columns
  shrink proportionally toward their minimum widths).
- Cells occupy a grid with `colspan`/`rowspan` occupancy; spanning cell text
  wraps at its spanned column width, and row heights grow to satisfy spanning
  cells. The first `header_row_count` rows use header semantics (bold weight and
  `columnheader` accessibility role); cell text aligns using the column's
  `align`. Each cell emits a synthetic accessibility entry with
  `table-cell-{row}-{column}` id.
- The existing Blitz table layout (`packages/blitz-dom/src/layout/table.rs`) and
  replaced-element sizing (`replaced.rs`) are read-only references/oracles for
  edge cases (auto column sizing, spans, intrinsic ratios). No Blitz/Stylo code
  or dependency enters EIR.

## Unknown types and fallback

When the EIR engine does not recognize `(type_id, schema_version)`, it must
still participate in layout; it must not be dropped, overlap siblings, or
collapse the document:

- Resolve the node's style box constraints as usual.
- Where width/height are unresolved, use `fallback.reserved_width`,
  `fallback.reserved_height`, and/or `fallback.aspect_ratio` to reserve bounds
  (with normal min/max/percentage behavior applied against the containing
  block). If none are present, reserve zero content height while still honoring
  block width, padding/border/margins, and surface the accessible text.
- `WidgetLayout::Fallback` exposes the type id, schema version, accessible text,
  and description; the accessibility entry uses `fallback.accessible_text` as
  its label (unless metadata supplies one), preserves the description, and uses
  the generic `group` placeholder role so screen readers and hit testing see a
  coherent element. Opaque widgets paint as a `Widget` paint op.
- Preserve `WidgetPayload::Opaque` bytes for debugging/re-encoding; no silent
  migration or rewriting.

## Client boundary: content vs. runtime state

EIR carries immutable content, semantic metadata, and widget payloads. The EIR
layout engine owns geometry and emits geometry-dependent hit regions in the
layout result (Fragment), referencing nodes by stable layout order. Clients own:

- drawing custom chrome (carousel arrows, selection/drag visuals, focus rings),
- runtime state (gallery index, table drag/scroll/selection state, caret and
  selection, form edits, hover/focus/active),
- sending interaction events back to the host.

Clients never reflow widget content, parse payload schemas for layout, or fetch
resources for layout. If a future widget needs new runtime behavior, it becomes
a new stable `type_id`/schema version plus client chrome, not a change to
existing schema semantics.

## Test and oracle plan

- Payload parity tests already cover every v1 gallery/table field and opaque
  fallback state; `tests/layout.rs` covers gallery grid sizing/captions/links,
  table column/span/header layout, and unknown-type placeholder bounds.
- External golden Fragment JSON and the current renderer remain read-only
  comparison oracles for table/replaced edge cases when those fixtures are
  available outside this checkout.
- Malformed payload tests and fuzz coverage of the envelope/typed payload
  decoder are in `tests/malformed.rs` and `fuzz/`.
