# EIR Specification (v1)

This document is the shared contract for the Encryb Intermediate
Representation, the `packages/eir` crate, and its implemented phases. Terms are
defined in [`../../GLOSSARY.md`](../../GLOSSARY.md); the architectural decision
is recorded in
[`../../docs/adr/0001-reflowable-eir-and-plain-binary.md`](../../docs/adr/0001-reflowable-eir-and-plain-binary.md).

## 1. Scope and v1 status

EIR is an immutable, reflowable compiled document:

- The EIR library owns HTML/CSS → EIR compilation, the binary codec, canonical
  EIR JSON, reflow layout, text shaping, and custom-widget layout.
- Encryb supplies final sanitized HTML+CSS and host lookups for image sizes and
  font faces. EIR never fetches resources.
- The Encryb client consumes EIR layout results and paints/interacts; it never
  parses HTML, cascades CSS, or lays out custom widgets.
- EIR is an in-process Rust library in this workspace, not a network service or
  a separate repository.
- No `blitz-*` crate and no `stylo` crate may appear in EIR's transitive
  dependency graph. Existing renderer code may be used read-only as a parity
  oracle and fixture source, never linked.
- The Encryb content contract is every HTML/CSS capability and custom block
  Encryb can send and the sanitizer currently allows: no new W3C feature
  expansion, no JavaScript/scripting, and no animations.
- `backend` stays untouched. Work stays in this `eir-dom` checkout; no push or
  merge to shared `main` without explicit authorization.

**Landed:** `packages/eir` with the document model, canonical binary version 1
encoder/decoder (including a lossless uncompressed string token dictionary and
compact node headers), canonical EIR JSON mirror, exhaustive parity/fixture
tests, malformed-input tests, fuzz smoke/target, the HTML/CSS → EIR compiler,
the reflow layout/text engine (`layout(EIR, options) → Fragment`), and gallery,
table, and fallback custom-widget layout.

The uncompressed binary size gate for a representative compiled article is
**≤ HTML / 6**; current local measurement is ~15.0% of HTML (~6.65× smaller).
The codec uses client-shared schema tables (built-in HTML tag opcodes, node
shape opcodes, dense style presence bitmaps, inherited style/text patterns) so
common schema tags cost zero wire bytes.

**Remaining comparison work:** golden `Fragment` JSON fixtures from the external
renderer oracle are not checked into this checkout; the Fragment snapshot format
below is the canonical EIR layout output consumed by painters and can be
compared against that external oracle read-only. The compiler fixture byte
ratios versus source HTML are also not checked in yet.

## 2. Document model

The model lives in `packages/eir/src/model/` and mirrors the shared
understanding:

- `EirDocument { metadata, root }` is the immutable compiled document.
- `DocumentMetadata { title, language, direction }` holds document-level
  metadata.
- `Node { kind, style, conditional_styles, meta }` is a tree node.
  - `NodeKind` is one of `Element { tag, children }`, `Text { text }`,
    `Image(ImageNode)`, or `Custom(CustomWidget)`.
  - `style` is the resolved base style (`Style`). Defaults are real model values
    but omitted from binary style entries.
  - `conditional_styles` is a list of `ConditionalStyle { condition,
    declarations }`: compiled media/container conditions with resolved
    `StyleProperty` overrides. The compiler resolves which declarations apply;
    receivers only evaluate conditions and apply final property values.
  - `meta` carries immutable accessibility (`role`, `label`, `description`,
    `hidden`), optional semantic `interaction` (`Link` href or `Control`
    descriptor with initial state and options), and an optional anchor.
- Resolved styles cover box/flex/grid layout, typography, backgrounds, borders,
  overflow, visibility, opacity, aspect ratio, and container-query metadata.
  `StyleProperty` is the sparse declaration type used for conditional
  overrides; `Style::non_default_properties()` defines canonical sparse style
  encoding.
- Geometry quantizes to **1/256 units** (`Fixed256` raw signed integer).
  Percentages, viewport units (`vw`/`vh`/`vmin`/`vmax`), and font-relative
  units (`em`/`rem`/`ch`) are stored as `Length` constraints and evaluated
  during reflow against layout inputs.
- Images store a host-resolved opaque source reference, alt text, optional
  intrinsic size, object fit/position, and image-rendering mode. Font families
  are named host lookups or generic families. EIR never embeds fetches or
  network code.
