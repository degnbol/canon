# spec: typst module

Two disjoint conversions over one parse: **symbols** (math scope) and
**punctuation** (text scope). They never touch the same bytes.

Engine: the `typst-syntax` crate for structure, plus a verbatim port of typst's
`SmartQuoter` for the quote safety predicate — smartquote resolution is realization-level,
so no CST (tree-sitter or `typst-syntax`) exposes it.

> **`typst-syntax` node kinds.** Math scope is verified against typst-syntax 0.15.0:
> the scope node is `Equation`; forward targets are `MathIdent` (bare names) and
> `MathFieldAccess` (dotted chains — `full_text()` is the lookup key); reverse literal
> glyphs are `MathText` leaves. Text scope (punctuation) is also verified against
> typst-syntax 0.15.0: prose is `Text`; code strings are `Str`, comments are
> `Line`/`BlockComment`, math bodies are `Math`/`MathText` — none `Text`, so those are
> protected for free. The one snag: **raw bodies (`` `…` ``/```` ```…``` ````) also parse
> as `Text`** under a `Raw` parent, so the walk skips any `Raw` subtree.

## Symbols (math scope)

Name↔glyph inside math only. Under `--pretty`, name→glyph (α, ⋅, →); under `--ascii`,
glyph→name (subject to the reverse policy and confusability deny-list — see
[generator.md](generator.md)).

- Scope: identifier/field nodes **inside a `formula`/equation** node.
  `name.modifier` chains (`dot.triple`, `tack.b.double`) are field-access; the lookup
  key is the node's full dotted source text.
- The map (and the confusability/reverse opinions) come from the generator; the
  module is just "walk math scope, look up node text, splice."

**Reverse safety predicate (padding).** A reverse name is a `MathIdent`; spliced at the
glyph's exact range it fuses with any neighbour that continues an identifier or forms a
call — `$5–10$`→`$5dash10$` (`unknown variable`), `$≤≥$`→`$lt.eqgt.eq$`, `$–.x$`→`$dash.x$`
(a field-access modifier lookup), or `$–(b)$`→`$dash(b)$` (an accent name is callable, so
this applies the `dash` accent to `b` — a silent wrong render). The module pads the name
with a space against a neighbouring source char that satisfies
`is_ascii_alphanumeric() || '.' || '(' || !is_ascii()` (the last covers a convertible-glyph
neighbour that itself becomes letters, e.g. `α–β`).
Math ignores the space in layout, so the render is unchanged. `$`, `_`, `^`, delimiters,
and whitespace fail the predicate and get no space — critically `$`, since a space just
inside `$…$` flips inline to block math (a layout change the PDF-text oracle cannot see,
so a unit assertion guards it).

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
| `…` | `...` | ellipsis — safe except right after a `.` |

### Scope (structural)

- **`Text` nodes are content prose**, including nested content blocks (`#box[…]`,
  headings, `#figure(caption: […])`). Math/code/comments are other kinds (above), so
  they are protected for free; only `Raw` needs an explicit subtree skip.
- Glyphs live **embedded mid-`Text`** (a whole prose line is one `Text` node) — this
  is the sub-token rewrite ast-grep structurally could not do (verified), and the
  reason the engine is Rust.

### Safety predicate (required — context-dependent)

Rewrite a glyph only when its ASCII spelling, given immediate neighbours,
re-renders identically — via a verbatim port of typst's `SmartQuoter`, not a dependency
(it's buried in `typst-library`'s full render stack, and the lib couldn't supply the
paragraph reading-order the predicate needs anyway; the port stays version-locked and
oracle-guarded).

- **Quotes** resolve at realization (Quoter), not from the glyph — to
  opening/closing/apostrophe/**prime**. Do **not** straighten:
  - word-initial apostrophe `’tis`/`’90s` (ASCII `'` renders U+2018 opening).
  - a leading closing double-quote `”…`.
  - digit-flanked single quote `2'3` (renders prime U+2032).
- **Dashes chunk greedily 3/2/1** (em `—` while ≥3 hyphens remain, then en `–` for 2,
  hyphen for 1). Take each maximal run of `-`/`–`/`—`, sum its hyphen-weight (1/2/3), and
  re-chunk: the run reduces to that many hyphens iff the chunking reproduces its exact
  glyph sequence. So pure-em `——`→`------` and em-then-en `—–`→`-----` reduce, but
  en-then-em `–—` and a hyphen/en before a longer dash (`-–`, `–-`) have no ASCII
  preimage (a run always chunks em-first) — left as-is under `--pretty`, a **tier-3b**
  error under `--ascii` (see [cli.md](cli.md)). ASCII shorthands (`--`, `---`, `...`)
  parse as sibling `Shorthand` nodes, so a glyph at a leaf edge can merge with an
  adjacent shorthand's hyphens/dots on re-render (`–--` = en+en renders as one run);
  reduce a glyph run only when neither source-adjacent byte is `-`.
- **Math never substitutes dashes** (`$5--10$` → `5−−10`) — protected structurally by
  the text-scope restriction anyway.
- Ellipsis `…`→`...` is safe except when a `.` immediately precedes it: `.…`→`....`
  front-chunks to `….` (ellipsis then period, reordered), so skip it then. A *following*
  dot is safe (`….`→`....` keeps the ellipsis at the front).

## Testing (oracle: PDF text extraction — **not** HTML export, which typst declares unstable)

- Happy path: prose, nested content (caption), and *unchanged*: code string, raw
  span/block, comment, `$5--10$` math dash-preservation.
- **Breaking cases must be fixtures**, not just happy path: `’tis`, `’90s`, leading
  `”start`, `2'3` (prime), `-–`, `–—`, plus handled edges `….`, `——`.
- Output-preservation assertion: compile before vs after, compare **rendered text**.
- Symbol cases: `$dot$`→`$⋅$`, `$arrow$`→`$→$`, `$tack.b.double$`→`$⫪$`; negative
  `$king$` unchanged; round-trip and deny-list asymmetry.
- Reverse padding: fusion fixtures (`$5–10$`, `$α–β$`, `$≤≥$`, `$–.x$`, `$10–$`, `$–(b)$`) compile
  and render identically under `--ascii`; boundary/block invariant (`$–$`→`$dash$`, no
  space) is a **unit** assertion — the oracle is blind to an inline↔block flip.
