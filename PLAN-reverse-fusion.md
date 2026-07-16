# PLAN: fix symbol-sweep reverse fusion (typst `--ascii`)

Fixes the behaviour-preservation violation flagged in [PLAN.md](PLAN.md) §"Known bug".
Scope: `src/typst.rs` `symbols()` reverse arm + tests. No spec change to the fence.

## The bug

Reverse (`--ascii`) glyph→name replaces a `MathText` glyph leaf with its ASCII name
(letters, possibly dotted: `dash`, `lt.eq`, `dash.em`) at the glyph's exact byte range,
with no separation from neighbours. A name landing against an adjacent identifier
character fuses into one identifier and fails to compile — a silent source→broken-source
rewrite.

Confirmed (typst 0.15.0, oracle = `typst compile` + `pdftotext`):

| input | current `--ascii` output | compiles? | correct output |
|-------|--------------------------|-----------|----------------|
| `$5–10$` | `$5dash10$` | ✗ `unknown variable: dash10` | `$5 dash 10$` |
| `$α–β$` | `$alphadashbeta$` | ✗ `unknown variable` | `$alpha dash beta$` |
| `$≤≥$` | `$lt.eqgt.eq$` | ✗ `unknown symbol modifier` | `$lt.eq gt.eq$` |

Each "correct output" renders byte-identically to the input (verified).

**Broader than PLAN.md documents.** PLAN.md shows only name-against-raw-text
(`$5–10$`). Two glyph leaves that are *both* reverse-converted also fuse (`$α–β$`,
`$≤≥$`) — three leaves collapse into one identifier. A guard that only checks whether
the *source* neighbour is alphanumeric (the "word-boundary guard" PLAN.md floats) misses
this: the source neighbour `≥` is not an identifier char, but its replacement `gt.eq` is.
The guard must treat a convertible-glyph neighbour as identifier-forming too.

## Fix: pad the inserted name, not reject it

Insert a space between the name and any neighbour it would fuse with. This keeps `--ascii`
*total* on the common case (`$5–10$` is convertible) rather than kicking it to tier-3,
which would defeat the mode. Math ignores source whitespace for glyph layout, so the space
is invisible in the render (verified for dashes, relations, and double spaces).

In `symbols()`, the `(Mode::Ascii, MathText)` arm builds the replacement with padding
decided from the two neighbouring source characters:

```
needs_pad(c) = c.is_ascii_alphanumeric() || c == '.' || !c.is_ascii()
```

- Prepend a space iff the char immediately before the glyph's range satisfies `needs_pad`.
- Append a space iff the char immediately after does.
- `symbols()` gains a `src: &str` parameter (already in scope in `convert`) to read
  `src[..start].chars().next_back()` and `src[end..].chars().next()`. The edit *range* is
  unchanged — only `replacement` grows — so `residuals`/`covered` are unaffected.

### Why this predicate is exactly right

The name is a `MathIdent`, so fusion is **name-then-continue**: it happens when the
following char continues an identifier (`dash10`), starts a field-access modifier
(`.`+letter → `dash.x`, a symbol-modifier lookup), opens a call (`(` → `dash(b)`, since
accent names like `dash` are callable), or is a convertible glyph that becomes letters.
`needs_pad` covers all four.

- **Pads against `.`** — `$–.x$` → `$dash.x$` reparses as `MathFieldAccess dash.x` →
  `unknown symbol modifier`; `$dash .x$` renders identically (verified). `.`+digit
  (`dash.5`) does *not* form a field access (digit is not an ident-start), so padding it
  is harmless, not required.
- **Pads against ASCII alphanumerics** — only *trailing* alnum actually fuses:
  `dash10` is one `MathIdent`, but a *leading* digit does not fuse (`$5dash$` parses as
  `MathText "5"` + `MathIdent "dash"`). So the space *after* `dash` in `$5–10$` is
  necessary; the space *before* it is defensive over-padding — harmless (pixel-identical
  render, verified), so the symmetric rule keeps it.