- Conditions support `Always`, `Not`, `All`, `Any`, media queries (width,
  height, aspect ratio, orientation, resolution/DPR, color scheme, reduced
  motion, media type), and container queries (named or nearest container with
  width/height/inline-size/block-size/aspect-ratio/orientation features).
- Custom widgets (§4) are typed, versioned envelopes with typed payloads for
  known pairs and opaque payload preservation plus a layout-participating
  fallback for unknown pairs.
- Runtime state (carousel index, table drag state, caret/selection, form edits,
  hover/focus/active) is intentionally absent from the model and belongs to the
  client. Hit regions are derived by layout from semantic metadata and therefore
  live in the layout result, not in EIR content.

`EirDocument::validate()` checks model invariants: opacity in `0..=256`,
non-zero aspect ratios (base and conditional), gallery columns ≥ 1, table
header row count ≤ row count, non-zero table cell spans, and custom widget
payload consistency with `(type_id, schema_version)`.

## 3. Reflow contract (implemented)

The layout entry point is:

```rust
pub fn layout(document: &EirDocument, options: &LayoutOptions) -> Result<Fragment, LayoutError>
```

- `LayoutOptions` supplies viewport width/height, DPR, zoom, font scale, media
  type, color-scheme/reduced-motion preferences, host font faces, and maximum
  container-query iterations. Invalid non-finite/non-positive options or empty
  font data are rejected with `LayoutError::InvalidOptions`.
- Length resolution: `px` scales by `zoom`; `%` evaluates against the
  containing/percentage base; `em`/`ch` use the computed font size; `rem` uses
  the root computed font size; `vw`/`vh`/`vmin`/`vmax` resolve against the
  viewport with `zoom`. Computed font sizes apply `zoom * font_scale` to
  absolute lengths; inherited font sizes use the parent's computed value.
- Conditions evaluate media queries (type, width, height, aspect ratio,
  orientation, resolution/DPR, color scheme, reduced motion) and container
  queries against the nearest applicable ancestor container from the previous
  pass. Layout repeats until container content sizes stabilize, up to
  `max(1, max_container_iterations)`; the first pass evaluates container
  queries without previous sizes. `Size` containers support both axes;
  `InlineSize` containers reject block-axis/orientation features; named queries
  require `container-name` to match.
- Box layout uses Taffy for block/flex/grid/positioning/floats with inline
  formatting contexts laid out by the EIR text engine (inline-block/flex/grid/
  table/replaced content is atomic inline). Inline `display` boxes containing
  block-level children are laid out as blocks. `display: none` subtrees produce
  zero-rect invisible boxes but still emit one `FragmentBox` per EIR node in
  preorder.
- Text shaping uses host-provided font faces through Parley/Fontique with system
  fonts disabled. When no valid host faces are registered, layout uses a
  deterministic fallback: 0.5em per character advance, 1.2em default line
  height, baseline ascent/descent of 0.8em/0.2em, and `glyph_id` equal to the
  character code. Layout honors `text-transform`, white-space collapsing and
  preservation, `<br>`, line-height modes, letter/word spacing, text indent,
  alignment/justification, direction, text-decoration, and vertical alignment.
- Images use intrinsic size/aspect (scaled by zoom) when available and compute
  object-fit destination rectangles and object-position source crops without
  fetching bytes.
- `Fragment` is the deterministic fixed-layout paint snapshot consumed by the
  painter. It contains `viewport`, `boxes` (one per EIR node with preorder node
  index, kind, border/content rectangles, visibility, opacity, background,
  text/glyph runs, image layout, and widget layout), ordered `paint` commands
  (fill, border, text, image, widget), `hit_regions` derived from interaction
  metadata and gallery item links, and `accessibility` entries derived from
  metadata/content/widgets. All geometry and font sizes are quantized with
  `Fixed256`; `Fragment::to_json()` emits compact canonical deterministic JSON
  with no floats.
- Custom-widget paint/layout data lives in `WidgetLayout::Gallery`,
  `WidgetLayout::Table`, and `WidgetLayout::Fallback`; synthetic accessibility
  entries for gallery items and table cells use `gallery-item-{index}` and
  `table-cell-{row}-{column}` ids referencing the owning custom node.
- Changing layout-affecting inputs reflows the same immutable document; no
  migration or re-encoding occurs.
