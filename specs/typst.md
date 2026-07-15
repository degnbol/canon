# spec: typst module

Two disjoint conversions over one parse: **symbols** (math scope) and
**punctuation** (text scope). They never touch the same bytes.

Engine: the `typst-syntax` crate for structure **plus the `typst` library's
realization layer** for the quote safety predicate (no CST — tree-sitter or
`typst-syntax` — exposes smartquote resolution; it is realization-level).

> **`typst-syntax` node kinds.** Math scope is verified against typst-syntax 0.15.0:
> the scope node is `Equation`; forward targets are `MathIdent` (bare names) and
> `MathFieldAccess` (dotted chains — `full_text()` is the lookup key); reverse literal
> glyphs are `MathText` leaves. The text-scope (punctuation) kinds below were verified
> on neovim's tree-sitter parser and still need re-verifying against `typst-syntax`
> when that module is built.

## Symbols (math scope)

Name↔glyph inside math only. Under `--pretty`, name→glyph (α, ⋅, →); under `--ascii`,
glyph→name (subject to the reverse policy and confusability deny-list — see
[generator.md](generator.md)).

- Scope: identifier/field nodes **inside a `formula`/equation** node.
  `name.modifier` chains (`dot.triple`, `tack.b.double`) are field-access; the lookup
  key is the node's full dotted source text.
- The map (and the confusability/reverse opinions) come from the generator; the
  module is just "walk math scope, look up node text, splice."

## Punctuation (text scope)

Rewrite typographic punctuation to its ASCII source. **Output-preserving only where
typst's contextual resolution of the ASCII spelling reproduces the original glyph** —
a blind char-map regresses rendering. Applies in both modes (punctuation is ASCII in
`--pretty` and `--ascii`).

Targets (verified against typst 0.15.0):

| Glyph | ASCII | notes |
|-------|-------|-------|
| `“ ” ‘ ’` | `" '` | quotes — context-dependent (Quoter) |
| `–` | `--` | en dash — dash chunking |
| `—` | `---` | em dash |
| `…` | `...` | ellipsis — unconditionally safe |

### Scope (structural)

- **`text` nodes are exactly content prose**, including nested content blocks
  (`#box[…]`, `#figure(caption: […])`). Raw is `blob`, code strings are `string`,
  comments are `comment`, math bodies are `formula` — none are `text`. So "rewrite
  inside `text` nodes" is the whole scope: math is protected for free, no exclusion
  bookkeeping.
- Glyphs live **embedded mid-`text`** (a whole prose line is one `text` node) — this
  is the sub-token rewrite ast-grep structurally could not do (verified), and the
  reason the engine is Rust.

### Safety predicate (required — context-dependent)

Rewrite a glyph only when its ASCII spelling, given immediate neighbours,
re-renders identically. Reimplement typst's rules or depend on the `typst` lib.

- **Quotes** resolve at realization (Quoter), not from the glyph — to
  opening/closing/apostrophe/**prime**. Do **not** straighten:
  - word-initial apostrophe `’tis`/`’90s` (ASCII `'` renders U+2018 opening).
  - a leading closing double-quote `”…`.
  - digit-flanked single quote `2'3` (renders prime U+2032).
- **Dashes chunk greedily 3/2/1.** Rewrite a dash glyph only when neither neighbour
  is `-` or a dash glyph; irreducible runs (`–—` en-then-em — every hyphen run
  renders em-first, no ASCII preimage) are left as-is under `--pretty` and are a
  **tier-3b** error under `--ascii` (see [cli.md](cli.md)).
- **Math never substitutes dashes** (`$5--10$` → `5−−10`) — protected structurally by
  the text-scope restriction anyway.
- Ellipsis has no adjacency hazard (`….`→`....` round-trips) — unconditionally safe.

## Testing (oracle: PDF text extraction — **not** HTML export, which typst declares unstable)

- Happy path: prose, nested content (caption), and *unchanged*: code string, raw
  span/block, comment, `$5--10$` math dash-preservation.
- **Breaking cases must be fixtures**, not just happy path: `’tis`, `’90s`, leading
  `”start`, `2'3` (prime), `-–`, `–—`, plus handled edges `….`, `——`.
- Output-preservation assertion: compile before vs after, compare **rendered text**.
- Symbol cases: `$dot$`→`$⋅$`, `$arrow$`→`$→$`, `$tack.b.double$`→`$⫪$`; negative
  `$king$` unchanged; round-trip and deny-list asymmetry.