- **Pads against any non-ASCII neighbour** — covers the both-glyphs-convert case
  (`≤≥`, `α–β`): the neighbour glyph becomes letters, so it would fuse. If a non-ASCII
  neighbour is *not* convertible it is a tier-3 residual → atomic fail → nothing is
  written, so a superfluous space there is irrelevant. Padding non-ASCII is therefore
  either necessary or harmless.
- **Pads against a following `(`** — an accent name is a callable function, so `$–(b)$`
  → `$dash(b)$` applies the `dash` accent to `b` (renders `b̄`) instead of `–(b)`; a
  silent source→wrong-render corruption. `$dash (b)$` renders identically to `$–(b)$`
  (verified). A *preceding* `(` doesn't fuse, but the symmetric space (`$( dash)$`) is
  pixel-identical (verified), so the symmetric rule keeps it. `[` does *not* form a call
  in math (`$dash[b]$` ≡ `$–[b]$`, verified), so it is not padded.
- **Never pads against `$`, `_`, `^`, whitespace, or operators** (ASCII non-alphanumeric,
  excluding `.` and `(`). Two consequences:
  - No fusion risk exists there (`$dash$`, `dash_2`/`dash^2` = dash-sub/superscript-2 all
    parse correctly — verified).
  - **`$` boundary safety.** A space immediately inside `$…$` flips inline math to a
    *block* (display) equation — a real layout change. `$` fails `needs_pad`, so a
    boundary glyph like `$–$` → `$dash$` gets no space (verified). This invariant must
    hold by construction: **the render oracle cannot catch a block/inline flip** —
    `pdftotext` strips positioning, so `$ x $` and `$x$` extract identical text. Guard it
    with a unit assertion, not the oracle.

Two adjacent converted glyphs yield a harmless double space (`$≤≥$` → `$lt.eq  gt.eq$`),
pixel-identical to a single space (verified, `magick compare` AE=0). Collapsing it is
cosmetic; leave the rule symmetric and simple.

## Forward direction is unaffected

Forward (`--pretty`) replaces a `MathIdent`/`MathFieldAccess` node (already a
whitespace/delimiter-bounded token) with a glyph (a non-identifier atom). Glyphs do not
fuse with neighbours; `$a alpha$` → `$a α$` and `$alpha beta$` → `$α β$` keep their
separation. No change needed.

## Tests

Reverse symbol conversion currently has **no oracle coverage** — the reason this shipped
broken. Add both:

1. **Unit (`tests/` — exact strings):**
   - fusion → padded: `$5–10$`→`$5 dash 10$`, `$α–β$`→`$alpha dash beta$`,
     `$≤≥$`→`$lt.eq gt.eq$` (or the symmetric double-space form the impl emits).
   - field-access fusion → padded: `$–.x$`→`$dash .x$` (the `.` case; currently emits
     the un-compilable `$dash.x$` silently).
   - boundary → no space: `$–$`→`$dash$`, `$–_2$`→`$dash_2$`, `$–^2$`→`$dash^2$`.
   - digit boundaries: `$10–$`→`$10 dash$`.
2. **Oracle (extend `tests/typst_oracle.rs` to `Mode::Ascii`):** compile input and
   `--ascii` output, assert rendered text identical, over the fusion fixtures above. This
   catches the compile-failure regression directly. Keep the boundary/block invariant in
   the unit test — the oracle is blind to it.

## Out of scope

- **Glyphs embedded in a `MathIdent`** (`$a·b$`, `$αβ$`): `·`/`αβ` are identifier
  characters, so they parse as one `MathIdent` leaf, not separate `MathText` — the reverse
  arm never sees them and they fall through to tier-3 `NotImplemented` (atomic fail, not
  silent corruption). That is the acknowledged coverage gap in PLAN.md, a separate item.