- Text shaping happens during layout; EIR stores text content and resolved text
  styles, not pre-shaped glyph snapshots.
- `tests/acceptance.rs` defines an ignored release-only reflow latency budget
  (50 passes of the article-shaped fixture across widths/zoom must stay under
  5 s; local release measurement is about 1.4 ms per pass).

## 4. Custom widgets

A `CustomWidget` is:

```text
type_id: String          # stable ID, e.g. "encryb.gallery"
schema_version: u32      # per-type schema version
payload: WidgetPayload   # typed Gallery/Table for known pairs, else Opaque bytes
fallback: CustomFallback # accessible text/description + reserved bounds/aspect
```

- Built-in v1 IDs: `encryb.gallery` schema `1`, `encryb.table` schema `1`.
- Layout rules are owned by the EIR engine. Clients implement drawing and
  interaction chrome only.
- Unknown `type_id` or unknown `schema_version` is decoded as
  `WidgetPayload::Opaque { bytes }` preserving the payload, and laid out via the
  fallback placeholder with reserved bounds and accessible text.
- Typed payloads with a mismatched ID/version are invalid. Opaque payloads for a
  known ID/version are invalid. A known ID with a newer schema version is valid
  and remains opaque.
- Exact schema details, layout rules, hit region behavior, and accessibility
  notes are in [`docs/custom-components.md`](docs/custom-components.md).

## 5. Canonical binary format v1

### 5.1 General encoding rules

- File header: 4-byte magic `EIR\0` (`45 49 52 00`) followed by the major
  version as `u16` little-endian. Current value: `1` (`FORMAT_VERSION`).
- Unknown major versions are rejected (`DecodeError::UnsupportedVersion`).
  Old decoders are retained for stored EIR; there is no silent migration or
  forced re-encode.
- Deterministic bytes across platforms/builds: fixed field order, no floats,
  no map iteration, UTF-8 strings, little-endian fixed integers.
- Unsigned integers use minimal LEB128 varints. Signed `i16`/`i32` and
  `Fixed256` use zigzag encoding then varint. `u8` writes one byte; `bool` is
  one byte `0`/`1`; `Color` is four raw bytes `r,g,b,a`.
- `Option<T>` is one presence byte (`0`/`1`) followed by the value when present.
  `Vec<T>` is a varint count followed by items.
- Strings are string-table indices (varint); byte blobs are varint length
  followed by raw bytes.
- Defaults are omitted via flags or sparse property lists. No general-purpose
  compression (no entropy/LZ stream), no encryption, and no envelope/crypto code
  exists in v1. The string table may use a lossless shared token dictionary with
  fixed-width bit-packed token IDs, chosen deterministically only when smaller
  than the raw table; expansion restores the exact original UTF-8 bytes.
- No trailing bytes are allowed after the root node.

### 5.2 Tables and document sections

After the header, in order:

1. **String table**: varint mode, then:
   - mode `0` (raw): varint count; each entry is varint byte length + UTF-8
     bytes. Entries are sorted strictly ascending by UTF-8 bytes and unique.
   - mode `1` (token dictionary): varint string count, varint token count, varint
     raw-token count; raw-token entries (varint byte length + UTF-8 bytes); then
     pair definitions for token indexes `raw_count..token_count`, each two
     varints `left`/`right` referencing earlier token indexes whose bytes are
     concatenated; then varint element count for each string; then varint
     bitstream byte length + LSB-first bit-packed token codes for all strings'
     elements in order using `max(1, ceil(log2(token_count + 1)))` bits per
     code; then literal blobs (varint byte length + UTF-8 bytes) in element
     order. A code `< token_count` references that dictionary token, while code
     `token_count` takes the next literal blob. Reconstructed strings must be
     sorted strictly ascending by UTF-8 bytes and unique. The encoder uses mode
     `1` only when its encoded bytes are strictly smaller than mode `0`.
2. **Style table**: varint count; each entry begins with varint header:
   - sparse mode (`header & 1 == 0`): property count is `header >> 1`, then
     properties with strictly increasing tags (declaration order of
     `StyleProperty::NAMES`), each encoded as varint property tag + typed value;
   - dense schema mode (`header & 1 == 1`): bitmap byte length is `header >> 1`,
     followed by that many presence-bitmap bytes (bit `i % 8` of byte `i / 8`
     marks property index `i`), then values in declaration order without tag
     bytes, using each property's typed value encoding. The client knows the
     property order/types from the EIR schema.
   The encoder chooses whichever mode is smaller. The table contains only
   non-default styles, sorted uniquely by canonical encoded bytes.
