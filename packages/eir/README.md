# `eir`

Encryb Intermediate Representation: an immutable, reflowable compiled document
model with a canonical binary codec, canonical JSON mirror, HTML/CSS compiler,
reflow layout/text engine, and custom-widget layout.

This crate intentionally has no `blitz-*` or `stylo` dependency. It contains the
document model, binary format version 1 (with a lossless uncompressed string
token dictionary and compact node headers), JSON mirror, HTML/CSS → EIR
compiler, `layout(EirDocument, LayoutOptions) → Fragment` reflow engine, and
gallery, table, and fallback custom-widget layout. A representative compiled
article encodes to ≤1/6 of its HTML size (~6.65× smaller locally).

- Specification: [`SPEC.md`](SPEC.md)
- Custom-component research note: [`docs/custom-components.md`](docs/custom-components.md)
- Glossary: [`../../GLOSSARY.md`](../../GLOSSARY.md)
- ADR: [`../../docs/adr/0001-reflowable-eir-and-plain-binary.md`](../../docs/adr/0001-reflowable-eir-and-plain-binary.md)

```rust
use eir::{EirDocument, LayoutOptions, Node};

let document = EirDocument {
    metadata: Default::default(),
    root: Node::element("div", Vec::new()),
};

let bytes = document.encode()?;          // canonical binary
let decoded = EirDocument::decode(&bytes)?;
let json = decoded.to_json()?;           // canonical JSON mirror
assert_eq!(decoded, document);

let fragment = eir::layout(&decoded, &LayoutOptions::default())?;
let fragment_json = fragment.to_json()?; // deterministic Fixed256 geometry
```
