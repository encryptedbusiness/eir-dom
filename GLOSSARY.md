# Glossary

Terms used across the EIR design, code, specs, and follow-up work.

## Core terms

- **EIR**: an immutable, reflowable compiled document. The EIR library lives in
  this `eir-dom` checkout on `main`; the Encryb client consumes EIR and
  paints/interacts. Later, EIR becomes the encrypted transport artifact; no
  encryption exists in v1.
- **EIR document model**: the compiled content/style/constraint tree that can
  be laid out at different widths and screen sizes. It is not a fixed paint
  snapshot.
- **EIR JSON**: the canonical JSON mirror of the EIR document model, used for
  debugging and exhaustive parity tests.
- **Fragment / paint snapshot**: the existing fixed-layout paint IR.
  `layout(EIR, options) → Fragment` is the separate reflow result consumed by
  the painter and compared with existing golden JSON tests.
- **Custom widget node**: a typed, versioned EIR element with layout semantics
  owned by the EIR engine and a layout-participating fallback for unknown types.
- **Encryb content contract**: every HTML/CSS capability and custom block Encryb
  can send and the sanitizer currently allows; no new W3C feature expansion, no
  JavaScript/scripting, and no animations.
- **Encrypted EIR**: a future opaque wrapper around canonical EIR bytes. Out of
  scope for v1.

## Implementation terms

- **Fixed256**: signed fixed-point number with 1/256 precision. The JSON mirror
  stores its raw integer (e.g. `256` is `1.0px`, `12800` is `50%`).
- **Resolved style**: the computed base style of a node. It is stored as typed
  fields; defaults are omitted in the binary style table and expanded in EIR
  JSON.
- **Conditional style**: a compiled condition (media query, container query,
  boolean combination) plus resolved style-property overrides. Receivers
  evaluate conditions against layout inputs; they never parse selectors or CSS.
- **String/style/condition/conditional-style tables**: canonical binary
  interning tables. Strings are sorted unique UTF-8; styles and conditions are
  sorted by their canonical encoded bytes and deduplicated. They are a wire
  representation concern, not part of the JSON mirror.
- **Custom widget envelope**: `type_id` + `schema_version` + payload bytes +
  fallback. Known pairs decode into typed payloads; unknown pairs preserve the
  opaque payload bytes and render the fallback.
- **Fallback**: layout-participating placeholder metadata for an unknown custom
  widget: accessible text/description and reserved size/aspect bounds.
- **Hit region**: geometry-dependent interaction area produced by layout from
  node interaction metadata. It belongs to the layout result (Fragment), not to
  the immutable EIR content tree.
- **Runtime state**: client-owned mutable UI state — carousel index, table drag
  state, caret/selection, form edits, hover/focus/active. It is never serialized
  into EIR.
- **Canonical binary**: EIR's deterministic wire encoding: explicit magic and
  major version, minimal varints, sorted/deduplicated tables, omitted defaults,
  no compression, and no encryption/crypto/envelope in v1.