3. **Condition table**: varint count; each entry is a canonical `Condition`
   encoding, sorted uniquely by canonical encoded bytes.
4. **Conditional style table**: varint count; each entry is varint condition
   table index, varint declaration count, then declaration properties (property
   tag + typed value, order preserved). Entries are sorted uniquely by canonical
   encoded bytes.
5. **Document metadata**: varint flags: bit 0 `title` present, bit 1 `language`
   present, bit 2 `direction != Ltr`; then present fields in order `title`
   (string ref), `language` (string ref), `direction` (fieldless enum tag).
6. **Root node**.

Table references are zero-based indices; unknown flags/tags/out-of-bounds
references are rejected.

### 5.3 Nodes

Node layout:

1. One varint node header:
   - bits 0..2: kind/opcode tag — `0` Element, `1` Text, `2` Image, `3` Custom,
     `4` `p` Element with one implicit inherited Text child, `5` `span` Element
     with one implicit inherited Text child, `6` `a` Element with one implicit
     inherited Text child, `7` generic Element with one implicit inherited Text
     child (see below). All eight values are valid.
   - bit 3: non-default metadata present, followed after optional style and
     conditional styles by metadata.
   - bit 4: conditional styles present, followed by varint count and varint
     conditional style table indices in node order.
   - bits 5..6: style mode — `0` default style, `1` explicit style follows
     immediately as a varint style table index, `2` style is the inherited
     projection of the parent node's style (invalid on the root), `3` invalid.
2. Kind payload:
   - **Element (kind 0)**: one varint packing child count and a 5-bit built-in
     tag code: `(child_count << 5) | tag_code`. Codes `0..30` index the
     client-shared built-in tag table below; code `31` is the escape followed
     immediately by a tag string ref. Then child nodes recursively.
   - **Text**: text string ref.
   - **Image**: source string ref; varint flags: bit 0 non-empty alt, bit 1
     intrinsic size present, bit 2 `object_fit != Fill`, bit 3
     `object_position != center`, bit 4 `image_rendering != Auto`; then present
     fields in order: alt string ref, `Size2D` (`width`,`height` Fixed256),
     object_fit fieldless tag, `Position2D` (`x`,`y` Length), image_rendering
     fieldless tag.
   - **Custom**: type_id string ref, schema_version varint, payload blob (varint
     length + bytes), fallback: accessible_text string ref, varint flags (bit 0
     description, bit 1 reserved_width, bit 2 reserved_height, bit 3
     aspect_ratio), then present fields in order: description string ref,
     reserved width/height Fixed256, aspect ratio (`width`,`height` u32).
   - **Kinds 4, 5, 6**: text string ref only; tag is implied as `p`, `span`, or
     `a` respectively.
   - **Kind 7 (implicit inherited Text child)**: element tag string ref, then
     text string ref.
   Kinds 4..7 all decode to an Element with one Text child whose style is the
   inherited projection of the element's style, empty conditional styles, and
   default metadata. The encoder emits them only for that exact pattern.

Built-in element tag table (client-shared, zero wire bytes):

```text
0 html   1 body   2 div    3 p      4 span   5 a      6 h1    7 h2
8 h3     9 h4    10 h5    11 h6    12 ul    13 ol    14 li   15 section
16 article 17 header 18 footer 19 main 20 nav 21 aside 22 strong 23 em
24 b    25 i     26 br    27 img    28 table 29 tr    30 td
```

Node metadata (`NodeMeta`) when present: varint flags: bit 0 role, bit 1 label,
bit 2 description, bit 3 hidden, bit 4 anchor, bit 5 interaction; then present
values in order role string ref, label string ref, description string ref,
anchor string ref, interaction. Interaction tag `0` = Link + href string ref;
`1` = Control + control payload. Control encoding: kind fieldless tag, varint
flags (bit 0 name, bit 1 initial_value, bit 2 placeholder, bit 3 checked,
bit 4 disabled, bit 5 read_only, bit 6 required, bit 7 options non-empty), then
present values in order name string ref, initial_value string ref, placeholder
string ref, options `Vec<ControlOption>` (label, value, selected bool).

### 5.4 Value encodings

- `Length` tag: `0` Px, `1` Percent, `2` Em, `3` Rem, `4` Ch, `5` Vw, `6` Vh,
  `7` Vmin, `8` Vmax; value Fixed256.
- `Dimension`: `0` Auto, `1` Length. `LineHeight`: `0` Normal, `1` Number
  Fixed256, `2` Length. `VerticalAlign`: `0` Baseline, `1` Top, `2` Middle,
  `3` Bottom, `4` TextTop, `5` TextBottom, `6` Sub, `7` Super, `8` Length.
- `GridTrack`: `0` Fixed Length, `1` Auto, `2` MinContent, `3` MaxContent,
  `4` Fr Fixed256. `GridPlacement`: `0` Auto, `1` Line i16, `2` Span u16.
  `GridLine`: start, end.
- `FontFamily`: `0` Named string ref, `1` Generic fieldless tag.
  `BackgroundSize`: `0` Auto, `1` Cover, `2` Contain, `3` Explicit width Length,
  height Length.
- `Edges<T>` order top, right, bottom, left; `Corners<T>` order top_left,
  top_right, bottom_right, bottom_left. `TextDecoration`: flags bit 0 underline,
  bit 1 overline, bit 2 line_through, bit 3 color present; optional Color.
- `MediaQuery`: media_type Option (presence byte + fieldless tag), features
  Vec. `MediaFeature` tags: `0` Width, `1` Height, `2` AspectRatio, `3`
  Orientation, `4` Resolution (`op`, dppx), `5` PrefersColorScheme, `6`
  PrefersReducedMotion. `ContainerQuery`: name Option string, features Vec.
  `ContainerFeature` tags: `0` Width, `1` Height, `2` InlineSize, `3`
  BlockSize, `4` AspectRatio, `5` Orientation.
- `Condition` tags: `0` Always, `1` Not Condition, `2` All Vec, `3` Any Vec,
  `4` Media MediaQuery, `5` Container ContainerQuery. Nested conditions count
  against the recursion limit.
- Fieldless enums are encoded as varint declaration indexes (`::ALL` order);
  reordering variants requires a format version bump.
- Custom widget payloads have no variant tag on the wire; decoding chooses based
  on `(type_id, schema_version)`. Known `encryb.gallery` v1 payload:
  columns u16, gap Length, items Vec<GalleryItem> (image ImageNode encoding,
  caption Option string, link Option string). Known `encryb.table` v1 payload:
  columns Vec<TableColumn> (header string, width Option Length, align
  TextAlign), rows Vec<TableRow> (cells Vec<TableCell>: text string, colspan
  u16, rowspan u16), header_row_count u16. Unknown pairs store the payload blob
  bytes verbatim as `WidgetPayload::Opaque`.

### 5.5 Decoder limits and errors

The decoder enforces: minimal varints, max nesting depth 128, max collection
items 500,000, max nodes 500,000, max blob 64 MiB, strict string-table
ordering, strictly increasing style property tags, valid UTF-8, valid flags and
tags, in-bounds table/string references, no trailing bytes, and document
validation after decoding. For token-dictionary string tables it also rejects
forward/self token pair references, out-of-range bit-packed codes, invalid UTF-8
raw tokens/literals, and caps total token/string expansion at 64 MiB. It returns
structured `DecodeError` values and never panics on malformed input.

## 6. Canonical EIR JSON mirror

- `EirDocument::to_json()` emits compact, deterministic JSON with no
  insignificant whitespace. `to_json_pretty()` is for human debugging only.
- JSON mirrors the document model, not the wire tables: styles, conditions, and
  conditional styles are expanded inline.
- All struct fields are present in declaration order, including defaults;
  `Option` is `null` or a value; `Fixed256` is its raw signed integer; colors
  are `{r,g,b,a}`; opaque widget bytes are lowercase hex strings.
- Fieldless enums are snake_case strings. Data enums use stable tags:
  adjacently tagged (`kind`/`value`, or `property`/`value` for
  `StyleProperty`) or internally tagged `kind` for named-field enums
  (`MediaFeature`, `ContainerFeature`, `Interaction`, `WidgetPayload`).
- `from_json()` parses, rejects unknown struct fields, and runs document
  validation. Binary ↔ JSON parity tests cover every element, field, enum
  variant, and default/non-default state.

## 7. Tests and acceptance gates

Checked-in fixtures live in `tests/fixtures/` (`minimal`, `rich`,
`opaque_widget`, each as `.eir` and `.eir.json`); regenerate with
`EIR_BLESS_FIXTURES=1 cargo test -p eir --test fixtures` only when an
intentional format change is made.

Current checks:

- `tests/parity.rs`: JSON/binary roundtrips, deterministic re-encode, strict
  unknown fields, property-name parity, and the ≤16% binary/JSON gate on
  fixtures. Current fixture measurements: minimal 14 B / 2981 B = 0.47%, rich
  916 B / 31196 B = 2.94%, opaque widget 110 B / 6153 B = 1.79%.
- `tests/exhaustive.rs`: every style property and fieldless/style/data enum
  variant, every node kind, custom payload/fallback state, condition/media/
  container feature, control/interaction state, metadata state, and
  default/non-default states.
- `tests/malformed.rs`: all prefix truncations, bad magic/version, non-minimal
  varints, invalid/unsorted/oversized string tables (raw and tokenized), bad
  references/flags/property tags, excessive counts, recursion limit, payload
  validation, and a deterministic mutation smoke test. `fuzz/fuzz_targets/decode.rs`
  is the cargo-fuzz target (run separately with `cargo fuzz run decode` inside
  `packages/eir`). Token-dictionary mode has its own malformed-reference,
  bad-code, and ordering tests.
- `tests/compiler.rs`: HTML/CSS → EIR compilation, cascade/inheritance/media and
  container-query compilation, widget markup mapping, form/link metadata, and
  selector-list coverage (14 tests).
- `tests/layout.rs`: block/flex/grid percentages, inline text wrapping and
  fallback metrics, host-font shaping determinism, media/DPR/zoom/font-scale
  conditions, container-query iteration/limits, image object-fit/crop, gallery/
  table/fallback widget layout, hit regions/accessibility/determinism, and
  end-to-end compiled HTML+CSS+widget layout (11 tests).
- `tests/acceptance.rs`: fixture size gate, a compiled-article HTML size gate
  requiring EIR binary ≤ HTML / 6 (current local measurement: 1641 B binary /
  10918 B HTML = 15.03%, 6.65× smaller), and ignored release timing gates for
  decode speed and reflow latency (`cargo test -p eir --release --test
  acceptance -- --ignored`). On the article-shaped fixture (rich content + 64
  repeated paragraphs sharing one compiled style), local release measurement is
  ~19× faster binary decode than JSON parsing and ~1.1 ms per reflow pass; the
  reflow gate requires 50 passes under 5 s. External golden `Fragment` JSON
  byte comparisons are not checked in yet.

## 8. Phases

1. **Phase 2 — HTML/CSS → EIR compiler (implemented)**
   - html5ever/cssparser-based compile path with EIR-owned cascade,
     media/container-query compilation, shorthand expansion, unit conversion,
     and resolved-style/constraint generation for the Encryb content contract.
   - Accepts sanitized HTML+CSS and host callbacks for image sizes and font
     faces; never fetches resources. Rejects unsupported capabilities
     explicitly (including comma-separated selector lists).
2. **Phase 3 — Reflow layout/text engine (implemented)**
   - `layout(EirDocument, LayoutOptions) → Fragment` with Taffy box layout,
     Parley/Fontations shaping with offline host font lookup and deterministic
     fallback metrics, condition evaluation (viewport/DPR/zoom/container),
     intrinsic image sizing, fragment paint tree/paint commands, stable preorder
     node references, accessibility entries, and hit regions from metadata.
   - Reflow benchmark/budget gate added to `tests/acceptance.rs`.
3. **Phase 4 — Custom-widget layout (implemented)**
   - Gallery and table layout inside EIR (reflow, column sizing, spanning,
     gaps, intrinsic/fallback bounds, captions, hit regions, accessibility)
     plus placeholder layout for unknown types/versions using `CustomFallback`
     reserved bounds and accessible text.
   - Client interaction chrome boundaries documented in
     `docs/custom-components.md`.

Remaining optional comparison work: check in external golden `Fragment` JSON
fixtures once the external renderer oracle fixtures are available in this
checkout. The uncompressed string dictionary reaches the 6× HTML target on the
representative fixture; arbitrary incompressible or very small text-only
documents remain bounded by their raw UTF-8 content because v1 uses no general
entropy compression.
